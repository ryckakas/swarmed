//! What waits for the user and what runs, across every repository: what the menu bar's icon
//! lists, and `swarmed inbox` prints (#699).
//!
//! - **Built from what the core decides already.** A session's status, its unread flag and
//!   what it runs in the background ([`Session::unread`], [`BackgroundCount`]) are on its row,
//!   and the rows another Swarmed writes are in the same database: what another Swarmed runs is
//!   in it, as the tree has it. Nothing here is stored or published.
//! - **The sidebar's order.** The chats first, then the repositories as the sidebar lists them;
//!   in each, its tasks that are not removed, then their sessions, each under the one it works
//!   for ([`nested_sessions`]). What waits is grouped as the window's inbox groups it (⌘I,
//!   `inbox.ts`): those that need the user (a decision waits), then those that failed, then
//!   those holding an answer nobody has looked at, each group in that order.
//! - **A snoozed session** (`snooze.rs`) is left out of what waits, and of the count, until it
//!   wakes, which [`Inbox::wakes_at`] says. Running work is never hidden: one that works stays
//!   among what runs.
//! - **What an architect decides** (`deciding.rs`) does not wait for the user: a session whose
//!   request an architect has is among what runs, until it is answered or comes back to the user.
//! - **What runs** is the sessions whose agent works, then the idle ones with work left in the
//!   background. One that works with an earlier answer unread runs, as the inbox has it: it is
//!   not done.
//! - **Whether anything works at all** is asked every two seconds to keep the Mac awake
//!   (`keep_awake.rs`). `Core::anything_works` tells it by the same rule, with nothing listed: it
//!   reads a few numbers of each open session, not its title, its place and its latest event. It
//!   also counts what has no line here: what a session that waits for the user left running, a
//!   task's setup, and a `commit` or `push` hook of this process.
//! - **The count** is the Dock's: the sessions waiting for a decision, plus those unread
//!   whatever their status, snoozed ones aside, in tasks that are not removed.
//! - **What is said of each** ([`Inbox::lines`]) is decided here, so that the menu and the
//!   command say the same: "title, repository / task · 20 min", with the age written as the
//!   window's rows write it (`shortAge` in `cleanup.ts`) and the chats named as the sidebar
//!   names them in the user's style. What runs says "runs", or what runs in the background.
//!
//! A front end that keeps the list in sight reads it again when an event could change it
//! ([`changes_inbox`]), and when [`Inbox::look_again_at`] says: a snooze ends, or an age moves
//! on, without any event.

use rusqlite::params;
use serde::Serialize;

use crate::Core;
use crate::account_usage::seconds_now;
use crate::agent::AgentEvent;
use crate::background::BackgroundCount;
use crate::error::Result;
use crate::parents::nested_sessions;
use crate::sessions::{Session, SessionEvent, SessionStatus};
use crate::settings::Style;
use crate::snooze::snoozed_at;
use crate::store::{Project, Store, Task};

/// How long a title is shown before it is cut, in characters.
const TITLE_SHOWN: usize = 50;

/// How often what is listed is read again while anything is, in seconds, though nothing
/// happened: the ages it shows move on.
const AGES_MOVE_EVERY: i64 = 60;

/// What waits for the user and what runs, in the sidebar's order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Inbox {
    /// The sessions that wait for the user: those that need a decision, then those that
    /// failed, then those holding an answer nobody has looked at. Snoozed ones are left out.
    pub waits: Vec<InboxItem>,
    /// The sessions whose agent works, then the idle ones with work in the background,
    /// snoozed ones too.
    pub runs: Vec<InboxItem>,
    /// What the Dock's count says: the sessions waiting for a decision, plus those unread
    /// whatever their status, snoozed ones aside.
    pub count: u32,
    /// When the first snoozed session that would be listed or counted wakes, in seconds since
    /// 1970; `None` for none.
    pub wakes_at: Option<i64>,
}

/// One session in the inbox, with what it is listed for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InboxItem {
    /// The session, by its id.
    pub session_id: i64,
    /// Why it is listed.
    pub kind: InboxKind,
    /// Its title, whole.
    pub title: String,
    /// Its repository's name, or the chats' as the sidebar names them in the user's style.
    pub project: String,
    /// Its task's name.
    pub task: String,
    /// Since when it has stood as it does, in seconds since 1970: when its status or unread
    /// flag last changed, or, where that is not known, when it was last active.
    pub since: i64,
    /// What its agent has running in the background.
    pub background: BackgroundCount,
}

