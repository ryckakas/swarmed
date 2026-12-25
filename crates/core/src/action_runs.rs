//! Actions run in the background: an action's command started out of sight, instead of typed
//! into the session's terminal (`actions.rs`).
//!
//! Some commands need no terminal: one that opens a dashboard in the browser takes the message
//! box away for nothing when it is typed there. An action the user set to run in the background
//! is started here, and the message box stays as it is.
//!
//! - **How it runs.** In the user's login shell, interactive, as `$SHELL -l -i -c <command>`,
//!   so that what the user's terminal reads (`.zshrc` and the like) is read here too, in the
//!   task's worktree, with the variables the terminal's shell gets (`terminal.rs`). Its input is
//!   nothing, and it leads a terminal of its own that nobody types into: a command that asks
//!   for a password waits until it is stopped. Its shell waits for what the command left
//!   running in the background, so that nothing it started outlives it unseen. How it is
//!   started, read and ended is in `action_runs/process.rs`.
//! - **What it prints is the user's alone**, as what a command an agent left running prints
//!   (`background.rs`): held in memory, its latest part only, and never logged, stored, or
//!   handed to an agent, another session or search. Unlike the terminal's, it does not go with
//!   the next message. It is held by the process that started the run, until the run is started
//!   again or its session goes; another Swarmed lists the run without it.
//! - **Tracked like other background work.** The latest run of each action in each session has
//!   a row (`action_runs/rows.rs`), which holds its name and sign, never the command. While it
//!   runs it counts among the session's commands in the background, so the session is marked as
//!   having work there, and it is listed with the task's background work, with its output and a
//!   way to stop it. Starting it and its end are published as [`AgentEvent::ActionRun`], never
//!   stored, with the session's count; another window learns of it from the row.
//! - **Held by the process that started it**, which locks `run/action_runs/<id>.lock` from
//!   before the row can be seen until the run's end is recorded, when the file goes. The system
//!   lets go of the lock when that process ends, however it ends.
//! - **Nothing outlives what started it.** A run ends when its session is closed or deleted, or
//!   its task removed, by whichever Swarmed: here at once, and in the process that holds it at
//!   its next look, as the app looks every second and `swarmed action run` as it waits. It ends
//!   when the Swarmed that started it quits, too. The Swarmed that keeps house settles a run
//!   whose lock nobody holds, as it arrives and at each of its looks: its process, if it is
//!   still the one recorded, is ended, and the row with it.
//!
//! The runs this process holds (`Live::action_runs`) are never locked while the store is.

mod process;
mod rows;

use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::PipeReader;
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use serde::Serialize;

use crate::actions::Action;
use crate::agent::{AgentEvent, BackgroundState};
use crate::background::{self, BackgroundCount, BackgroundOutput, BackgroundTask};
use crate::error::{Error, Result};
use crate::paths::Paths;
use crate::sessions::{Live, SessionEvent};
use crate::store::Store;
use crate::{Core, elsewhere, lock, stacks};
use rows::Kept;

/// How long starting a run waits for it to end by itself, so that one that fails at once is
/// said at once.
const ACTION_RUN_WAIT: Duration = Duration::from_secs(3);

/// The kind a run is listed as among the task's background work.
const KIND: &str = "action";

/// Where, in the data directory, the lock that says which process holds each run is.
const OWNER_LOCKS: &str = "run/action_runs";

/// An action run in the background, as it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ActionRun {
    /// Its number, which stops it and reads what it printed.
    pub id: i64,
    /// Whether it runs, and how it ended if it did.
    pub state: BackgroundState,
    /// Its exit code, once it has ended; `None` while it runs, and when a signal ended it.
    pub code: Option<i32>,
}

/// What a run printed, its latest part. A `commit` or `push` hook's is held so too
/// (`publish_hooks.rs`).
#[derive(Default)]
pub(crate) struct Printed {
    /// The end of it: never less than [`background::OUTPUT_LIMIT`] when there was that much,
    /// and never more than twice that.
    bytes: Vec<u8>,
    /// How much it printed in all, in bytes.
    length: u64,
}

/// Only how much: what it printed is the user's alone, and never in a log.
impl fmt::Debug for Printed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Printed")
            .field("length", &self.length)
            .finish_non_exhaustive()
    }
}

