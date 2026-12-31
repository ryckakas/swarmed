//! What other Swarmed processes write to the same data: the command line, or a second app.
//!
//! Every process publishes only on its own stream, so a window hears nothing another process
//! does unless its own core notices. [`Core::notice_others`] looks, and publishes what it finds
//! as if this core had written it:
//!
//! - **Events.** Each event above the highest one dealt with is published in order, with its
//!   session's status and unread state, as `Live::note` would have. The events this process
//!   stored itself are left out ([`Written`]), so nothing is published twice.
//! - **The tree.** When SQLite's `data_version` says another connection committed, the rows the
//!   tree shows are read again; if they changed, [`AgentEvent::TreeChanged`] tells front ends
//!   to read it again. So does a stack started or stopped elsewhere.
//! - **Configuration files.** One changed on disk, by another process or by hand, is published
//!   as [`AgentEvent::ConfigChanged`], and a changed `agents.toml` is read again. They are
//!   known by their ending: `.toml`, `.json`, and `.css` for the user's stylesheet, whose
//!   change the window then asks about (`stylesheet.rs`). The user accepting a stylesheet
//!   writes no file, only a row, and is published the same way.
//! - **Schedules and watches.** Their rows are read again with the tree's, and a change, such
//!   as one the command line made or a run or a look of the house's, is published as
//!   [`AgentEvent::ConfigChanged`] of kind `schedule` (`schedules.rs`) or `watch`
//!   (`watches.rs`).
//! - **The models agents offer.** Claude Code's lists, kept per account, are read again with the
//!   tree's, and one stored or forgotten elsewhere, as `swarmed agent models claude` or removing an
//!   account does, is published as [`AgentEvent::ConfigChanged`] of kind `models`
//!   (`claude_models.rs`). So is a changed `agents.toml`, which holds the other agents' models, and
//!   a change of how keeping the agents up to date stands (`agent_upkeep.rs`).
//! - **The browser's sites.** The lists of sites agents may open are read again with the
//!   tree's, and a change, such as `swarmed sites allow`, is published as
//!   [`AgentEvent::ConfigChanged`] of kind `browser_sites` (`browser/sites.rs`).
//! - **Settings of a session whose agent runs here.** A model, effort or supervision another
//!   process stored, as `swarmed session set` does, is passed on to the agent as a change made
//!   here would be ([`Core::settings_told`]): that process can only store it.
//!
//! A session's agent runs in one process at a time. The process that starts it holds a lock on
//! `run/sessions/<id>.lock` until the agent has gone, and the system lets go of it when the
//! process ends, however it ends. Another process refuses to start that session meanwhile, and
//! a message queued for it waits until that run is over.
//!
//! An agent's program has a lock too, `run/agents/<id>.lock`, held while a newer version takes its
//! place: no session starts on the agent meanwhile ([`claim_run`], [`claim_agent`]). What replaces
//! it, Homebrew, holds the lock as well ([`AgentHeld::lent`]), so that it ends with Homebrew and not
//! with the Swarmed that started it. A person who starts a session then is refused. What Swarmed or
//! an agent sends waits in the session's queue instead, as for another process's run, since nobody
//! is there to send it again: a continuation after a limit, a schedule, a watch or a pull request's
//! news, a new task's first prompt, another session's message
//! ([`Core::session_start_unless_updating`], [`Core::resume_queue_or_wait`]).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::{File, OpenOptions, TryLockError};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use rusqlite::types::ValueRef;
use rusqlite::{Connection, params};

use crate::agent::{AgentEvent, Auth};
use crate::agent_setup::name_of;
use crate::agent_upkeep::updating::program_of;
use crate::browser::sites::SITES_CHANGED;
use crate::error::{Error, Result};
use crate::paths::Paths;
use crate::sessions::{
    Live, Open, Session, SessionEvent, SessionHistory, SessionStatus, event_from_json,
    leaves_something_to_read,
};
use crate::store::Store;
use crate::{Core, lock};

/// How often [`follow_others`] looks.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// Where, in the data directory, the lock on each session's run is.
const RUN_LOCKS: &str = "run/sessions";

/// Where, in the data directory, the lock on each agent's program is, which is held while a newer
/// version takes its place (`agent_upkeep.rs`).
const AGENT_LOCKS: &str = "run/agents";

/// Where, in the data directory, the record of each running stack is (`stacks.rs`).
const STACK_RECORDS: &str = "run/stacks";

/// How many times a session's lock is tried before it counts as held elsewhere, and how long
/// to wait between: another process that looks whether it is held holds it for that moment.
const CLAIM_TRIES: u32 = 3;
const CLAIM_PAUSE: Duration = Duration::from_millis(5);

/// What a session's lock says of a holder that shows notices itself, as the app does.
const SHOWS_NOTICES: &str = "shows notices";

/// What a session's lock says of a holder that follows what others write ([`follow_others`]),
/// and so passes a change of the session's settings stored elsewhere on to its agent.
const FOLLOWS_OTHERS: &str = "follows others";

/// What became of a change of a session's settings, for its agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsReach {
    /// Its agent runs in this process and was told.
    Told,
    /// Its agent runs in another Swarmed that follows what this one writes, as the app does,
    /// which passes the change on to it at its next look, within a second.
    PassedOn,
    /// Its agent is not running, or runs in a Swarmed that does not follow what others write,
    /// such as another command: it takes the change when it next starts.
    NextStart,
}

/// The tables whose rows the tree shows.
const TREE: [&str; 4] = ["projects", "tasks", "sessions", "cloud_tasks"];

/// An event another process stored, as read here.
struct Stored {
    /// The id it was stored under.
    id: i64,
    /// The session it belongs to.
    session: i64,
    event: AgentEvent,
}

/// The events this process stored, which it published itself, and the highest event id dealt
/// with: stored here, or passed on from elsewhere.
#[derive(Debug, Default)]
pub(crate) struct Written {
    mark: i64,
    /// The events stored here above the mark.
    own: BTreeSet<i64>,
}

impl Written {
    /// From the events stored so far, which are history a front end reads for itself.
    pub(crate) fn from_now(conn: &Connection) -> rusqlite::Result<Self> {
        let sql = "SELECT COALESCE(MAX(id), 0) FROM session_events";
        let mark = conn.query_row(sql, [], |row| row.get(0))?;
        Ok(Self {
            mark,
            own: BTreeSet::new(),
        })
    }
}