/// Why a session is in the inbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxKind {
    /// A decision waits: a tool request, a question, a plan.
    NeedsYou,
    /// Its agent stopped with an error.
    Failed,
    /// It holds an answer nobody has looked at.
    Unread,
    /// Its agent works.
    Works,
    /// It is idle, with work left in the background.
    InBackground,
}

/// A part of what [`Inbox::lines`] says, under a heading of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxSection {
    /// The sessions a decision waits on.
    NeedsYou,
    /// The sessions whose agent failed.
    Failed,
    /// The sessions holding an answer nobody has looked at.
    Unread,
    /// The sessions at work, in the foreground or the background.
    Runs,
}

impl InboxSection {
    /// The sections, in the order they are said.
    const ALL: [Self; 4] = [Self::NeedsYou, Self::Failed, Self::Unread, Self::Runs];

    /// Its heading: "Needs you", "Failed", "Unread", "Runs".
    #[must_use]
    pub fn heading(self) -> &'static str {
        match self {
            Self::NeedsYou => "Needs you",
            Self::Failed => "Failed",
            Self::Unread => "Unread",
            Self::Runs => "Runs",
        }
    }

    /// Whether a session listed as `kind` is said in this section.
    fn holds(self, kind: InboxKind) -> bool {
        match self {
            Self::NeedsYou => kind == InboxKind::NeedsYou,
            Self::Failed => kind == InboxKind::Failed,
            Self::Unread => kind == InboxKind::Unread,
            Self::Runs => matches!(kind, InboxKind::Works | InboxKind::InBackground),
        }
    }
}

/// One line of what the inbox says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxLine {
    /// A section's heading.
    Heading(InboxSection),
    /// A session, and what is said of it: "title, repository / task · 20 min".
    Session {
        /// The session, by its id.
        id: i64,
        /// What is said of it.
        said: String,
    },
    /// How many more sessions a section has than were said.
    More {
        /// The section they are in.
        section: InboxSection,
        /// How many.
        count: usize,
    },
}

impl InboxLine {
    /// The line in words: a heading, what is said of a session, or "3 more".
    #[must_use]
    pub fn said(&self) -> String {
        match self {
            Self::Heading(section) => section.heading().to_string(),
            Self::Session { said, .. } => said.clone(),
            Self::More { count, .. } => format!("{count} more"),
        }
    }
}

/// How much runs, for what is drawn moving.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    /// Nothing runs.
    Still,
    /// Only commands left running in the background, often on purpose, said more quietly as
    /// the sidebar says them.
    Quiet,
    /// An agent works, or a sub-agent does in the background: a session is not done.
    Busy,
}

/// A session with the repository and task it is in.
struct Placed<'a> {
    project: &'a Project,
    task: &'a Task,
    session: Session,
}

impl Inbox {
    /// What waits and what runs among `sessions` at `now`, in seconds since 1970, in the
    /// sidebar's order: `projects` and `tasks` in the store's order, each task's sessions in
    /// its own. The chats are named as the sidebar names them in `style`.
    #[must_use]
    pub fn of(
        projects: &[Project],
        tasks: &[Task],
        sessions: &[Session],
        style: Style,
        now: i64,
    ) -> Self {
        let sessions: Vec<Session> = sessions.iter().cloned().map(as_the_user_has_it).collect();
        let placed = in_sidebar_order(projects, tasks, &sessions);
        let chats = chats_named(style);
        let listed = |kind: InboxKind, is: &dyn Fn(&Session) -> Option<InboxKind>| {
            placed
                .iter()
                .filter(|placed| is(&placed.session) == Some(kind))
                .map(|placed| item(placed, kind, chats))
                .collect::<Vec<_>>()
        };
        let waits_now = |session: &Session| waits_as(session, now);
        let waits = [InboxKind::NeedsYou, InboxKind::Failed, InboxKind::Unread]
            .into_iter()
            .flat_map(|kind| listed(kind, &waits_now))
            .collect();
        let runs = [InboxKind::Works, InboxKind::InBackground]
            .into_iter()
            .flat_map(|kind| listed(kind, &runs_as))
            .collect();
        let (count, wakes_at) = counted(&placed, now);
        Self {
            waits,
            runs,
            count,
            wakes_at,
        }
    }

    /// What the inbox says at `now`, in seconds since 1970: each section that has anything,
    /// Needs you, Failed, Unread and Runs, under its heading, with at most `cap` sessions in
    /// each and a line saying how many more there are; `None` says every one. Nothing at all
    /// while nothing is listed.
    #[must_use]
    pub fn lines(&self, now: i64, cap: Option<usize>) -> Vec<InboxLine> {
        InboxSection::ALL
            .into_iter()
            .flat_map(|section| section_lines(section, self.listed_in(section), now, cap))
            .collect()
    }