impl Printed {
    pub(crate) fn take_in(&mut self, chunk: &[u8]) {
        self.bytes.extend_from_slice(chunk);
        self.length += chunk.len() as u64;
        let limit = usize::try_from(background::OUTPUT_LIMIT).unwrap_or(usize::MAX);
        if self.bytes.len() > limit.saturating_mul(2) {
            let over = self.bytes.len() - limit;
            self.bytes.drain(..over);
        }
    }

    /// How much it printed in all, in bytes.
    pub(crate) const fn length(&self) -> u64 {
        self.length
    }

    /// What it printed from `from` on, read as a file of what an agent left running is.
    pub(crate) fn read(&self, from: Option<u64>) -> BackgroundOutput {
        let start = background::output_start(self.length, from);
        let held_from = self.length - self.bytes.len() as u64;
        let at = usize::try_from(start.saturating_sub(held_from)).unwrap_or(usize::MAX);
        background::cut(&self.bytes[at.min(self.bytes.len())..], start, from)
    }
}

/// Where the lock that says which process holds run `id` is.
fn owner_lock(paths: &Paths, id: i64) -> PathBuf {
    paths.data_dir.join(OWNER_LOCKS).join(format!("{id}.lock"))
}

/// The lock that says this process holds a run: as long as it is held, no other Swarmed takes
/// the run for left behind.
#[derive(Debug)]
struct Owner {
    path: PathBuf,
    file: Mutex<Option<File>>,
}

impl Owner {
    /// Takes the lock on run `id`, new and seen by nobody yet.
    fn claim(paths: &Paths, id: i64) -> Result<Self> {
        let path = owner_lock(paths, id);
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)?;
        if !elsewhere::taken(&file)? {
            return Err(Error::Action(format!(
                "action run {id} is held by another Swarmed"
            )));
        }
        let file = Mutex::new(Some(file));
        Ok(Self { path, file })
    }

    /// Lets go of the lock, and with `forget` of its file too, once the run's end is recorded.
    /// It is unlocked before it is closed, as in `elsewhere::let_go_run`.
    fn let_go(&self, forget: bool) {
        if let Some(file) = lock(&self.file).take() {
            file.unlock().ok();
        }
        if forget {
            std::fs::remove_file(&self.path).ok();
        }
    }
}

/// A run this process started: what it printed, what leads it, and how it ended.
#[derive(Debug)]
pub(crate) struct Held {
    /// The session it runs in.
    session_id: i64,
    /// The process that leads its group and session: the user's shell, or what it became.
    pid: u32,
    /// Its terminal, as `ps` names it.
    terminal: Option<String>,
    printed: Mutex<Printed>,
    /// Its leading process, until whoever sees it end first waits for it.
    child: Mutex<Option<Child>>,
    /// Whether it was asked to stop, by the user or because its session or task went.
    stopped: AtomicBool,
    /// How it ended, once that is recorded.
    end: Mutex<Option<ActionRun>>,
    /// Told when it has ended.
    ended: Condvar,
    owner: Owner,
}

impl Held {
    /// Its end, waiting up to `limit` for it; `None` if it still runs then.
    fn end_within(&self, limit: Duration) -> Option<ActionRun> {
        let end = lock(&self.end);
        let waited = self
            .ended
            .wait_timeout_while(end, limit, |end| end.is_none());
        let (end, _) = waited.unwrap_or_else(PoisonError::into_inner);
        *end
    }

    fn has_ended(&self) -> bool {
        lock(&self.end).is_some()
    }

    /// Waits for its leading process, unless someone has already, and says its exit code.
    fn reap(&self) -> Option<i32> {
        let child = lock(&self.child).take();
        let status = child.and_then(|mut child| child.wait().ok());
        status.and_then(|status| status.code())
    }

    /// The same, without waiting: for a leading process that has ended, if it has.
    fn reap_if_gone(&self) -> Option<i32> {
        let mut child = lock(&self.child);
        let status = child
            .as_mut()
            .and_then(|child| child.try_wait().ok().flatten());
        if status.is_some() {
            child.take();
        }
        status.and_then(|status| status.code())
    }
}

/// What recording a run's end takes, on whichever thread sees it.
#[derive(Debug, Clone)]
struct Ends {
    store: Arc<Mutex<Store>>,
    live: Arc<Live>,
}