impl Store {
    /// Notes that this process stored event `id`, which it publishes itself.
    pub(crate) fn wrote(&self, id: i64) {
        self.written.borrow_mut().own.insert(id);
    }

    /// The events another process stored since the last look, oldest first, each with its
    /// session and its id, and the highest event id dealt with now. One statement reads them,
    /// so what it sees is one moment: SQLite gives ids in the order writes are committed, and
    /// none lower than one seen can come later.
    fn events_elsewhere(&self) -> Result<(Vec<Stored>, i64)> {
        let mark = self.written.borrow().mark;
        let sql = "SELECT id, session_id, event FROM session_events WHERE id > ?1 ORDER BY id";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map(params![mark], |row| {
            Ok((row.get::<_, i64>(0)?, row.get(1)?, row.get::<_, String>(2)?))
        })?;
        let rows = rows.collect::<rusqlite::Result<Vec<(i64, i64, String)>>>()?;
        let mut written = self.written.borrow_mut();
        written.mark = rows.last().map_or(mark, |row| row.0);
        let theirs = rows
            .into_iter()
            .filter(|(id, ..)| !written.own.remove(id))
            .map(|(id, session, text)| Stored {
                id,
                session,
                event: event_from_json(&text),
            })
            .collect();
        // What was stored here and is not there any more went with its session.
        let mark = written.mark;
        written.own.retain(|id| *id > mark);
        Ok((theirs, mark))
    }

    /// A session's events up to event `upto`, oldest first.
    pub(crate) fn events_upto(&self, session_id: i64, upto: i64) -> Result<Vec<AgentEvent>> {
        let sql = "SELECT event FROM session_events WHERE session_id = ?1 AND id <= ?2 \
                   ORDER BY id";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map(params![session_id, upto], |row| row.get::<_, String>(0))?;
        let texts = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(texts.iter().map(|text| event_from_json(text)).collect())
    }

    /// What changes whenever another connection commits, and not for this one's own writes.
    fn data_version(&self) -> Result<i64> {
        let version = self
            .conn
            .query_row("PRAGMA data_version", [], |row| row.get(0))?;
        Ok(version)
    }

    /// A fingerprint of every row the tree shows: repositories, tasks, sessions and cloud
    /// tasks, with their names, titles, marks, statuses and order.
    fn tree_print(&self) -> Result<u64> {
        let mut hasher = DefaultHasher::new();
        for table in TREE {
            self.hash_table(table, &mut hasher)?;
        }
        Ok(hasher.finish())
    }

    /// A fingerprint of every schedule's row (`schedules.rs`), with its next time and how its
    /// last run went: apart from the tree's, since front ends read the schedules apart.
    fn schedules_print(&self) -> Result<u64> {
        let mut hasher = DefaultHasher::new();
        self.hash_table("schedules", &mut hasher)?;
        Ok(hasher.finish())
    }

    /// A fingerprint of every watch's row and what each started (`watches.rs`).
    fn watches_print(&self) -> Result<u64> {
        let mut hasher = DefaultHasher::new();
        self.hash_table("watches", &mut hasher)?;
        self.hash_table("watch_runs", &mut hasher)?;
        Ok(hasher.finish())
    }

    /// A fingerprint of the browser's lists of sites (`browser/sites.rs`).
    fn browser_sites_print(&self) -> Result<u64> {
        let mut hasher = DefaultHasher::new();
        self.hash_table("browser_sites", &mut hasher)?;
        Ok(hasher.finish())
    }

    /// A fingerprint of Claude Code's models kept per account (`claude_models.rs`): each
    /// account's list and the version it was read with, not when, so that reading the same
    /// list again changes nothing, while a list forgotten does.
    fn claude_models_print(&self) -> Result<u64> {
        let mut hasher = DefaultHasher::new();
        let sql = "SELECT account, version, models FROM claude_models ORDER BY account";
        self.hash_rows(sql, &mut hasher)?;
        Ok(hasher.finish())
    }

    /// A fingerprint of how keeping each agent up to date stands (`agent_upkeep.rs`), not of when
    /// it is next looked at, which no front end shows.
    fn upkeep_print(&self) -> Result<u64> {
        let mut hasher = DefaultHasher::new();
        let sql = "SELECT agent, kind, result FROM agent_upkeep ORDER BY id";
        self.hash_rows(sql, &mut hasher)?;
        Ok(hasher.finish())
    }

    /// Adds every row of `table` to a fingerprint, in the order of their ids.
    fn hash_table(&self, table: &str, hasher: &mut DefaultHasher) -> Result<()> {
        self.hash_rows(&format!("SELECT * FROM {table} ORDER BY id"), hasher)
    }

    /// Adds every row `sql` reads to a fingerprint, in its order.
    fn hash_rows(&self, sql: &str, hasher: &mut DefaultHasher) -> Result<()> {
        let mut statement = self.conn.prepare(sql)?;
        let columns = statement.column_count();
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            hash_row(row, columns, hasher)?;
        }
        Ok(())
    }
}

/// How a session's row stands once another process stored its events: what the last of them
/// is published with.
#[derive(Debug, Clone, Copy)]
struct Stands {
    status: SessionStatus,
    unread: bool,
    active_at: i64,
    status_since: Option<i64>,
}

impl Stands {
    fn of(session: &Session) -> Self {
        Self {
            status: session.status,
            unread: session.unread,
            active_at: session.active_at,
            status_since: session.status_since,
        }
    }
}

/// Adds the first `columns` values of `row` to a fingerprint.
fn hash_row(row: &rusqlite::Row<'_>, columns: usize, hasher: &mut DefaultHasher) -> Result<()> {
    for column in 0..columns {
        hash_value(row.get_ref(column)?, hasher);
    }
    Ok(())
}

/// Adds one value of a row to a fingerprint, its kind first, so that a null and a zero differ.
fn hash_value(value: ValueRef<'_>, hasher: &mut DefaultHasher) {
    match value {
        ValueRef::Null => 0_u8.hash(hasher),
        ValueRef::Integer(number) => (1_u8, number).hash(hasher),
        ValueRef::Real(number) => (2_u8, number.to_bits()).hash(hasher),
        ValueRef::Text(bytes) => (3_u8, bytes).hash(hasher),
        ValueRef::Blob(bytes) => (4_u8, bytes).hash(hasher),
    }
}

