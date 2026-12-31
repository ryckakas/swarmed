//! The `commit` and `push` hooks: a repository's own commands, run before work is committed in a
//! task's worktree or pushed from it, and able to stop it.
//!
//! Most repositories have checks work has to pass before it leaves the worktree. Named in a
//! prompt, they are forgotten, or run after the push. So Swarmed runs them itself, from
//! `[hooks]` in the repository's configuration or from the task's environment, which can have
//! its own in their place: any command, over several lines if need be, judged by its exit
//! status alone. It ends forgetting and is no lock: the user goes past one with the window's
//! "Commit anyway", or with their own git in the task's terminal.
//!
//! - **How one runs.** As the other hooks do (`Core::hook_command`): `sh -c` in the task's
//!   worktree with the task's variables, but with none of git's own except, for some commits,
//!   the index they are made from (`environment.rs`). The configuration is read again each
//!   time, so a changed hook holds at once. One that cannot be run, because its command names
//!   a variable there is not or the configuration cannot be read, holds what it stands before
//!   like one that failed: nobody can tell whether it would have passed.
//! - **It has no time limit**, since a test suite may take as long as it takes. It is stopped
//!   instead: by the user, by its task's removal, by Swarmed quitting, and when whatever waited
//!   for it goes, as when an agent's command is killed ([`HookStop`]). It runs on a task of its
//!   own and in a process group of its own, so that however it is stopped, everything it started
//!   is ended with it. A stop that comes before the hook ended is what it ended with, whatever
//!   its exit status then says: nothing is committed or pushed after it.
//! - **It is over once its shell has exited**, as for git, also when it leaves something running
//!   that holds its output open, such as a daemon it started. That stays, as git leaves it.
//! - **A limit on how many run at once** (`max_hooks`) counts the project's hooks in this
//!   process, as `max_setups` does its setups. One over it waits for a place, and says so.
//! - **What it prints is held in memory only**, its latest part, and never logged, stored or
//!   written to a file: a hook may print secrets. Each task's last run is kept until the next
//!   one or the task's removal, or until the user goes past it, so that a window opened later
//!   can still show why a commit was held. It goes to whoever committed or
//!   pushed as it is printed, and to front ends as plain text, in [`AgentEvent::PublishHook`] a
//!   few times a second. Where a report starts and ends in all that was printed is said with
//!   it, so that a front end can add it to what it has.
//! - **Only this process knows of it.** Another Swarmed neither shows its hooks nor stops them.

pub(crate) mod environment;

use std::fmt;
use std::path::{Path, PathBuf};
use std::pin::{Pin, pin};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::sync::{Notify, watch};

use crate::action_runs::Printed;
use crate::agent::AgentEvent;
use crate::config::{Hooks, ProjectConfig};
use crate::error::{Error, Result};
use crate::hooks::{self, Inherited, OutputSink};
use crate::plain_text::plain;
use crate::sessions::Live;
use crate::setups::now_millis;
use crate::store::{Project, Task};
use crate::{Core, lock, stacks};

/// How often what a hook printed is published. Line by line, one that prints thousands at once
/// would fill the event stream.
const REPORT_EVERY: Duration = Duration::from_millis(250);

/// How much printed and not yet published is published at once, whatever the time.
const REPORT_AT: usize = 32 * 1024;

/// How long something a hook left running may hold the hook's output open once the hook itself
/// has exited. Git waits for the hook alone, so one that starts a daemon has to end here too.
const LEFT_OPEN_FOR: Duration = Duration::from_secs(1);

/// How long a hook whose processes were ended is waited for. Something that got away from it
/// can hold its output open for ever.
const OVER_WITHIN: Duration = Duration::from_secs(15);

/// What a hook stands before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishHook {
    /// A commit in the task's worktree.
    Commit,
    /// A push from it.
    Push,
}