impl Ends {
    /// Records that run `id` ended with `code`, unless its end is recorded already, and tells
    /// front ends, with what its session then has in the background.
    fn record(&self, held: &Held, id: i64, code: Option<i32>) {
        let mut end = lock(&held.end);
        if end.is_some() {
            return;
        }
        let stopped = held.stopped.load(Ordering::SeqCst);
        let state = ended_state(stopped, code);
        // The row first: whoever is told it ended reads the row.
        let count = self.row_ended(held.session_id, (id, code), stopped);
        held.owner.let_go(true);
        *end = Some(ActionRun { id, state, code });
        drop(end);
        held.ended.notify_all();
        if let Ok(Some(count)) = count {
            publish(&self.live, held.session_id, id, state, count);
        }
    }

    /// Records in its row that run `id` of session `session` ended with `code`, and says what
    /// the session then has in the background; `None` if the row is gone, or ended already.
    fn row_ended(
        &self,
        session: i64,
        (id, code): (i64, Option<i32>),
        stopped: bool,
    ) -> Result<Option<BackgroundCount>> {
        let store = lock(&self.store);
        if !store.action_run_ended(id, code, stopped)? {
            return Ok(None);
        }
        store.background_refresh(session).map(Some)
    }
}

/// How a run ended: stopped if it was asked to, else well or badly by its code.
fn ended_state(stopped: bool, code: Option<i32>) -> BackgroundState {
    if stopped {
        BackgroundState::Stopped
    } else if code == Some(0) {
        BackgroundState::Completed
    } else {
        BackgroundState::Failed
    }
}

/// Tells front ends that run `run` of session `session_id` started or ended.
fn publish(
    live: &Live,
    session_id: i64,
    run: i64,
    state: BackgroundState,
    background: BackgroundCount,
) {
    let published = SessionEvent {
        session_id,
        // Never stored: a run is not something said in the conversation.
        event_id: None,
        status: None,
        unread: None,
        background: Some(background),
        active_at: None,
        status_since: None,
        event: AgentEvent::ActionRun { run, state },
        elsewhere: false,
    };
    // An error only means nobody is subscribed right now.
    live.bus.send(published).ok();
}

/// Takes in what run `id` prints, out of its pipe and off its terminal, until nothing can
/// print any more, then waits for its leading process and records how it ended.
fn watch(
    ends: &Ends,
    (id, held): (i64, &Arc<Held>),
    output: PipeReader,
    terminal: process::Terminal,
) {
    let process::Terminal { master, slave } = terminal;
    let master = Arc::new(master);
    let (from_terminal, into) = (Arc::clone(&master), Arc::clone(held));
    let reading =
        move || process::pump(&*from_terminal, |piece| lock(&into.printed).take_in(piece));
    let reading = std::thread::Builder::new()
        .name(format!("action run {id} terminal"))
        .spawn(reading);
    process::pump(output, |piece| lock(&held.printed).take_in(piece));
    let code = held.reap();
    // Nothing of this process holds the run's side of its terminal any more: once nothing of
    // the run does either, all that was written to it has been read.
    drop(slave);
    if let Ok(reading) = reading {
        reading.join().ok();
    }
    ends.record(held, id, code);
    // Held until the end is recorded, so that no other terminal takes its name meanwhile.
    drop(master);
}

/// Ends run `id`, and waits for that. One whose leader would not go, or whose output something
/// it started holds open still, counts as ended all the same once what is left was killed.
fn end_run(ends: &Ends, id: i64, held: &Held) {
    if held.has_ended() {
        return;
    }
    held.stopped.store(true, Ordering::SeqCst);
    let gone = |limit| held.end_within(limit).is_some();
    if process::end_run(held.pid, held.terminal.as_deref(), gone) {
        return;
    }
    let code = held.reap_if_gone();
    ends.record(held, id, code);
}

/// Ends run `id` on a thread of its own, so that whoever asks never waits.
fn stop_soon(ends: Ends, id: i64, held: Arc<Held>) {
    if held.has_ended() {
        return;
    }
    // Said at once: an end that comes meanwhile is a stop.
    held.stopped.store(true, Ordering::SeqCst);
    let stopping = move || end_run(&ends, id, &held);
    let name = format!("stop action run {id}");
    std::thread::Builder::new().name(name).spawn(stopping).ok();
}