/// A file as last seen: when it was changed, and how long it was.
type FileSeen = (PathBuf, Option<SystemTime>, u64);

/// The files in `folder` whose names end in one of `endings`, as they are now.
fn files_in(folder: &Path, endings: &[&str]) -> Vec<FileSeen> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return vec![];
    };
    let named = |path: &Path| {
        let name = path.file_name().map(|name| name.to_string_lossy());
        name.is_some_and(|name| endings.iter().any(|ending| name.ends_with(ending)))
    };
    let seen = |entry: std::fs::DirEntry| {
        let path = entry.path();
        let meta = entry.metadata().ok().filter(std::fs::Metadata::is_file)?;
        named(&path).then(|| (path, meta.modified().ok(), meta.len()))
    };
    entries.flatten().filter_map(seen).collect()
}

/// The configuration files in the data directory and its `projects` folder, as they are now.
fn config_files(data_dir: &Path) -> Vec<FileSeen> {
    let endings = [".toml", ".json", ".css"];
    let mut files = files_in(data_dir, &endings);
    files.extend(files_in(&data_dir.join("projects"), &endings));
    files.sort();
    files
}

/// What was there at the last look.
#[derive(Debug)]
struct Seen {
    /// The database's `data_version`.
    version: i64,
    tree: u64,
    /// The records of running stacks and browsers.
    stacks: Vec<FileSeen>,
    files: Vec<FileSeen>,
    /// The latest acceptance of the user's stylesheet (`stylesheet.rs`), which writes no file
    /// and counts as a change of one.
    stylesheet: i64,
    /// The schedules' rows (`schedules.rs`).
    schedules: u64,
    /// The watches' rows, and what they started (`watches.rs`).
    watches: u64,
    /// Claude Code's models kept per account (`claude_models.rs`).
    models: u64,
    /// How keeping each agent up to date stands (`agent_upkeep.rs`).
    upkeep: u64,
    /// The browser's lists of sites (`browser/sites.rs`).
    sites: u64,
}

/// What changed between two looks.
#[derive(Debug, Default)]
struct Changes {
    tree: bool,
    agents: bool,
    /// The kinds of configuration that changed, as [`AgentEvent::ConfigChanged`] tells them:
    /// `file` for a file, `schedule` for the schedules, `watch` for the watches, `models` for
    /// the models agents offer and how keeping the agents up to date stands, `browser_sites` for
    /// the browser's sites.
    config: Vec<&'static str>,
}

impl Changes {
    fn between(last: &Seen, now: &Seen, agents_file: &Path) -> Self {
        let entries = |files: &[FileSeen]| files.iter().find(|file| file.0 == agents_file).cloned();
        let agents = entries(&last.files) != entries(&now.files);
        let files = last.files != now.files || last.stylesheet != now.stylesheet;
        let schedules = last.schedules != now.schedules;
        let watches = last.watches != now.watches;
        // An ACP agent's models are in `agents.toml`, and what reads them again on a change of
        // the models, such as an open picker, does not on a change of any file.
        let models = agents || last.models != now.models || last.upkeep != now.upkeep;
        let sites = last.sites != now.sites;
        let config = [
            ("file", files),
            ("schedule", schedules),
            ("watch", watches),
            (crate::claude_models::MODELS_CHANGED, models),
            (SITES_CHANGED, sites),
        ];
        Self {
            tree: last.tree != now.tree || last.stacks != now.stacks,
            agents,
            config: config
                .into_iter()
                .filter_map(|(kind, changed)| changed.then_some(kind))
                .collect(),
        }
    }
}

/// What this core knows of other processes on the same data.
#[derive(Debug, Default)]
pub(crate) struct Elsewhere {
    /// What was there at the last look; `None` before the first.
    seen: Mutex<Option<Seen>>,
    /// What each session another process runs waits on besides its turn, as its events said:
    /// permission requests and site questions ([`Open`]).
    open: Mutex<HashMap<i64, Open>>,
    /// The sessions with messages queued here while another process ran their agent: they go
    /// once that run is over.
    pub(crate) waiting: Mutex<HashSet<i64>>,
    /// Held from reading what other processes stored to publishing it, so that two readers,
    /// such as a look and a history being read, publish it in order and once.
    passing: Mutex<()>,
}

impl Elsewhere {
    /// The status and unread state an event another process stored leads to, worked out as
    /// that process did. Whether the agent left work in the background is that process's to
    /// know: the last event of each session in a look takes both from the session's row.
    /// `row` is the status the session's row has, for a site question asked: as it is now,
    /// after the look's events, which only an event that is not the session's last in the
    /// look is published with.
    fn after(
        &self,
        session: i64,
        event: &AgentEvent,
        row: Option<SessionStatus>,
    ) -> (Option<SessionStatus>, Option<bool>) {
        let mut open = lock(&self.open);
        let waits = open.entry(session).or_default();
        let status = waits.after(event, || row.unwrap_or(SessionStatus::Idle));
        if waits.none() {
            open.remove(&session);
        }
        let unread = matches!(event, AgentEvent::UserMessage { .. }).then_some(false);
        (status, unread)
    }
}

/// Publishes what other Swarmed processes on the same data write, looking every second, for as
/// long as the core is there: for a front end that stays, such as the app or `swarmed serve`.
///
/// That this process follows others is said in the locks of the agents it starts from when
/// this is called, not from when the looks begin: an agent started meanwhile, such as one
/// whose Remote Control is resumed as the app starts, would otherwise not say so.
pub fn follow_others(core: Arc<Core>) -> impl Future<Output = ()> + Send + 'static {
    core.live.follows_others.store(true, Ordering::Relaxed);
    async move {
        let mut looks = tokio::time::interval(LOOK_EVERY);
        // Nobody else holds the core once its front end has gone: there is nothing left to
        // tell.
        while Arc::strong_count(&core) > 1 {
            looks.tick().await;
            // A look that failed, such as one that found the database busy for longer than
            // SQLite waits, is made again next time.
            core.notice_others().ok();
        }
    }
}