    /// The list a section's sessions are in.
    fn listed_in(&self, section: InboxSection) -> &[InboxItem] {
        match section {
            InboxSection::NeedsYou | InboxSection::Failed | InboxSection::Unread => &self.waits,
            InboxSection::Runs => &self.runs,
        }
    }

    /// How much runs: busy while an agent works, or a sub-agent does in the background;
    /// quiet while only commands run there; still while nothing runs.
    #[must_use]
    pub fn motion(&self) -> Motion {
        let busy = self
            .runs
            .iter()
            .any(|item| item.kind == InboxKind::Works || item.background.agents > 0);
        if busy {
            Motion::Busy
        } else if self.runs.is_empty() {
            Motion::Still
        } else {
            Motion::Quiet
        }
    }

    /// When to read the inbox again though nothing happened, for one read at `now`, in seconds
    /// since 1970: when a snoozed session wakes, or a minute on while anything is listed, since
    /// the ages it shows move on, whichever comes first. `None` while nothing is listed or
    /// snoozed.
    #[must_use]
    pub fn look_again_at(&self, now: i64) -> Option<i64> {
        let listed = !(self.waits.is_empty() && self.runs.is_empty());
        let ages = listed.then_some(now + AGES_MOVE_EVERY);
        [self.wakes_at, ages].into_iter().flatten().min()
    }
}

/// Whether `event` could change what the inbox lists or says.
///
/// It could if it carries a session's status, unread flag, background count or since when it
/// stands so, or changes the tree (a title, a session closed or deleted, an order, a task
/// removed, whom a session works for), or the configuration, which holds the style the chats
/// are named in. Events another Swarmed stored count the same.
#[must_use]
pub fn changes_inbox(event: &SessionEvent) -> bool {
    let carries = event.status.is_some()
        || event.unread.is_some()
        || event.background.is_some()
        || event.status_since.is_some();
    carries
        || matches!(
            event.event,
            AgentEvent::Renamed { .. }
                | AgentEvent::Closed
                | AgentEvent::Deleted
                | AgentEvent::Reordered { .. }
                | AgentEvent::TreeChanged
                | AgentEvent::TaskRemoved { .. }
                | AgentEvent::ParentChanged { .. }
                | AgentEvent::RequestPut { .. }
                | AgentEvent::ConfigChanged { .. }
        )
}

/// `session` as it stands for the user ([`status_for_the_user`]).
fn as_the_user_has_it(mut session: Session) -> Session {
    session.status = status_for_the_user(session.status, session.waits_on);
    session
}

/// How a session with `status` stands for the user: one that waits for an architect's decision
/// (`deciding.rs`), the one `waits_on` names, works.
fn status_for_the_user(status: SessionStatus, waits_on: Option<i64>) -> SessionStatus {
    if status == SessionStatus::Waiting && waits_on.is_some() {
        SessionStatus::Working
    } else {
        status
    }
}

/// What of a session's row says whether anything of it works.
#[derive(Debug, Clone, Copy)]
struct Doing {
    id: i64,
    status: SessionStatus,
    waits_on: Option<i64>,
    background: BackgroundCount,
}

impl Doing {
    /// Whether its agent works, by its row.
    fn agent_works(self) -> bool {
        status_for_the_user(self.status, self.waits_on) == SessionStatus::Working
    }
}