/// Ends the process that leads run `kept`, which a Swarmed that went left, if it is still the
/// one recorded: on a thread of its own, so that nobody waits.
fn end_if_still_there(kept: &Kept) {
    let (Some(pid), Some(recorded)) = (kept.pid, kept.pid_started.as_deref()) else {
        return;
    };
    if stacks::started_at(pid).as_deref() != Some(recorded) {
        return;
    }
    let ending = move || {
        process::end_run(pid, None, |limit| process::gone_within(pid, limit));
    };
    let name = format!("settle action run {}", kept.id);
    std::thread::Builder::new().name(name).spawn(ending).ok();
}

impl Core {
    fn ends(&self) -> Ends {
        Ends {
            store: Arc::clone(&self.store),
            live: Arc::clone(&self.live),
        }
    }

    /// The action called `name` that session `session_id` offers, if it runs in the background.
    fn background_action(&self, session_id: i64, name: &str) -> Result<Action> {
        let project = self.project_of_session(session_id)?;
        let offered = self.actions(Some(&project.name))?;
        let name = name.trim();
        let action = offered.into_iter().find(|action| action.name == name);
        let action =
            action.ok_or_else(|| Error::Action(format!("there is no action `{name}` here")))?;
        if action.background && !action.command.is_empty() {
            return Ok(action);
        }
        Err(Error::Action(format!(
            "`{name}` does not run in the background: its button sends a prompt or types into \
             the session's terminal"
        )))
    }

    /// Runs the action called `name` of session `session_id`'s repository in the background,
    /// and says how it stands after waiting up to three seconds for it to end by itself: one
    /// that fails at once is said at once. Only an action set to run in the background is run
    /// so, and only one run of each in a session at a time: another while it runs is refused
    /// ([`Error::ActionRunning`]). The run before it, ended, goes with what it printed.
    pub fn action_run(&self, session_id: i64, name: &str) -> Result<ActionRun> {
        if self.store().session_is_closed(session_id)? {
            return Err(Error::Action(format!(
                "session {session_id} is closed: an action runs in an open session"
            )));
        }
        let action = self.background_action(session_id, name)?;
        let worktree = self.worktree_of(session_id)?;
        let claim = |id| Owner::claim(&self.paths, id);
        let (id, before, owner) = self.store().action_run_begin(session_id, &action, claim)?;
        if let Some(before) = before {
            lock(&self.live.action_runs).remove(&before);
        }
        let started = match process::spawn(&action.command, &worktree) {
            Ok(started) => started,
            Err(error) => {
                owner.let_go(true);
                self.store().action_run_forget(id)?;
                return Err(error);
            }
        };
        // Held before anything else can fail, so that nothing runs that nothing holds.
        let pid = started.child.id();
        let held = Arc::new(Held {
            session_id,
            pid,
            terminal: process::terminal_of(pid),
            printed: Mutex::default(),
            child: Mutex::new(Some(started.child)),
            stopped: AtomicBool::new(false),
            end: Mutex::new(None),
            ended: Condvar::new(),
            owner,
        });
        lock(&self.live.action_runs).insert(id, Arc::clone(&held));
        let following = (started.output, started.terminal, stacks::started_at(pid));
        if let Err(error) = self.action_run_follow(id, &held, following) {
            stop_soon(self.ends(), id, held);
            return Err(error);
        }
        Ok(held.end_within(ACTION_RUN_WAIT).unwrap_or(ActionRun {
            id,
            state: BackgroundState::Running,
            code: None,
        }))
    }

    /// Follows run `id`, just started: what it prints is taken in, its leading process is
    /// recorded with when it started, and its start is published. Its end, which can come at
    /// any moment, is recorded only after all that.
    fn action_run_follow(
        &self,
        id: i64,
        held: &Arc<Held>,
        (output, terminal, pid_started): (PipeReader, process::Terminal, Option<String>),
    ) -> Result<()> {
        let end = lock(&held.end);
        let (ends, watched) = (self.ends(), Arc::clone(held));
        let watching = move || watch(&ends, (id, &watched), output, terminal);
        let thread = std::thread::Builder::new().name(format!("action run {id}"));
        thread.spawn(watching)?;
        let count = {
            let store = self.store();
            store.action_run_started(id, held.pid, pid_started.as_deref())?;
            store.background_refresh(held.session_id)?
        };
        publish(
            &self.live,
            held.session_id,
            id,
            BackgroundState::Running,
            count,
        );
        drop(end);
        Ok(())
    }