impl Core {
    /// Publishes what other Swarmed processes on the same data, such as the command line,
    /// wrote since the last look, as if this core had written it: their sessions' events in
    /// order, with status and unread state, never one this core published itself;
    /// [`AgentEvent::TreeChanged`] when repositories, tasks or sessions changed or a stack was
    /// started or stopped; and [`AgentEvent::ConfigChanged`] when a configuration file changed
    /// on disk, or the schedules, the watches, the models agents offer, how keeping the agents up
    /// to date stands or the browser's sites did.
    /// A model, effort or supervision stored
    /// elsewhere for a session whose agent runs here is passed on to that agent
    /// (`settings_from_elsewhere`). Messages queued for a session whose agent ran elsewhere, or
    /// whose agent's program was being replaced, are sent once that is over.
    ///
    /// The first look takes stock of the tree and the files and says nothing of them. Events
    /// stored elsewhere since the core was opened are published from the first. A front end
    /// that stays runs [`follow_others`], which looks every second. Must be called from within
    /// a tokio runtime.
    ///
    /// A change of the tree also ends the actions this process runs in the background whose
    /// session was closed or task removed elsewhere, and the Swarmed that keeps house settles,
    /// at each look, the runs whose Swarmed went without ending them (`action_runs.rs`).
    pub fn notice_others(&self) -> Result<()> {
        self.house_if_free();
        self.window_say();
        let passing = lock(&self.elsewhere.passing);
        let (events, _) = self.store().events_elsewhere()?;
        // The events are passed on whatever this look finds: they are past the mark already,
        // and would not be read again.
        let changes = self.look_again();
        if changes.as_ref().is_ok_and(|changes| changes.tree) {
            self.live.publish_apart(AgentEvent::TreeChanged);
        }
        self.pass_on(events);
        drop(passing);
        let changes = changes?;
        if changes.tree {
            self.settings_from_elsewhere();
            // A session closed or a task removed elsewhere takes the runs held here along.
            self.action_runs_end_where_gone();
        }
        if changes.agents {
            // What could not be read is said in the problem banner, which reads it again.
            self.reload_agents().ok();
        }
        if changes.config.contains(&"file") {
            // The settings may say otherwise of agents' navigations now.
            self.browsers_hold_follow();
        }
        for kind in changes.config {
            let kind = kind.to_string();
            self.live.publish_apart(AgentEvent::ConfigChanged { kind });
        }
        self.send_what_waited();
        if lock(&self.house).is_some() {
            self.background_settle_gone()?;
            self.action_runs_settle()?;
        }
        Ok(())
    }

    /// A session's events, oldest first, once what other processes stored has been passed on,
    /// and the highest event id the read covered. What another process stored up to there has
    /// been published; what this process stored may not be yet, since it stores an event
    /// before it publishes it (`Live::note`), and a front end may hear an event after reading
    /// it. Every event of the session up to that id is returned, and what is stored after is
    /// left out and published later, so a front end that adds only what it hears above that id
    /// shows nothing twice.
    pub(crate) fn events_noticed(&self, id: i64) -> Result<SessionHistory> {
        let upto = self.others_noticed()?;
        let events = self.store().events_upto(id, upto)?;
        Ok(SessionHistory { events, upto })
    }

    /// Passes on the events other processes stored, and says how far a read of a session's
    /// events goes that starts now: the highest event id dealt with ([`Core::events_noticed`]).
    pub(crate) fn others_noticed(&self) -> Result<i64> {
        let passing = lock(&self.elsewhere.passing);
        let (events, upto) = self.store().events_elsewhere()?;
        self.pass_on(events);
        drop(passing);
        Ok(upto)
    }

    /// Takes the house if the Swarmed that kept it has gone, for a front end that stays (the app
    /// or `swarmed serve`, `presence.rs`): the first to arrive stops every stack when it quits,
    /// and an app shows the notices of what others run; with two open, the one left over does
    /// that once the other has quit.
    ///
    /// It also settles what the one that went left busy, as arriving first would have: that
    /// one, opened again, finds the house kept and settles nothing, and its sessions would
    /// count as working for good. The sessions this process runs are passed over.
    ///
    /// Taking it is published as [`AgentEvent::TreeChanged`], whether anything was settled or
    /// not, as settling publishes it: what only the house shows, such as the menu bar's icon
    /// (`inbox.rs`), shows here from then on, at once.
    fn house_if_free(&self) {
        if !self.stays || lock(&self.house).is_some() {
            return;
        }
        // One that cannot be taken now is tried again at the next look.
        if !self.keeps_house().unwrap_or(false) {
            return;
        }
        self.finish_removals();
        // Settling tells front ends to read the tree again. One that could not be settled now is
        // left as it is, as arriving would leave it, and taking the house is told all the same.
        if self.sessions_settle().is_err() {
            self.live.publish_apart(AgentEvent::TreeChanged);
        }
    }

    /// Publishes events another process stored, in order. The last of each session's carries
    /// the status and unread state its row has now, when it was last active and since when it
    /// stands so (`session_times.rs`), and an answer handed back carries the unread state,
    /// which is unread or not by what that process knew of work left in the background. A
    /// report of something left running, or the end of an agent, carries what the session has
    /// running in the background, worked out again here and kept on its row: a Swarmed that
    /// does not know that count stores the reports all the same.
    fn pass_on(&self, events: Vec<Stored>) {
        let last: HashMap<i64, usize> = events
            .iter()
            .enumerate()
            .map(|(at, stored)| (stored.session, at))
            .collect();
        let mut rows = HashMap::new();
        let read = |id: i64| self.session(id).ok().map(|row| Stands::of(&row));
        let mut row = |id: i64| *rows.entry(id).or_insert_with(|| read(id));
        for (at, stored) in events.into_iter().enumerate() {
            let Stored {
                id: event_id,
                session: session_id,
                event,
            } = stored;
            // Read before the lock on what is open is taken, which is never held with the
            // store's.
            let asked = matches!(event, AgentEvent::SiteAsked { .. });
            let before = asked.then(|| row(session_id)).flatten();
            let before = before.map(|stands| stands.status);
            let (status, unread) = self.elsewhere.after(session_id, &event, before);
            let is_last = last.get(&session_id) == Some(&at);
            let stands = (is_last || leaves_something_to_read(&event))
                .then(|| row(session_id))
                .flatten();
            let now = stands.filter(|_| is_last);
            let unread = stands.map_or(unread, |stands| Some(stands.unread));
            let background = self.store().background_after(session_id, &event);
            let published = SessionEvent {
                session_id,
                event_id: Some(event_id),
                status: now.map_or(status, |now| Some(now.status)),
                unread,
                background: background.ok().flatten(),
                active_at: now.map(|now| now.active_at),
                status_since: now.and_then(|now| now.status_since),
                event,
                elsewhere: true,
            };
            self.live.pass_on(&self.store, published);
        }
    }