impl PublishHook {
    /// Its name, as the configuration has it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Commit => "commit",
            Self::Push => "push",
        }
    }

    /// Whether `config` has one set.
    pub(crate) fn set_in(self, config: &ProjectConfig) -> bool {
        !self.of(&config.hooks).trim().is_empty()
    }

    /// Its command among `hooks`; blank when there is none.
    fn of(self, hooks: &Hooks) -> &str {
        match self {
            Self::Commit => &hooks.commit,
            Self::Push => &hooks.push,
        }
    }
}

/// Why a hook was stopped before it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookStop {
    /// The user stopped it.
    User,
    /// Whatever waited for it went, such as an agent's command that was killed.
    Gone,
    /// Its task is being removed.
    Removed,
    /// Swarmed quit, or the command line that ran it was interrupted.
    Asked,
}

impl HookStop {
    /// Why it was stopped, in a sentence of its own.
    fn reason(self) -> &'static str {
        match self {
            Self::User => "Stopped by you.",
            Self::Gone => "Stopped because the command that waited for it ended.",
            Self::Removed => "Stopped because the task was removed.",
            Self::Asked => {
                "Stopped because Swarmed quit, or the command line that ran it was interrupted."
            }
        }
    }
}

/// How a hook stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum HookState {
    /// It waits for a place: as many of the project's hooks run as `max_hooks` allows.
    Waiting,
    /// Its command runs.
    Running,
    /// It ended well, and what it stood before goes on.
    Passed,
    /// It failed, or could not be run.
    Failed {
        /// Why, in words.
        reason: String,
    },
    /// It was stopped before it ended.
    Stopped {
        /// What stopped it.
        why: HookStop,
        /// The same, in words.
        reason: String,
    },
}

impl HookState {
    fn stopped(why: HookStop) -> Self {
        Self::Stopped {
            why,
            reason: why.reason().to_string(),
        }
    }

    /// What `hook` comes to, from what running it returned.
    fn ended(hook: PublishHook, ran: &Result<()>) -> Self {
        let hook = hook.as_str();
        match ran {
            Ok(()) => Self::Passed,
            Err(Error::HookFailed { status, .. }) => Self::Failed {
                reason: hooks::failed_said(hook, status),
            },
            Err(error) => Self::Failed {
                reason: format!("`{hook}` could not run: {error}."),
            },
        }
    }

    /// Whether it is over, well or not.
    #[must_use]
    pub const fn over(&self) -> bool {
        !matches!(self, Self::Waiting | Self::Running)
    }
}

/// One run of a hook, as it stands.
///
/// In [`AgentEvent::PublishHook`] its `output` is only what was printed since the report before;
/// anywhere else it is the latest part of all it printed that was reported, so that the next
/// report goes on where it ends.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookRun {
    /// Its number, in the process that runs it, which stops it ([`Core::task_hook_stop`]). A
    /// later run has a higher one.
    pub id: u64,
    /// The task it runs for.
    pub task_id: i64,
    /// What it stands before.
    pub hook: PublishHook,
    /// The session whose agent commits or pushes; `None` when the user does.
    pub session: Option<i64>,
    /// How it stands.
    #[serde(flatten)]
    pub state: HookState,
    /// When it began to wait or, once its command was started, when that was, in milliseconds
    /// since 1970.
    pub began: u64,
    /// How long it took from then on, in milliseconds, once it is over.
    pub took: Option<u64>,
    /// What it printed, as plain text, each line ending in a newline.
    pub output: String,
    /// Where in all it printed `output` starts, in bytes.
    pub from: u64,
    /// Where in all it printed `output` ends, in bytes.
    pub to: u64,
}

/// Without what it printed, which may hold secrets and is never in a log.
impl fmt::Debug for HookRun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HookRun")
            .field("id", &self.id)
            .field("task_id", &self.task_id)
            .field("hook", &self.hook)
            .field("session", &self.session)
            .field("state", &self.state)
            .field("began", &self.began)
            .field("took", &self.took)
            .field("from", &self.from)
            .field("to", &self.to)
            .finish_non_exhaustive()
    }
}