    /// How run `run` stands: as this process knows it if it holds the run, which it does
    /// after its session went too, else as its row says.
    pub fn action_run_state(&self, run: i64) -> Result<ActionRun> {
        let held = lock(&self.live.action_runs).get(&run).cloned();
        if let Some(held) = held {
            let running = ActionRun {
                id: run,
                state: BackgroundState::Running,
                code: None,
            };
            return Ok(lock(&held.end).unwrap_or(running));
        }
        let kept = self.store().action_run(run)?;
        Ok(kept.ok_or_else(|| no_run(run))?.run())
    }

    /// Stops run `run`: its shell is hung up on, and its process group, whatever it started and
    /// whatever has its terminal are asked to stop, and killed if they have not a few seconds
    /// later. Nobody waits for that: its end is published. Stopping one that has ended does
    /// nothing. Refused for one another Swarmed started ([`Error::RunsElsewhere`]), which only
    /// that one can stop.
    pub fn action_run_stop(&self, run: i64) -> Result<()> {
        let held = lock(&self.live.action_runs).get(&run).cloned();
        if let Some(held) = held {
            stop_soon(self.ends(), run, held);
            return Ok(());
        }
        let kept = self.store().action_run(run)?.ok_or_else(|| no_run(run))?;
        if kept.ended {
            return Ok(());
        }
        Err(Error::RunsElsewhere(kept.session_id))
    }

    /// What run `run` printed: from `from` on if that is no more than is read at once, else
    /// its latest part, as [`Core::session_background_output`] reads. `None` where this process
    /// does not hold it: a run another Swarmed started, or one from before it started.
    pub fn action_run_output(
        &self,
        run: i64,
        from: Option<u64>,
    ) -> Result<Option<BackgroundOutput>> {
        let held = lock(&self.live.action_runs).get(&run).cloned();
        Ok(held.map(|held| lock(&held.printed).read(from)))
    }

    /// The runs of task `task`'s open sessions as its background work lists them, the newest
    /// first.
    pub(crate) fn action_runs_listed(&self, task: i64) -> Result<Vec<BackgroundTask>> {
        let kept = self.store().action_runs_of_task(task)?;
        let held = lock(&self.live.action_runs);
        let listed = kept.into_iter().rev().map(|run| {
            let here = held.contains_key(&run.id);
            run.listed(here)
        });
        Ok(listed.collect())
    }

    /// The runs this process holds that `of` says of their session, taken out: they and what
    /// they printed are forgotten here.
    fn action_runs_taken(&self, of: impl Fn(i64) -> bool) -> Vec<(i64, Arc<Held>)> {
        let mut held = lock(&self.live.action_runs);
        let taken: Vec<i64> = held
            .iter()
            .filter(|(_, run)| of(run.session_id))
            .map(|(id, _)| *id)
            .collect();
        let taken = taken
            .into_iter()
            .map(|id| held.remove(&id).map(|run| (id, run)));
        taken.flatten().collect()
    }

    /// Ends the runs this process holds in session `session`, and forgets what they printed:
    /// for a session that is closed or deleted here. Nobody waits for them to go.
    pub(crate) fn action_runs_end(&self, session: i64) {
        for (id, held) in self.action_runs_taken(|of| of == session) {
            stop_soon(self.ends(), id, held);
        }
    }