    /// What changed since the last look; nothing at the first.
    fn look_again(&self) -> Result<Changes> {
        let version = self.store().data_version()?;
        let mut seen = lock(&self.elsewhere.seen);
        // The rows are read again only after another process committed.
        let (tree, stylesheet, schedules, watches, models, upkeep, sites) = match seen.as_ref() {
            Some(last) if last.version == version => (
                last.tree,
                last.stylesheet,
                last.schedules,
                last.watches,
                last.models,
                last.upkeep,
                last.sites,
            ),
            _ => {
                // One lock for all: two in one expression would wait on each other.
                let store = self.store();
                let tree = store.tree_print()?;
                let stylesheet = store.stylesheet_id()?;
                (
                    tree,
                    stylesheet,
                    store.schedules_print()?,
                    store.watches_print()?,
                    store.claude_models_print()?,
                    store.upkeep_print()?,
                    store.browser_sites_print()?,
                )
            }
        };
        let data = &self.paths.data_dir;
        let now = Seen {
            version,
            tree,
            stacks: [
                files_in(&data.join(STACK_RECORDS), &[".pid"]),
                files_in(&crate::browser::records(data), &[".pid"]),
            ]
            .concat(),
            files: config_files(data),
            stylesheet,
            schedules,
            watches,
            models,
            upkeep,
            sites,
        };
        let agents = self.paths.agents_config();
        let changes = seen.as_ref().map_or_else(Changes::default, |last| {
            Changes::between(last, &now, &agents)
        });
        *seen = Some(now);
        Ok(changes)
    }

    /// Passes on to each agent this process runs the settings another process stored for its
    /// session since the agent knew them, as `swarmed session set` stores them: as a change
    /// made here is passed on, a model from its next turn and an effort or compact window once
    /// its turn is over ([`Core::settings_told`]). What the change records, such as a change
    /// of supervision, that process recorded, and it reaches front ends with its other events.
    fn settings_from_elsewhere(&self) {
        let running = self.running_sessions().into_iter();
        for session in running.filter_map(|id| self.session(id).ok()) {
            // Its settings are read again where they are told, not taken from this row: a
            // change made here since it was read would otherwise be told back to what it was.
            self.settings_told(session.id, &session.agent, session.status);
        }
    }

    /// What became of a change of session `id`'s settings just stored, for its agent: told
    /// here, passed on by another Swarmed that runs it and follows what this one writes, or
    /// taken when the agent next starts.
    pub fn session_settings_reach(&self, id: i64) -> Result<SettingsReach> {
        self.session(id)?;
        if self.live.is_running(id) {
            return Ok(SettingsReach::Told);
        }
        let path = run_lock(&self.paths, id);
        let follows = std::fs::read_to_string(&path)
            .is_ok_and(|said| said.lines().any(|line| line == FOLLOWS_OTHERS));
        if follows && self.runs_elsewhere(id) {
            return Ok(SettingsReach::PassedOn);
        }
        Ok(SettingsReach::NextStart)
    }

    /// Sends what was queued for sessions whose agent could not start here, once it can: another
    /// process ran it, or its program was being replaced. A queue left standing here for another
    /// reason, such as a turn that failed or a task being set up, is not this one's to send.
    fn send_what_waited(&self) {
        let over: Vec<i64> = {
            let waiting = lock(&self.elsewhere.waiting);
            let over = waiting.iter().copied();
            over.filter(|id| !self.is_kept_from_starting(*id)).collect()
        };
        for id in over {
            lock(&self.elsewhere.waiting).remove(&id);
            let queues = &self.live.queues;
            let stands = self.live.is_running(id) || queues.held_for_setup(id);
            let sends = queues.is_waiting(id) && !stands;
            // A send that fails leaves the message in the queue, where the user sees it.
            sends.then(|| self.resume_queue_or_wait(id, Auth::default()).ok());
        }
    }

    /// Notes that a message was queued for session `id`: if another process runs its agent, or the
    /// agent's program is being replaced, the message goes once that is over. In a task that is not
    /// set up yet it waits for that all the same.
    pub(crate) fn queued_for(&self, id: i64) {
        let waits_for_setup = || self.waits_for_setup(id).unwrap_or(true);
        if self.runs_elsewhere(id) || (self.is_updating(id) && !waits_for_setup()) {
            self.goes_once_it_can(id);
        }
    }

    /// Has the queue of session `id` sent once its agent can start, at the next look that finds so.
    /// Asked for after what is to go was queued: a look between the two would find nothing to send.
    pub(crate) fn goes_once_it_can(&self, id: i64) {
        lock(&self.elsewhere.waiting).insert(id);
    }