impl Store {
    /// What each open session of a task that is not removed is doing.
    fn sessions_doing(&self) -> Result<Vec<Doing>> {
        let mut statement = self.conn.prepare(
            "SELECT s.id, s.status, s.waits_on, s.background_agents, \
                    s.background_commands + s.background_actions \
             FROM sessions s JOIN tasks t ON t.id = s.task_id \
             WHERE s.closed_at IS NULL AND t.archived_at IS NULL",
        )?;
        let rows = statement.query_map(params![], |row| {
            Ok(Doing {
                id: row.get(0)?,
                status: SessionStatus::parse(&row.get::<_, String>(1)?),
                waits_on: row.get(2)?,
                background: BackgroundCount {
                    agents: row.get(3)?,
                    commands: row.get(4)?,
                },
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// What the sidebar calls the chats in `style`, as the window's words do (`wording.ts`).
fn chats_named(style: Style) -> &'static str {
    match style {
        Style::Plain | Style::Swarm => "General",
        Style::Colony => "Commons",
    }
}

/// The open sessions of the tasks that are not removed, each with its task and repository, in
/// the sidebar's order: the chats first, then the repositories in `projects`' order, each
/// one's tasks in `tasks`' order, each task's sessions under the ones they work for.
fn in_sidebar_order<'a>(
    projects: &'a [Project],
    tasks: &'a [Task],
    sessions: &[Session],
) -> Vec<Placed<'a>> {
    let homes = projects.iter().filter(|project| project.chats);
    let repositories = projects.iter().filter(|project| !project.chats);
    let shown = homes.chain(repositories).flat_map(|project| {
        tasks
            .iter()
            .filter(move |task| task.project_id == project.id && !task.archived)
            .map(move |task| (project, task))
    });
    let mut placed = Vec::new();
    for (project, task) in shown {
        let own: Vec<Session> = sessions
            .iter()
            .filter(|session| session.task_id == task.id)
            .cloned()
            .collect();
        let nested = nested_sessions(&own).into_iter();
        placed.extend(nested.map(|(session, _)| Placed {
            project,
            task,
            session: session.clone(),
        }));
    }
    placed
}

/// What the Dock's count says of `placed` at `now`, and when the first snoozed session that
/// it would count, or that would wait, wakes.
fn counted(placed: &[Placed<'_>], now: i64) -> (u32, Option<i64>) {
    let mut count: u32 = 0;
    let mut wakes_at: Option<i64> = None;
    for session in placed.iter().map(|placed| &placed.session) {
        let waiting = session.status == SessionStatus::Waiting;
        if !(waiting || session.unread || waits_kind(session).is_some()) {
            continue;
        }
        if snoozed_at(session, now) {
            wakes_at = [wakes_at, session.snoozed_until]
                .into_iter()
                .flatten()
                .min();
            continue;
        }
        count = count.saturating_add(u32::from(waiting) + u32::from(session.unread));
    }
    (count, wakes_at)
}

/// Why `session` waits for the user, snooze aside.
fn waits_kind(session: &Session) -> Option<InboxKind> {
    match session.status {
        SessionStatus::Waiting => Some(InboxKind::NeedsYou),
        SessionStatus::Errored => Some(InboxKind::Failed),
        SessionStatus::Idle if session.unread => Some(InboxKind::Unread),
        SessionStatus::Idle | SessionStatus::Working => None,
    }
}

/// Why `session` waits for the user at `now`: never while it is snoozed.
fn waits_as(session: &Session, now: i64) -> Option<InboxKind> {
    waits_kind(session).filter(|_| !snoozed_at(session, now))
}

/// Why `session` is among what runs, snoozed or not: running work is never hidden.
fn runs_as(session: &Session) -> Option<InboxKind> {
    match session.status {
        SessionStatus::Working => Some(InboxKind::Works),
        SessionStatus::Idle if session.background.any() => Some(InboxKind::InBackground),
        _ => None,
    }
}

/// `placed`'s session in the inbox as `kind`, its repository named `chats` if it is the
/// chats'.
fn item(placed: &Placed<'_>, kind: InboxKind, chats: &str) -> InboxItem {
    let session = &placed.session;
    let project = if placed.project.chats {
        chats.to_string()
    } else {
        placed.project.name.clone()
    };
    InboxItem {
        session_id: session.id,
        kind,
        title: session.title.clone(),
        project,
        task: placed.task.name.clone(),
        since: session.status_since.unwrap_or(session.active_at),
        background: session.background,
    }
}

/// A section's lines: its heading and at most `cap` of its sessions in `listed`, with how many
/// more there are, or none while it has nothing.
fn section_lines(
    section: InboxSection,
    listed: &[InboxItem],
    now: i64,
    cap: Option<usize>,
) -> Vec<InboxLine> {
    let items: Vec<&InboxItem> = listed
        .iter()
        .filter(|item| section.holds(item.kind))
        .collect();
    if items.is_empty() {
        return Vec::new();
    }
    let shown = cap.unwrap_or(items.len()).min(items.len());
    let mut lines = vec![InboxLine::Heading(section)];
    lines.extend(items[..shown].iter().map(|item| InboxLine::Session {
        id: item.session_id,
        said: said_of(item, now),
    }));
    if shown < items.len() {
        lines.push(InboxLine::More {
            section,
            count: items.len() - shown,
        });
    }
    lines
}

/// What is said of `item` at `now`: "title, repository / task · 20 min" for what waits, and
/// for what runs "· runs" or what runs in the background.
fn said_of(item: &InboxItem, now: i64) -> String {
    let after = match item.kind {
        InboxKind::Works => "runs".to_string(),
        InboxKind::InBackground => item.background.said().unwrap_or_else(|| "runs".into()),
        InboxKind::NeedsYou | InboxKind::Failed | InboxKind::Unread => short_age(item.since, now),
    };
    format!(
        "{}, {} / {} · {after}",
        title_shown(&item.title),
        item.project,
        item.task
    )
}

/// A title on one line, cut with "…" past [`TITLE_SHOWN`] characters.
fn title_shown(title: &str) -> String {
    let words: Vec<&str> = title.split_whitespace().collect();
    let line = words.join(" ");
    if line.chars().count() <= TITLE_SHOWN {
        return line;
    }
    let kept: String = line.chars().take(TITLE_SHOWN - 1).collect();
    format!("{}…", kept.trim_end())
}

/// How long it has been since `since` at `now`, both in seconds since 1970, in a few letters.
///
/// Written as the window's rows write it (`shortAge` in `cleanup.ts`): "now", "20 min", "2h",
/// then "3 days", "2 weeks", "5 months", "2 years".
fn short_age(since: i64, now: i64) -> String {
    let minutes = (now - since).max(0) / 60;
    if minutes < 1 {
        return "now".to_string();
    }
    if minutes < 60 {
        return format!("{minutes} min");
    }
    if minutes < 24 * 60 {
        return format!("{}h", minutes / 60);
    }
    let days = minutes / (24 * 60);
    let (count, unit) = match days {
        ..14 => (days, "day"),
        14..60 => (days / 7, "week"),
        60..730 => (days / 30, "month"),
        _ => (days / 365, "year"),
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural}")
}

impl Core {
    /// What waits for the user and what runs now, across every repository and the chats, in
    /// the sidebar's order, what another Swarmed runs included ([`Inbox`]).
    pub fn inbox(&self) -> Result<Inbox> {
        let style = self.settings()?.style;
        let (projects, tasks, sessions) = {
            let store = self.store();
            (store.projects()?, store.tasks_all()?, store.sessions_all()?)
        };
        Ok(Inbox::of(
            &projects,
            &tasks,
            &sessions,
            style,
            seconds_now(),
        ))
    }

    /// Whether anything works on this Mac now: an agent, what one left running in the background,
    /// an action run there, a task's setup, or a `commit` or `push` hook of this process, the only
    /// one that knows of those. For what asks nothing else, and often (see the module's doc).
    ///
    /// A session whose agent no process runs does not work, whatever its row says: a Swarmed that
    /// was killed in the middle of a turn leaves the row as it was, until one next arrives.
    pub(crate) fn anything_works(&self) -> Result<bool> {
        let sessions = self.store().sessions_doing()?;
        let works = |session: &Doing| {
            session.background.any() || (session.agent_works() && self.runs_anywhere(session.id))
        };
        Ok(sessions.iter().any(works)
            || self.publish_hooks.any_under_way()
            || self.any_setup_runs()?)
    }

    /// Whether this process shows the menu bar's icon: it keeps house ([`Core::house_here`])
    /// and the user turned the icon on (`Settings::menu_bar_icon`).
    ///
    /// A second Swarmed on the same data shows none, as it shows no notices of what others
    /// run, until it takes the house from one that went, which publishes
    /// [`AgentEvent::TreeChanged`]. Settings that cannot be read show none.
    #[must_use]
    pub fn menu_bar_icon_shown(&self) -> bool {
        self.house_here() && self.settings().is_ok_and(|settings| settings.menu_bar_icon)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::parents::tests::session;

    const NOW: i64 = 1_800_000_000;

    fn project(id: i64, name: &str, chats: bool) -> Project {
        Project {
            id,
            name: name.to_string(),
            repo_path: PathBuf::new(),
            chats,
            group: false,
            pinned: false,
            muted: false,
        }
    }

    fn task(id: i64, project_id: i64, name: &str) -> Task {
        Task {
            id,
            project_id,
            name: name.to_string(),
            branch: name.to_string(),
            base_ref: "main".to_string(),
            worktree_path: PathBuf::new(),
            slot: 1,
            setup: crate::store::SetupStatus::Ok,
            setup_reason: None,
            archived: false,
            environment: None,
            pinned: false,
            done_at: None,
            done_why: None,
            issue: None,
            tracker_issue: None,
            highlight: None,
            fetched_head: None,
            account: None,
            group_task: None,
        }
    }

    /// Session `id` of task `task_id`, standing as `status` since 20 minutes before [`NOW`].
    fn in_task(id: i64, task_id: i64, status: SessionStatus, unread: bool) -> Session {
        Session {
            task_id,
            status,
            unread,
            status_since: Some(NOW - 20 * 60),
            ..session(id, &format!("Session {id}"))
        }
    }

    fn ids(items: &[InboxItem]) -> Vec<(i64, InboxKind)> {
        items
            .iter()
            .map(|item| (item.session_id, item.kind))
            .collect()
    }

    /// The repository `demo` with tasks `one` and `two`, and the chats with one chat.
    fn places() -> (Vec<Project>, Vec<Task>) {
        // The store lists the chats among the repositories by name; the sidebar draws them
        // first.
        let projects = vec![project(1, "demo", false), project(2, ".chats", true)];
        let removed = Task {
            archived: true,
            ..task(4, 1, "gone")
        };
        let tasks = vec![
            task(1, 1, "one"),
            task(2, 1, "two"),
            task(3, 2, "hello"),
            removed,
        ];
        (projects, tasks)
    }

    #[test]
    fn what_waits_is_grouped_and_each_group_in_the_sidebars_order() {
        let (projects, tasks) = places();
        let worker = Session {
            parent: Some(5),
            ..in_task(4, 1, SessionStatus::Waiting, false)
        };
        let sessions = vec![
            in_task(1, 1, SessionStatus::Idle, true),
            worker,
            in_task(5, 1, SessionStatus::Errored, true),
            in_task(2, 2, SessionStatus::Waiting, false),
            in_task(6, 3, SessionStatus::Waiting, false),
            // A removed task's session is in no list and no count.
            in_task(7, 4, SessionStatus::Waiting, true),
        ];
        let inbox = Inbox::of(&projects, &tasks, &sessions, Style::Colony, NOW);
        assert_eq!(
            ids(&inbox.waits),
            [
                (6, InboxKind::NeedsYou),
                (4, InboxKind::NeedsYou),
                (2, InboxKind::NeedsYou),
                (5, InboxKind::Failed),
                (1, InboxKind::Unread),
            ],
            "the chats first, then each task's sessions under the ones they work for"
        );
        assert_eq!(inbox.runs, []);
        // Three wait for a decision; two are unread, one of them the failed one.
        assert_eq!(inbox.count, 5);
        assert_eq!(inbox.wakes_at, None);
        let chat = &inbox.waits[0];
        assert_eq!(
            (chat.project.as_str(), chat.task.as_str()),
            ("Commons", "hello")
        );
        assert_eq!(chat.since, NOW - 20 * 60);
        let plain = Inbox::of(&projects, &tasks, &sessions, Style::Plain, NOW);
        assert_eq!(plain.waits[0].project, "General");
        assert_eq!(plain.waits[1].project, "demo");
    }

    #[test]
    fn what_an_architect_was_asked_runs_until_it_comes_back_to_the_user() {
        let (projects, tasks) = places();
        let inbox = |waits_on: Option<i64>| {
            let asks = Session {
                waits_on,
                ..in_task(1, 1, SessionStatus::Waiting, false)
            };
            Inbox::of(&projects, &tasks, &[asks], Style::Plain, NOW)
        };
        let asked = inbox(Some(9));
        assert_eq!((ids(&asked.waits), asked.count), (vec![], 0));
        assert_eq!(ids(&asked.runs), [(1, InboxKind::Works)]);
        let back = inbox(None);
        assert_eq!(ids(&back.waits), [(1, InboxKind::NeedsYou)]);
        assert_eq!((back.runs, back.count), (vec![], 1));
    }

    #[test]
    fn since_is_when_it_was_last_active_where_it_is_not_known() {
        let (projects, tasks) = places();
        let older = Session {
            status_since: None,
            active_at: NOW - 7200,
            ..in_task(1, 1, SessionStatus::Waiting, false)
        };
        let inbox = Inbox::of(&projects, &tasks, &[older], Style::Plain, NOW);
        assert_eq!(inbox.waits[0].since, NOW - 7200);
    }

    #[test]
    fn a_snoozed_session_waits_again_once_it_wakes_and_one_that_works_runs_on() {
        let (projects, tasks) = places();
        let snoozed = |session: Session, until: i64| Session {
            snoozed_until: Some(until),
            ..session
        };
        let sessions = vec![
            snoozed(in_task(1, 1, SessionStatus::Waiting, false), NOW + 600),
            snoozed(in_task(2, 1, SessionStatus::Idle, true), NOW + 300),
            snoozed(in_task(3, 1, SessionStatus::Working, false), NOW + 100),
            // A snooze whose time has come is as good as none.
            snoozed(in_task(4, 1, SessionStatus::Idle, true), NOW - 10),
        ];
        let now = Inbox::of(&projects, &tasks, &sessions, Style::Plain, NOW);
        assert_eq!(ids(&now.waits), [(4, InboxKind::Unread)]);
        assert_eq!(
            ids(&now.runs),
            [(3, InboxKind::Works)],
            "running work is never hidden"
        );
        assert_eq!(now.count, 1);
        assert_eq!(
            now.wakes_at,
            Some(NOW + 300),
            "the first that would be listed"
        );

        let later = Inbox::of(&projects, &tasks, &sessions, Style::Plain, NOW + 600);
        assert_eq!(
            ids(&later.waits),
            [
                (1, InboxKind::NeedsYou),
                (2, InboxKind::Unread),
                (4, InboxKind::Unread)
            ]
        );
        assert_eq!(later.count, 3);
        assert_eq!(later.wakes_at, None);
    }

    #[test]
    fn what_works_runs_before_what_runs_in_the_background_and_says_how_much_runs() {
        let (projects, tasks) = places();
        let left = |id, agents, commands| Session {
            background: BackgroundCount { agents, commands },
            ..in_task(id, 1, SessionStatus::Idle, false)
        };
        let commands = left(2, 0, 1);
        let agents = left(3, 1, 0);
        // An earlier answer unread does not make one that works wait: it is not done.
        let working = in_task(1, 1, SessionStatus::Working, true);
        let all = [commands.clone(), working.clone(), agents.clone()];
        let inbox = Inbox::of(&projects, &tasks, &all, Style::Plain, NOW);
        assert_eq!(
            ids(&inbox.runs),
            [
                (1, InboxKind::Works),
                (2, InboxKind::InBackground),
                (3, InboxKind::InBackground)
            ]
        );
        assert_eq!(inbox.waits, []);
        assert_eq!(inbox.count, 1, "unread counts whatever the status");
        assert_eq!(inbox.motion(), Motion::Busy);

        let motion = |sessions: &[Session]| {
            Inbox::of(&projects, &tasks, sessions, Style::Plain, NOW).motion()
        };
        assert_eq!(motion(&[agents]), Motion::Busy, "a sub-agent at work");
        assert_eq!(
            motion(&[commands]),
            Motion::Quiet,
            "only a command left running"
        );
        assert_eq!(motion(&[]), Motion::Still);
        let idle = in_task(4, 1, SessionStatus::Idle, false);
        assert_eq!(motion(&[idle]), Motion::Still);
    }

    #[test]
    fn the_lines_say_each_section_under_its_heading_and_how_many_more_past_the_cap() {
        let (projects, tasks) = places();
        let titled = |session: Session, title: &str| Session {
            title: title.to_string(),
            ..session
        };
        let sessions = vec![
            titled(
                in_task(1, 1, SessionStatus::Waiting, false),
                "Fix the login",
            ),
            in_task(2, 1, SessionStatus::Waiting, false),
            in_task(3, 2, SessionStatus::Waiting, false),
            in_task(4, 3, SessionStatus::Idle, true),
            in_task(5, 1, SessionStatus::Working, false),
            Session {
                background: BackgroundCount {
                    agents: 0,
                    commands: 1,
                },
                ..in_task(6, 1, SessionStatus::Idle, false)
            },
        ];
        let inbox = Inbox::of(&projects, &tasks, &sessions, Style::Plain, NOW);
        let said = |id: i64, said: &str| InboxLine::Session {
            id,
            said: said.to_string(),
        };
        assert_eq!(
            inbox.lines(NOW, Some(2)),
            [
                InboxLine::Heading(InboxSection::NeedsYou),
                said(1, "Fix the login, demo / one · 20 min"),
                said(2, "Session 2, demo / one · 20 min"),
                InboxLine::More {
                    section: InboxSection::NeedsYou,
                    count: 1
                },
                InboxLine::Heading(InboxSection::Unread),
                said(4, "Session 4, General / hello · 20 min"),
                InboxLine::Heading(InboxSection::Runs),
                said(5, "Session 5, demo / one · runs"),
                said(6, "Session 6, demo / one · 1 command in the background"),
            ],
            "Failed has nothing, and is left out"
        );
        let every = inbox.lines(NOW, None);
        assert!(
            !every
                .iter()
                .any(|line| matches!(line, InboxLine::More { .. }))
        );
        assert_eq!(every.len(), 9, "three headings and six sessions");
        let words: Vec<String> = inbox
            .lines(NOW, Some(2))
            .iter()
            .map(InboxLine::said)
            .collect();
        assert_eq!(
            (words[0].as_str(), words[3].as_str()),
            ("Needs you", "1 more")
        );
        assert_eq!(Inbox::default().lines(NOW, Some(8)), []);
    }

    #[test]
    fn a_long_title_is_cut_and_put_on_one_line() {
        let long = "word ".repeat(20);
        let shown = title_shown(&long);
        assert_eq!(shown.chars().count(), TITLE_SHOWN);
        assert!(shown.ends_with("word…"), "{shown}");
        assert_eq!(title_shown("Two\nlines  here"), "Two lines here");
        assert_eq!(
            title_shown(&"x".repeat(TITLE_SHOWN)),
            "x".repeat(TITLE_SHOWN)
        );
    }

    #[test]
    fn ages_are_written_as_the_windows_rows_write_them() {
        let minute = 60;
        let day = 24 * 60 * minute;
        let age = |seconds: i64| short_age(NOW - seconds, NOW);
        assert_eq!(age(0), "now");
        assert_eq!(age(59), "now");
        assert_eq!(age(-600), "now", "a time to come is now");
        assert_eq!(age(20 * minute), "20 min");
        assert_eq!(age(150 * minute), "2h");
        assert_eq!(age(day), "1 day");
        assert_eq!(age(3 * day), "3 days");
        assert_eq!(age(15 * day), "2 weeks");
        assert_eq!(age(150 * day), "5 months");
        assert_eq!(age(800 * day), "2 years");
    }

    #[test]
    fn the_inbox_is_read_again_when_a_snooze_ends_or_a_minute_on_while_anything_is_listed() {
        assert_eq!(Inbox::default().look_again_at(NOW), None);
        let snoozed = Inbox {
            wakes_at: Some(NOW + 3600),
            ..Inbox::default()
        };
        assert_eq!(snoozed.look_again_at(NOW), Some(NOW + 3600));
        let (projects, tasks) = places();
        let waiting = [in_task(1, 1, SessionStatus::Waiting, false)];
        let listed = Inbox::of(&projects, &tasks, &waiting, Style::Plain, NOW);
        assert_eq!(listed.look_again_at(NOW), Some(NOW + 60));
        let soon = Inbox {
            wakes_at: Some(NOW + 10),
            ..listed
        };
        assert_eq!(soon.look_again_at(NOW), Some(NOW + 10));
    }

    #[test]
    fn what_could_change_the_inbox_is_told_from_what_could_not() {
        let event = |event: AgentEvent| SessionEvent {
            session_id: 1,
            event_id: None,
            status: None,
            unread: None,
            background: None,
            active_at: Some(NOW),
            status_since: None,
            event,
            elsewhere: false,
        };
        let text = || AgentEvent::Text {
            text: "hi".to_string(),
        };
        assert!(!changes_inbox(&event(text())));
        let delta = AgentEvent::TextDelta {
            text: "h".to_string(),
        };
        assert!(!changes_inbox(&event(delta)));
        let carried = [
            SessionEvent {
                status: Some(SessionStatus::Working),
                ..event(text())
            },
            SessionEvent {
                unread: Some(false),
                ..event(text())
            },
            SessionEvent {
                background: Some(BackgroundCount::default()),
                ..event(text())
            },
            SessionEvent {
                status_since: Some(NOW),
                ..event(text())
            },
        ];
        assert!(carried.iter().all(changes_inbox));
        let shaped = [
            AgentEvent::TreeChanged,
            AgentEvent::Closed,
            AgentEvent::Deleted,
            AgentEvent::Renamed {
                title: "New".to_string(),
            },
            AgentEvent::ConfigChanged {
                kind: "appearance".to_string(),
            },
            AgentEvent::Reordered {
                kind: "session".to_string(),
            },
            AgentEvent::TaskRemoved {
                project: "demo".to_string(),
                task: "one".to_string(),
                days: 7,
                notes: Vec::new(),
            },
            AgentEvent::ParentChanged {
                child: 2,
                parent: Some(1),
                previous: None,
            },
        ];
        assert!(shaped.into_iter().all(|shape| changes_inbox(&event(shape))));
        let elsewhere = SessionEvent {
            elsewhere: true,
            ..event(AgentEvent::TreeChanged)
        };
        assert!(changes_inbox(&elsewhere), "elsewhere counts the same");
    }

    #[test]
    fn the_chats_are_named_as_each_style_names_them() {
        assert_eq!(chats_named(Style::Plain), "General");
        assert_eq!(chats_named(Style::Swarm), "General");
        assert_eq!(chats_named(Style::Colony), "Commons");
    }
}