    /// Ends the runs this process holds whose session was closed or deleted, or whose task was
    /// removed, by another Swarmed, and forgets what they printed once they have ended. The app
    /// looks whenever another Swarmed changed the tree ([`Core::notice_others`]), and
    /// `swarmed action run` as it waits for its run.
    pub fn action_runs_end_where_gone(&self) {
        #[allow(
            clippy::needless_collect,
            reason = "the runs are not locked while the store is, nor while one is ended"
        )]
        let held: Vec<(i64, Arc<Held>)> = lock(&self.live.action_runs)
            .iter()
            .map(|(id, run)| (*id, Arc::clone(run)))
            .collect();
        // A store that cannot be read now is read again at the next look.
        let lives = |run: &Held| self.store().session_lives(run.session_id).unwrap_or(true);
        let gone = held.into_iter().filter(|(_, run)| !lives(run));
        for (id, run) in gone {
            self.end_where_gone(id, run);
        }
    }

    /// Ends run `id`, whose session or task is gone, or forgets it if it has ended.
    fn end_where_gone(&self, id: i64, run: Arc<Held>) {
        if run.has_ended() {
            lock(&self.live.action_runs).remove(&id);
        } else {
            stop_soon(self.ends(), id, run);
        }
    }

    /// Ends the runs this process holds in `sessions`, and waits until they have gone: for when
    /// their task's worktree is about to go.
    pub(crate) async fn action_runs_ended(&self, sessions: &[i64]) {
        let taken = self.action_runs_taken(|session| sessions.contains(&session));
        self.end_and_wait(taken).await;
    }

    /// Ends every run this process started, and waits until they have gone, for when it quits:
    /// nothing it started is left running unseen. The command line calls it as it ends, the
    /// app as it quits ([`Core::leave`]).
    pub async fn action_runs_stop_started(&self) {
        let taken = self.action_runs_taken(|_| true);
        self.end_and_wait(taken).await;
    }

    /// Ends each of `runs` at once, and waits until they all have, so that stubborn ones do
    /// not add up.
    async fn end_and_wait(&self, runs: Vec<(i64, Arc<Held>)>) {
        let mut ending = tokio::task::JoinSet::new();
        for (id, held) in runs {
            let ends = self.ends();
            ending.spawn_blocking(move || end_run(&ends, id, &held));
        }
        while ending.join_next().await.is_some() {}
    }

    /// Settles the runs nobody holds that have not ended: those a Swarmed that went without
    /// ending them left. Each is ended if its leading process is still the one recorded, and
    /// counts as stopped. The Swarmed that keeps house does this as it arrives
    /// ([`Core::sessions_settle`]) and at each of its looks ([`Core::notice_others`]).
    pub(crate) fn action_runs_settle(&self) -> Result<()> {
        let held: Vec<i64> = lock(&self.live.action_runs).keys().copied().collect();
        let left = self.store().action_runs_unended()?;
        let owned =
            |id: i64| held.contains(&id) || elsewhere::held_elsewhere(&owner_lock(&self.paths, id));
        for kept in left.into_iter().filter(|kept| !owned(kept.id)) {
            self.settle(&kept)?;
        }
        Ok(())
    }

    /// Settles run `kept`, which nobody holds.
    fn settle(&self, kept: &Kept) -> Result<()> {
        end_if_still_there(kept);
        let count = self
            .ends()
            .row_ended(kept.session_id, (kept.id, None), true)?;
        std::fs::remove_file(owner_lock(&self.paths, kept.id)).ok();
        if let Some(count) = count {
            let stopped = BackgroundState::Stopped;
            publish(&self.live, kept.session_id, kept.id, stopped, count);
        }
        Ok(())
    }

    /// Lets go of the locks on the runs this process holds, as its end would: for a core that
    /// goes (`elsewhere.rs`).
    pub(crate) fn action_runs_let_go(&self) {
        for run in lock(&self.live.action_runs).values() {
            run.owner.let_go(false);
        }
    }
}

fn no_run(run: i64) -> Error {
    Error::Action(format!("there is no action run {run}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_run_printed_is_read_on_from_where_it_ended_and_its_latest_part_is_kept() {
        let mut printed = Printed::default();
        printed.take_in(b"first line\nsecond");
        let all = printed.read(None);
        assert_eq!((all.text.as_str(), all.start), ("first line\nsecond", 0));
        printed.take_in(" half\n".as_bytes());
        let next = printed.read(Some(all.end));
        assert_eq!(next.text, " half\n");
        // Never in a log: only how much.
        assert!(!format!("{printed:?}").contains("half"));

        let line = "a line of output that goes on for a while\n";
        let limit = usize::try_from(background::OUTPUT_LIMIT).expect("small");
        for _ in 0..(3 * limit / line.len()) {
            printed.take_in(line.as_bytes());
        }
        assert!(printed.bytes.len() <= 2 * limit);
        let latest = printed.read(None);
        assert_eq!(latest.end, printed.length);
        assert!(latest.text.starts_with("a line"), "no line is shown cut");
        assert!(latest.end - latest.start <= background::OUTPUT_LIMIT);
        // From where nothing is held any more: its latest part instead.
        assert_eq!(printed.read(Some(5)).start, latest.start);
    }

    #[test]
    fn a_run_ends_well_badly_or_stopped() {
        assert_eq!(ended_state(false, Some(0)), BackgroundState::Completed);
        assert_eq!(ended_state(false, Some(3)), BackgroundState::Failed);
        assert_eq!(ended_state(false, None), BackgroundState::Failed);
        assert_eq!(ended_state(true, Some(0)), BackgroundState::Stopped);
    }
}