    /// Starts session `id`'s agent for a message that no person sends now, but Swarmed or an agent.
    /// Whether it runs: not while its program is being replaced. The message is then not lost with
    /// the refusal but waits in the session's queue, for which the caller asks
    /// [`Core::goes_once_it_can`]. Told by the start itself: asked before it, a program whose
    /// replacing begins in between would refuse the start all the same.
    pub(crate) fn session_start_unless_updating(&self, id: i64, auth: Auth) -> Result<bool> {
        match self.session_start(id, auth) {
            Ok(()) => Ok(true),
            Err(Error::AgentUpdating(_)) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Sends what waits in session `id`'s queue, as [`Core::session_resume_queue`] does, where no
    /// person asks for it: that it goes on waiting while its agent's program is being replaced is
    /// no error then.
    pub(crate) fn resume_queue_or_wait(&self, id: i64, auth: Auth) -> Result<()> {
        match self.session_resume_queue(id, auth) {
            Err(Error::AgentUpdating(_)) => Ok(()),
            sent => sent,
        }
    }

    /// Whether session `id`'s agent cannot start here for now.
    fn is_kept_from_starting(&self, id: i64) -> bool {
        self.runs_elsewhere(id) || self.is_updating(id)
    }

    /// Whether the program session `id`'s agent runs is being replaced now.
    fn is_updating(&self, id: i64) -> bool {
        let session = self.session(id);
        session.is_ok_and(|it| agent_held(&self.paths, program_of(&self.paths, &it.agent)))
    }

    /// Deletes the lock on session `id`'s run, for a session that is going: nothing is to
    /// start it again. Not while another process holds it: a third would make a new one, lock
    /// it and start the session beside that process's agent.
    pub(crate) fn forget_run_lock(&self, id: i64) {
        if !self.runs_elsewhere(id) {
            std::fs::remove_file(run_lock(&self.paths, id)).ok();
        }
    }

    /// Refuses, with the first of them, if another process runs the agent of any of `ids`.
    pub(crate) fn none_run_elsewhere(&self, ids: &[i64]) -> Result<()> {
        match ids.iter().find(|id| self.runs_elsewhere(**id)) {
            Some(id) => Err(Error::RunsElsewhere(*id)),
            None => Ok(()),
        }
    }

    /// Whether another Swarmed process runs session `id`'s agent now.
    pub(crate) fn runs_elsewhere(&self, id: i64) -> bool {
        if lock(&self.live.runs_held).contains_key(&id) {
            return false;
        }
        held_elsewhere(&run_lock(&self.paths, id))
    }

    /// Whether any process runs session `id`'s agent now, this one or another.
    pub(crate) fn runs_anywhere(&self, id: i64) -> bool {
        // The lock is let go of before the other asks for it again.
        let here = lock(&self.live.runs_held).contains_key(&id);
        here || self.runs_elsewhere(id)
    }

    /// `error`, unless another Swarmed process runs session `id`'s agent, which says more.
    pub(crate) fn or_elsewhere(&self, id: i64, error: Error) -> Error {
        if self.runs_elsewhere(id) {
            Error::RunsElsewhere(id)
        } else {
            error
        }
    }

    /// The sessions whose agent another Swarmed process runs now.
    pub(crate) fn sessions_run_elsewhere(&self) -> Vec<i64> {
        let locks = files_in(&self.paths.data_dir.join(RUN_LOCKS), &[".lock"]);
        let id = |(path, ..): FileSeen| path.file_stem()?.to_str()?.parse::<i64>().ok();
        let ids = locks.into_iter().filter_map(id);
        ids.filter(|id| self.runs_elsewhere(*id)).collect()
    }

    /// Whether a session runs `agent`'s program ([`program_of`]), here or in another Swarmed on the
    /// same data. One whose run is claimed and whose agent has not started yet counts, and so does
    /// one of which it cannot be told what it runs on.
    pub(crate) fn agent_runs(&self, agent: &str) -> bool {
        let mut ids: Vec<i64> = lock(&self.live.runs_held).keys().copied().collect();
        ids.extend(self.sessions_run_elsewhere());
        let store = self.store();
        let on_it = |id: &i64| {
            store
                .session_by_id(*id)
                .map_or(true, |found| program_of(&self.paths, &found.agent) == agent)
        };
        ids.iter().any(on_it)
    }

    /// Whether this process shows the notices of session `id`, whose event another process
    /// stored. Only the Swarmed that keeps house does, so that two windows do not both
    /// interrupt the user; and not while the agent runs in a Swarmed that shows its own.
    pub(crate) fn shows_notices_of(&self, id: i64) -> bool {
        if lock(&self.house).is_none() {
            return false;
        }
        let path = run_lock(&self.paths, id);
        let shown_there = std::fs::read_to_string(&path)
            .is_ok_and(|said| said.lines().any(|line| line == SHOWS_NOTICES));
        !(shown_there && self.runs_elsewhere(id))
    }
}

impl Drop for Core {
    /// A core that goes lets go of the sessions it ran, of the actions it runs in the background,
    /// of the house and of having a window, as its process would by ending: a core opened on the
    /// same data after it, as a Swarmed started again, may run them, settle those runs and keep
    /// house. What of its agents is still on its way out is no longer any core's.
    fn drop(&mut self) {
        let mut held = lock(&self.live.runs_held);
        let ids: Vec<i64> = held.keys().copied().collect();
        for id in ids {
            let_go_run(&mut held, id);
        }
        drop(held);
        // So are the actions it runs in the background.
        self.action_runs_let_go();
        // Unlocked before it is closed, as in `let_go_run`.
        let locks = [&self.house, &self.window_held];
        for file in locks.into_iter().filter_map(|held| lock(held).take()) {
            file.unlock().ok();
        }
    }
}

/// Where the lock on session `id`'s run is.
fn run_lock(paths: &Paths, id: i64) -> PathBuf {
    paths.data_dir.join(RUN_LOCKS).join(format!("{id}.lock"))
}

/// Whether another holds the lock at `path`. Looking takes it for a moment, shared, if nobody
/// does.
pub(crate) fn held_elsewhere(path: &Path) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    match file.try_lock_shared() {
        Ok(()) => {
            // Unlocked before it is closed, as in `let_go_run`.
            file.unlock().ok();
            false
        }
        Err(TryLockError::WouldBlock) => true,
        Err(TryLockError::Error(_)) => false,
    }
}

/// Lets go of the lock on session `id`'s run, if `held` has it. It is unlocked before it is
/// closed: a process another thread starts meanwhile holds every open file of this one until
/// it has become the program it was started as, and closing alone would leave the lock held
/// for that long.
pub(crate) fn let_go_run(held: &mut HashMap<i64, File>, id: i64) {
    if let Some(file) = held.remove(&id) {
        file.unlock().ok();
    }
}

/// Takes the lock that says session `id`'s agent, `agent`, runs in this process, which `live` holds
/// until the agent has gone. Refused while another process holds it. Taking it again changes
/// nothing.
///
/// Refused too while the program it runs ([`program_of`]) is being replaced
/// ([`Error::AgentUpdating`]). That is asked once the session's lock is held, as
/// [`Core::agent_runs`] is asked once the agent's is ([`claim_agent`]): whichever of the two came
/// second sees the other, so neither a session starts on half a program, nor is a program replaced
/// under a session.
pub(crate) fn claim_run(live: &Live, paths: &Paths, id: i64, agent: &str) -> Result<()> {
    let mut held = lock(&live.runs_held);
    if held.contains_key(&id) {
        return Ok(());
    }
    let mut file = lock_file(&run_lock(paths, id))?;
    if !taken(&file)? {
        return Err(Error::RunsElsewhere(id));
    }
    let program = program_of(paths, agent);
    if agent_held(paths, program) {
        // Unlocked before it is closed, as in `let_go_run`.
        file.unlock().ok();
        return Err(Error::AgentUpdating(name_of(program).to_string()));
    }
    // Who holds it, for whoever reads the file, whether that one shows notices itself, and
    // whether it passes on a change of settings made elsewhere.
    let said_if = |flag: &AtomicBool, words: &'static str| {
        if flag.load(Ordering::Relaxed) {
            words
        } else {
            ""
        }
    };
    let shows = said_if(&live.window, SHOWS_NOTICES);
    let follows = said_if(&live.follows_others, FOLLOWS_OTHERS);
    let said = format!("{}\n{shows}\n{follows}\n", std::process::id());
    // Nothing depends on the words but notices, which are shown twice at worst, and what a
    // command that changed a session's settings says became of the change.
    file.set_len(0)
        .and_then(|()| file.write_all(said.as_bytes()))
        .ok();
    held.insert(id, file);
    Ok(())
}