/// A hook under way, as the sidebar marks its task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HookMark {
    /// What it stands before.
    pub hook: PublishHook,
    /// Whether it waits for a place, instead of running.
    pub waiting: bool,
    /// When it began to, in milliseconds since 1970.
    pub began: u64,
}

/// Which hook is asked for, and for whom.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HookAsked<'a> {
    pub(crate) hook: PublishHook,
    /// The session whose agent commits or pushes; `None` for the user.
    pub(crate) session: Option<i64>,
    /// The index the commit is made from, where git uses another than the worktree's own.
    pub(crate) index: Option<&'a Path>,
}

/// The hooks this process runs, and the last one of each task that ended.
#[derive(Debug, Default)]
pub(crate) struct PublishHooks {
    runs: Mutex<Vec<Arc<Run>>>,
    /// How many there have been.
    numbered: AtomicU64,
    /// Set once every hook is to stop, as when Swarmed quits: one begun after that is stopped
    /// from its start.
    closed: AtomicBool,
    /// Told whenever a hook is over, which may free a place.
    places: Notify,
}

/// One run of a hook, under way or over.
#[derive(Debug)]
struct Run {
    id: u64,
    task: i64,
    project: i64,
    hook: PublishHook,
    session: Option<i64>,
    now: Mutex<Now>,
    /// Why it is to stop, once it is.
    stopped: watch::Sender<Option<HookStop>>,
    /// Becomes `true` once it is over.
    over: watch::Sender<bool>,
    /// Where front ends hear how it goes.
    live: Arc<Live>,
}

/// How a run stands.
struct Now {
    state: HookState,
    /// When it began to be in that state, or in the last one it was not over in.
    began: u64,
    since: Instant,
    took: Option<Duration>,
    /// What it printed and was not yet published.
    unsaid: String,
    /// What it printed and was published.
    printed: Printed,
}

/// Without what it printed.
impl fmt::Debug for Now {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Now")
            .field("state", &self.state)
            .field("began", &self.began)
            .field("took", &self.took)
            .field("printed", &self.printed)
            .finish_non_exhaustive()
    }
}

/// What running a hook's command takes.
struct Job {
    command: String,
    cwd: PathBuf,
    /// What is changed in the environment it inherits.
    inherited: Vec<Inherited>,
    env: Vec<(String, String)>,
}

impl Run {
    fn new(id: u64, task: &Task, asked: &HookAsked<'_>, live: Arc<Live>) -> Self {
        let now = Now {
            state: HookState::Waiting,
            began: now_millis(),
            since: Instant::now(),
            took: None,
            unsaid: String::new(),
            printed: Printed::default(),
        };
        Self {
            id,
            task: task.id,
            project: task.project_id,
            hook: asked.hook,
            session: asked.session,
            now: Mutex::new(now),
            stopped: watch::Sender::new(None),
            over: watch::Sender::new(false),
            live,
        }
    }

    fn is_over(&self) -> bool {
        lock(&self.now).state.over()
    }

    /// Whether it is over and holds what it stood before.
    fn holds(&self) -> bool {
        let now = lock(&self.now);
        now.state.over() && now.state != HookState::Passed
    }

    fn runs(&self) -> bool {
        lock(&self.now).state == HookState::Running
    }

    /// Asks it to stop for `why`, unless it is over or was asked already. Whatever carries it
    /// out ends it.
    fn stop(&self, why: HookStop) {
        // Held meanwhile, so that it is not over between the look and the asking.
        let now = lock(&self.now);
        if !now.state.over() {
            self.stopped
                .send_if_modified(|asked| asked.is_none() && asked.replace(why).is_none());
        }
        drop(now);
    }

    fn is_stopped(&self) -> bool {
        self.stopped.borrow().is_some()
    }