/// The file at `path`, to lock, made with its folder if it is not there. To be read too, by a program
/// an agent's lock is lent to ([`AgentHeld::lent`]).
pub(crate) fn lock_file(path: &Path) -> Result<File> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut options = OpenOptions::new();
    options.create(true).truncate(false).read(true).write(true);
    Ok(options.open(path)?)
}

/// Where the lock on `agent`'s program is.
fn agent_lock(paths: &Paths, agent: &str) -> PathBuf {
    paths
        .data_dir
        .join(AGENT_LOCKS)
        .join(format!("{agent}.lock"))
}

/// The lock on an agent's program: no session starts on the agent while it is held, in any Swarmed
/// on the same data. It is held for as long as this is there, and for as long as a program has it
/// that it was lent to.
#[derive(Debug)]
pub(crate) struct AgentHeld {
    file: File,
    /// Whether a program has it too.
    lent: bool,
}

impl AgentHeld {
    /// The lock for the program that replaces the agent's to hold open: whatever becomes of this
    /// process, the lock stays held until that program has ended too. Read, it is empty.
    pub(crate) fn lent(&mut self) -> Result<File> {
        let file = self.file.try_clone()?;
        self.lent = true;
        Ok(file)
    }

    /// Notes that the program it was lent to has ended.
    pub(crate) fn given_back(&mut self) {
        self.lent = false;
    }
}

impl Drop for AgentHeld {
    fn drop(&mut self) {
        // Unlocked before it is closed, as in `let_go_run`: also what a program that ended left
        // running holds it no more. While that program runs it is only closed: the file it was
        // lent is the same open file, and unlocking one unlocks both.
        if !self.lent {
            self.file.unlock().ok();
        }
    }
}

/// Takes the lock on `agent`'s program, or `None` while another has it. What runs on the agent is
/// asked after that and not before ([`claim_run`]).
pub(crate) fn claim_agent(paths: &Paths, agent: &str) -> Result<Option<AgentHeld>> {
    let file = lock_file(&agent_lock(paths, agent))?;
    Ok(taken(&file)?.then(|| AgentHeld { file, lent: false }))
}

/// Whether `agent`'s program is being replaced now, by any Swarmed on the same data or by what one
/// that has gone left running.
pub(crate) fn agent_held(paths: &Paths, agent: &str) -> bool {
    held_elsewhere(&agent_lock(paths, agent))
}

/// Locks `file` for this process alone, trying again for a moment. Whether it was locked.
pub(crate) fn taken(file: &File) -> Result<bool> {
    taken_by(|| file.try_lock())
}

/// Locks `file` for this process and any other that does the same, trying again for a moment.
/// Whether it was locked.
pub(crate) fn taken_shared(file: &File) -> Result<bool> {
    taken_by(|| file.try_lock_shared())
}

fn taken_by(try_it: impl Fn() -> std::result::Result<(), TryLockError>) -> Result<bool> {
    for attempt in 1..=CLAIM_TRIES {
        match try_it() {
            Ok(()) => return Ok(true),
            Err(TryLockError::WouldBlock) if attempt < CLAIM_TRIES => {
                std::thread::sleep(CLAIM_PAUSE);
            }
            Err(TryLockError::WouldBlock) => return Ok(false),
            Err(TryLockError::Error(error)) => return Err(error.into()),
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::own_config::tests::paths_in;

    #[test]
    fn a_site_question_another_process_asked_is_followed_over_the_row_the_look_finds() {
        use SessionStatus::{Idle, Waiting, Working};
        let elsewhere = Elsewhere::default();
        let after = |event: &AgentEvent, row| elsewhere.after(7, event, row).0;
        let asked = |id: &str| AgentEvent::SiteAsked {
            request_id: id.into(),
            host: "example.com".into(),
            url: "https://example.com/".into(),
            tab: "T1".into(),
            local: false,
        };
        let answered = |id: &str| AgentEvent::SiteAnswered {
            request_id: id.into(),
            answer: crate::agent::SiteAnswer::Once,
        };
        let text = AgentEvent::Text { text: "on".into() };
        let turn_done = AgentEvent::TurnDone {
            is_error: false,
            result: None,
            cost_usd: None,
            duration_ms: None,
            tokens: None,
        };
        // The row as the look finds it waits already: the other process recorded the question.
        assert_eq!(after(&asked("s"), Some(Waiting)), Some(Waiting));
        // Its turn goes on and ends meanwhile, still waiting on the user.
        assert_eq!(after(&text, None), Some(Waiting));
        assert_eq!(after(&turn_done, None), Some(Waiting));
        // Answered, the session is what its turn left it.
        assert_eq!(after(&answered("s"), None), Some(Idle));
        assert!(lock(&elsewhere.open).is_empty());
        // Answered before its turn ended, it waits by the row's word until the turn says more.
        assert_eq!(after(&asked("t"), Some(Waiting)), Some(Waiting));
        assert_eq!(after(&answered("t"), None), Some(Waiting));
        assert_eq!(after(&text, None), Some(Working));
        assert!(lock(&elsewhere.open).is_empty());
    }

    #[test]
    fn only_configuration_files_are_watched() {
        let dir = tempfile::tempdir().expect("test setup");
        let projects = dir.path().join("projects");
        std::fs::create_dir(&projects).expect("test setup");
        for name in [
            "settings.toml",
            "layout.json",
            "style.css",
            "swarmed.db",
            "notes.txt",
        ] {
            std::fs::write(dir.path().join(name), "").expect("test setup");
        }
        std::fs::write(projects.join("demo.actions.toml"), "").expect("test setup");
        std::fs::create_dir(dir.path().join("folder.toml")).expect("test setup");
        let names: Vec<String> = config_files(dir.path())
            .into_iter()
            .map(|(path, ..)| path.file_name().expect("named").to_string_lossy().into())
            .collect();
        // By their whole paths: `projects/` sorts between the two.
        assert_eq!(
            names,
            [
                "layout.json",
                "demo.actions.toml",
                "settings.toml",
                "style.css"
            ]
        );
    }

    #[test]
    fn a_change_to_agents_toml_is_told_from_a_change_to_another_file() {
        let file = |name: &str, len: u64| (PathBuf::from(name), None, len);
        let seen = |files: Vec<FileSeen>| Seen {
            version: 1,
            tree: 7,
            stacks: vec![],
            files,
            stylesheet: 3,
            schedules: 5,
            watches: 7,
            models: 9,
            upkeep: 13,
            sites: 11,
        };
        let before = seen(vec![file("agents.toml", 1), file("settings.toml", 1)]);
        let settings = seen(vec![file("agents.toml", 1), file("settings.toml", 2)]);
        let agents = seen(vec![file("agents.toml", 2), file("settings.toml", 1)]);
        let path = Path::new("agents.toml");
        let changed = Changes::between(&before, &settings, path);
        assert!(changed.config == ["file"] && !changed.agents && !changed.tree);
        let changed = Changes::between(&before, &agents, path);
        // It holds the models of every agent but Claude Code, which pickers read again for.
        assert!(changed.config == ["file", "models"] && changed.agents);
        // A stylesheet accepted writes no file, and counts as a file changed.
        let accepted = Seen {
            stylesheet: 4,
            ..seen(vec![file("agents.toml", 1), file("settings.toml", 1)])
        };
        let changed = Changes::between(&before, &accepted, path);
        assert!(changed.config == ["file"] && !changed.agents && !changed.tree);
        // A schedule changed is told apart from a file.
        let scheduled = Seen {
            schedules: 6,
            ..seen(vec![file("agents.toml", 1), file("settings.toml", 1)])
        };
        let changed = Changes::between(&before, &scheduled, path);
        assert!(changed.config == ["schedule"] && !changed.agents && !changed.tree);
        let watched = Seen {
            watches: 8,
            ..seen(vec![file("agents.toml", 1), file("settings.toml", 1)])
        };
        let changed = Changes::between(&before, &watched, path);
        assert!(changed.config == ["watch"] && !changed.agents && !changed.tree);
        let listed = Seen {
            models: 10,
            ..seen(vec![file("agents.toml", 1), file("settings.toml", 1)])
        };
        let changed = Changes::between(&before, &listed, path);
        assert!(changed.config == ["models"] && !changed.agents && !changed.tree);
        let kept_up = Seen {
            upkeep: 14,
            ..seen(vec![file("agents.toml", 1), file("settings.toml", 1)])
        };
        let changed = Changes::between(&before, &kept_up, path);
        assert!(changed.config == ["models"] && !changed.agents && !changed.tree);
        let sites = Seen {
            sites: 12,
            ..seen(vec![file("agents.toml", 1), file("settings.toml", 1)])
        };
        let changed = Changes::between(&before, &sites, path);
        assert!(changed.config == ["browser_sites"] && !changed.agents && !changed.tree);
    }

    #[test]
    fn a_lock_held_by_one_holder_is_refused_to_another_until_let_go() {
        let dir = tempfile::tempdir().expect("test setup");
        let paths = paths_in(dir.path());
        let (here, there) = (Live::default(), Live::default());
        claim_run(&here, &paths, 4, "claude").expect("taken");
        claim_run(&here, &paths, 4, "claude").expect("taken again");
        assert!(held_elsewhere(&run_lock(&paths, 4)));
        let refused = claim_run(&there, &paths, 4, "claude");
        assert!(
            matches!(refused, Err(Error::RunsElsewhere(4))),
            "{refused:?}"
        );
        let_go_run(&mut lock(&here.runs_held), 4);
        assert!(!held_elsewhere(&run_lock(&paths, 4)));
        claim_run(&there, &paths, 4, "claude").expect("taken once let go");
    }

    #[test]
    fn no_session_starts_on_an_agent_whose_program_is_being_replaced() {
        let dir = tempfile::tempdir().expect("test setup");
        let paths = paths_in(dir.path());
        let live = Live::default();
        let held = claim_agent(&paths, "codex").expect("asks");
        assert!(held.is_some());
        assert!(claim_agent(&paths, "codex").expect("asks").is_none());
        let refused = claim_run(&live, &paths, 4, "codex");
        assert!(
            matches!(&refused, Err(Error::AgentUpdating(name)) if name == "Codex"),
            "{refused:?}"
        );
        // The refusal keeps no lock, here or for others, and another agent's sessions start.
        assert!(lock(&live.runs_held).is_empty());
        assert!(!held_elsewhere(&run_lock(&paths, 4)));
        claim_run(&live, &paths, 5, "claude").expect("taken");
        drop(held);
        claim_run(&live, &paths, 4, "codex").expect("taken once it is done");
        assert!(claim_agent(&paths, "codex").expect("asks").is_some());
    }
}