    /// Waits until it is asked to stop.
    async fn stop_asked(&self) {
        let mut stopped = self.stopped.subscribe();
        // The sender is this run's own, so it is there for as long as this waits.
        stopped.wait_for(Option::is_some).await.ok();
    }

    /// Waits until it is over.
    async fn gone(&self) {
        let mut over = self.over.subscribe();
        over.wait_for(|over| *over).await.ok();
    }

    /// Says, on its first report, that it waits for a place, or runs.
    fn begun(&self, runs: bool) {
        let mut now = lock(&self.now);
        if runs {
            now.state = HookState::Running;
        }
        self.report(&mut now);
    }

    /// Moves it on from waiting to running, from when on it is timed.
    fn place_got(&self) {
        let mut now = lock(&self.now);
        now.state = HookState::Running;
        now.began = now_millis();
        now.since = Instant::now();
        self.report(&mut now);
    }

    /// Keeps a line it printed, to be published with the next report.
    fn say(&self, line: &str) {
        let mut now = lock(&self.now);
        now.unsaid.push_str(&plain(line));
        now.unsaid.push('\n');
        if now.unsaid.len() >= REPORT_AT {
            self.report(&mut now);
        }
    }

    /// Notes how it ended: as `ended`, unless it was asked to stop before. The first end stands:
    /// says whether this was it.
    fn end(&self, ended: HookState) -> bool {
        let mut now = lock(&self.now);
        if now.state.over() {
            return false;
        }
        let stopped = *self.stopped.borrow();
        now.state = stopped.map_or(ended, HookState::stopped);
        now.took = Some(now.since.elapsed());
        self.report(&mut now);
        drop(now);
        self.over.send_replace(true);
        true
    }

    /// Publishes how it stands, with what it printed since the last report. `now` is locked by
    /// the caller until that is done, so that reports go out in order.
    fn report(&self, now: &mut Now) {
        let output = std::mem::take(&mut now.unsaid);
        now.printed.take_in(output.as_bytes());
        let to = now.printed.length();
        let from = to - output.len() as u64;
        let progress = self.shown(now, output, (from, to));
        self.live
            .publish_apart(AgentEvent::PublishHook { progress });
    }

    /// Publishes what it prints every [`REPORT_EVERY`], for as long as this is waited on.
    async fn keep_reporting(&self) -> ! {
        loop {
            tokio::time::sleep(REPORT_EVERY).await;
            self.report_new();
        }
    }

    /// Publishes what it printed since the last report, if it printed anything.
    fn report_new(&self) {
        let mut now = lock(&self.now);
        if !now.unsaid.is_empty() {
            self.report(&mut now);
        }
    }

    /// How it stands, with the end of what it printed.
    fn now(&self) -> HookRun {
        let now = lock(&self.now);
        let read = now.printed.read(None);
        self.shown(&now, read.text, (read.start, read.end))
    }

    fn shown(&self, now: &Now, output: String, (from, to): (u64, u64)) -> HookRun {
        let millis = |took: Duration| u64::try_from(took.as_millis()).unwrap_or(u64::MAX);
        HookRun {
            id: self.id,
            task_id: self.task,
            hook: self.hook,
            session: self.session,
            state: now.state.clone(),
            began: now.began,
            took: now.took.map(millis),
            output,
            from,
            to,
        }
    }
}

/// Whether there is a place for `run` among `runs`: fewer than `limit` of its project's hooks
/// run, or there is no limit.
fn place_free(runs: &[Arc<Run>], run: &Run, limit: u32) -> bool {
    let busy = runs
        .iter()
        .filter(|other| other.project == run.project && other.id != run.id && other.runs())
        .count();
    limit == 0 || u32::try_from(busy).is_ok_and(|busy| busy < limit)
}

impl PublishHooks {
    /// Puts `run` among those under way, in place of its task's last one, with a place to run in
    /// if there is one.
    fn begin(&self, run: &Arc<Run>, limit: u32) {
        let mut runs = lock(&self.runs);
        runs.retain(|other| other.task != run.task || !other.is_over());
        runs.push(Arc::clone(run));
        if self.closed.load(Ordering::SeqCst) {
            run.stop(HookStop::Asked);
        }
        // Under the lock on them all, so that two do not both take the last place.
        run.begun(place_free(&runs, run, limit));
    }

    /// Waits until `run` has a place to run in. Says whether it has: one stopped meanwhile does
    /// not get one.
    async fn place(&self, run: &Run, limit: u32) -> bool {
        let mut freed = pin!(self.places.notified());
        // Listening before looking, so that a place freed in between is not missed.
        freed.as_mut().enable();
        while !run.is_stopped() && !self.place_taken(run, limit) {
            tokio::select! {
                () = freed.as_mut() => {}
                () = run.stop_asked() => {}
            }
            freed.set(self.places.notified());
            freed.as_mut().enable();
        }
        !run.is_stopped()
    }

    /// Whether `run` has a place, having taken one if there was one free.
    fn place_taken(&self, run: &Run, limit: u32) -> bool {
        let runs = lock(&self.runs);
        let waits = !run.runs();
        let free = place_free(&runs, run, limit);
        if waits && free {
            run.place_got();
        }
        drop(runs);
        !waits || free
    }

    /// The runs of task `task` that are not over.
    fn under_way(&self, task: i64) -> Vec<Arc<Run>> {
        let runs = lock(&self.runs);
        let of_task = runs.iter().filter(|run| run.task == task && !run.is_over());
        of_task.cloned().collect()
    }

    /// Whether a run of any task is not over.
    pub(crate) fn any_under_way(&self) -> bool {
        lock(&self.runs).iter().any(|run| !run.is_over())
    }

    /// The runs of task `task` that are kept, by number.
    fn kept(&self, task: i64) -> Vec<Arc<Run>> {
        let mut runs = lock(&self.runs).clone();
        runs.retain(|run| run.task == task);
        runs.sort_by_key(|run| run.id);
        runs
    }

    /// Notes how `run` ended, as [`Run::end`] does. Of a task's runs that ended only the last is
    /// kept, and from the moment it has, for whoever looks once it is over.
    fn end(&self, run: &Run, ended: HookState) {
        let mut runs = lock(&self.runs);
        if run.end(ended) {
            runs.retain(|other| other.task != run.task || other.id == run.id || !other.is_over());
        }
    }
}

/// A run's place among those under way, held by whatever carries it out. Letting go of it says
/// the run is over, also when it was given up halfway, as when the runtime goes.
struct Place {
    hooks: Arc<PublishHooks>,
    run: Arc<Run>,
}

impl Drop for Place {
    fn drop(&mut self) {
        self.hooks
            .end(&self.run, HookState::stopped(HookStop::Asked));
        self.hooks.places.notify_waiters();
    }
}

/// Whoever waits for a run. Its going, which is what dropping this says, stops the run.
struct Waiter(Arc<Run>);

impl Drop for Waiter {
    fn drop(&mut self) {
        self.0.stop(HookStop::Gone);
    }
}

/// Carries out the run at `place`, with what it prints also sent to `lines`, and notes how it
/// ended.
async fn carried_out(place: Place, job: Result<Job>, limit: u32, lines: UnboundedSender<String>) {
    let run = &place.run;
    let ended = match job {
        Ok(job) => tokio::select! {
            ended = worked(&place, &job, limit, &lines) => ended,
            never = run.keep_reporting() => never,
        },
        Err(error) => HookState::ended(run.hook, &Err(error)),
    };
    place.hooks.end(run, ended);
}

/// Runs the command of the run at `place` once it has a place, and says how it ended.
async fn worked(
    Place { hooks, run }: &Place,
    job: &Job,
    limit: u32,
    lines: &UnboundedSender<String>,
) -> HookState {
    if !run.runs() {
        // Said to whoever committed or pushed only: front ends have it as its state.
        let waits = format!(
            "waiting for a place: as many hooks run as `max_hooks` allows ({limit} at once)"
        );
        lines.send(waits).ok();
    }
    if !hooks.place(run, limit).await {
        return HookState::stopped(HookStop::Asked);
    }
    let sink = |line: &str| {
        run.say(line);
        // Nobody may be listening any more, which stops the run by itself.
        lines.send(line.to_string()).ok();
    };
    let group = OnceLock::new();
    let started = |leader| {
        group.set(leader).ok();
        !run.is_stopped()
    };
    let env = (job.inherited.as_slice(), job.env.as_slice());
    let name = run.hook.as_str();
    let left = Some(LEFT_OPEN_FOR);
    let running = hooks::run_in_group(name, &job.command, &job.cwd, env, left, &sink, &started);
    let mut running = pin!(running);
    tokio::select! {
        ran = &mut running => return HookState::ended(run.hook, &ran),
        () = run.stop_asked() => {}
    }
    if let Some(leader) = group.get() {
        ended_with_all(*leader, running).await;
    }
    HookState::stopped(HookStop::Asked)
}

/// Ends the process group `leader` leads, with everything it started, and waits until `running`,
/// which follows it, has seen its end. What it still prints is taken in meanwhile, or it could
/// wait for that instead of ending.
async fn ended_with_all(leader: u32, mut running: Pin<&mut impl Future<Output = Result<()>>>) {
    let mut ending = pin!(stacks::end_group(leader));
    tokio::select! {
        _ = &mut running => {
            ending.await;
        }
        _ = &mut ending => {
            tokio::time::timeout(OVER_WITHIN, running).await.ok();
        }
    }
}

/// Asks each of `runs` to stop for `why`, all at once, and waits until they are over.
async fn stopped_all(runs: &[Arc<Run>], why: HookStop) {
    for run in runs {
        run.stop(why);
    }
    for run in runs {
        run.gone().await;
    }
}

impl Core {
    /// Runs the hook `asked` for in `task` of repository `project`, and says how it ended: `None`
    /// when none is set, and what it stands before goes on. The one way a hook is run, whoever
    /// commits or pushes. What it prints goes to `sink` as it comes. Dropped before the hook is
    /// over, this stops it, with everything it started ([`HookStop::Gone`]).
    pub(crate) async fn publish_hook_run(
        &self,
        (project, task): (&Project, &Task),
        asked: HookAsked<'_>,
        sink: OutputSink<'_>,
    ) -> Option<HookRun> {
        let config = self.config_in(&project.name, task.environment.as_deref());
        if config
            .as_ref()
            .is_ok_and(|config| !asked.hook.set_in(config))
        {
            return None;
        }
        let limit = config.as_ref().map_or(0, |config| config.max_hooks);
        let job = match config {
            Ok(config) => self.publish_hook_job((project, task), &config, asked).await,
            Err(error) => Err(error),
        };
        let hooks = &self.publish_hooks;
        let id = hooks.numbered.fetch_add(1, Ordering::Relaxed) + 1;
        let run = Arc::new(Run::new(id, task, &asked, Arc::clone(&self.live)));
        hooks.begin(&run, limit);
        let place = Place {
            hooks: Arc::clone(hooks),
            run: Arc::clone(&run),
        };
        let waiter = Waiter(run);
        let (lines, mut heard) = unbounded_channel();
        tokio::spawn(carried_out(place, job, limit, lines));
        // Until what carries it out lets go of the other end, having noted how it ended.
        while let Some(line) = heard.recv().await {
            sink(&line);
        }
        waiter.0.gone().await;
        Some(waiter.0.now())
    }

    /// What running the hook `asked` for takes, with `config` as `task` sees it.
    async fn publish_hook_job(
        &self,
        (project, task): (&Project, &Task),
        config: &ProjectConfig,
        asked: HookAsked<'_>,
    ) -> Result<Job> {
        let template = asked.hook.of(&config.hooks);
        let (command, mut env) = self.hook_command(template, project, config, task)?;
        let index = asked
            .index
            .map(|index| index.to_string_lossy().into_owned());
        env.extend(index.map(|index| ("GIT_INDEX_FILE".to_string(), index)));
        Ok(Job {
            command,
            cwd: task.worktree_path.clone(),
            inherited: environment::without_gits(&task.worktree_path).await?,
            env,
        })
    }

    /// The task's `commit` and `push` hooks as they stand, by number, each with the end of what it
    /// printed: every one under way, since an agent's commit can run its hook beside the user's
    /// push, and the last that ended, unless a later one has begun. Empty when none has run in
    /// this process.
    pub fn task_hook_runs(&self, project: &str, name: &str) -> Result<Vec<HookRun>> {
        let (_, task) = self.repo_task(project, name)?;
        let kept = self.publish_hooks.kept(task.id);
        Ok(kept.iter().map(|run| run.now()).collect())
    }

    /// Stops the task's hook numbered `run` for the user, with everything it started, and waits
    /// until it is over: what it stood before is not committed or pushed. Nothing is done if it
    /// is over already, or is none of the task's in this process.
    pub async fn task_hook_stop(&self, project: &str, name: &str, run: u64) -> Result<()> {
        let (_, task) = self.repo_task(project, name)?;
        let mut runs = self.publish_hooks.under_way(task.id);
        runs.retain(|one| one.id == run);
        stopped_all(&runs, HookStop::User).await;
        Ok(())
    }

    /// Stops every `commit` and `push` hook this process runs, and any begun from now on: for
    /// when Swarmed quits, or the command line is interrupted. Each is ended with what it
    /// started, and is over once this returns.
    pub async fn publish_hooks_stop_all(&self) {
        self.publish_hooks.closed.store(true, Ordering::SeqCst);
        let runs = lock(&self.publish_hooks.runs).clone();
        let under_way: Vec<Arc<Run>> = runs.into_iter().filter(|run| !run.is_over()).collect();
        stopped_all(&under_way, HookStop::Asked).await;
    }

    /// Stops the hooks of a task that is being removed, and waits until they are over, so that
    /// nothing of them works on in a worktree that is about to go.
    pub(crate) async fn publish_hooks_stop_for_removal(&self, task: &Task, sink: OutputSink<'_>) {
        let runs = self.publish_hooks.under_way(task.id);
        for run in &runs {
            let hook = run.hook.as_str();
            sink(&format!(
                "stopping its {hook} hook, as the task is being removed"
            ));
        }
        stopped_all(&runs, HookStop::Removed).await;
    }

    /// Forgets task `task`'s last hook, and what it printed.
    pub(crate) fn publish_hooks_forgotten(&self, task: i64) {
        lock(&self.publish_hooks.runs).retain(|run| run.task != task || !run.is_over());
    }

    /// Forgets the hook of task `task` that held what the user has now done past it: nothing is
    /// held any more, and a window opened later must not say so. An agent's was not gone past.
    pub(crate) fn publish_hooks_gone_past(&self, task: i64) {
        lock(&self.publish_hooks.runs)
            .retain(|run| run.task != task || run.session.is_some() || !run.holds());
    }

    /// How the sidebar marks task `task` while a hook of its is under way: by one that runs
    /// before one that waits, and by the latest.
    pub(crate) fn publish_hook_mark(&self, task: i64) -> Option<HookMark> {
        let runs = self.publish_hooks.under_way(task);
        let marks = runs.iter().filter_map(|run| {
            let now = lock(&run.now);
            let mark = HookMark {
                hook: run.hook,
                waiting: now.state == HookState::Waiting,
                began: now.began,
            };
            // It may have ended since it was listed.
            (!now.state.over()).then_some((run.id, mark))
        });
        let shown = marks.max_by_key(|(id, mark)| (!mark.waiting, *id));
        shown.map(|(_, mark)| mark)
    }
}
