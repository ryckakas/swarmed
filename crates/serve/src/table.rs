//! What a browser elsewhere may call: the commands served, those served only while the user
//! has `remote_shell` on too, each as the app's own in `crates/app/src/commands.rs`, and those
//! never served, by why.
//!
//! - **By the app's names and arguments.** Each command takes the arguments
//!   `ui/src/api/tauri.ts` sends (`commandsOver`), in camelCase as Tauri takes them, and makes
//!   the same one call of the core as the app's command of that name, by way of
//!   `Core::from_device` where a device may do less. A test calls each over HTTP as the app's
//!   tests do over IPC, and another holds every name `tauri.ts` invokes to exactly one of the
//!   three lists here. `tests/alike.rs` holds each served command to the app's command of its
//!   name, read from `commands.rs`: arguments of the same names and types, the same calls of the
//!   core and the same way of running.
//! - **Run as the app runs it.** A plain `#[tauri::command]` runs on the app's main thread, one
//!   at a time in the order they came, with no Tokio runtime: here on [`Ordered`]'s thread,
//!   and `GET /api` says it is ordered, so that `http.ts` sends the next only once it is
//!   answered. A `#[tauri::command(async)]` runs on Tokio's blocking threads, and an `async fn`
//!   on the runtime, each in a task of its own: a client gone does not cut one short.
//! - **Served** ([`SERVED`]) is what reads and answers a conversation from a browser: the
//!   sidebar, transcripts, sending and the queue, permission requests and questions, stopping a
//!   turn, and starting a task or a session; tidying that can be undone: a session snoozed,
//!   pinned, renamed, closed and reopened, a task put away and brought back; and agents' views,
//!   MCP apps and their tool calls, and images, shown and pasted; and what a task or one turn
//!   changed, as lists of files and their diffs. A task's hook lines go to every event stream
//!   (`events.rs`), as the app emits them to every window.
//! - **Of a worktree, only its changes are read**, and nothing is written. The core refuses a
//!   path that leaves the worktree, and shows a link by where it points. What would hand out
//!   whole files, for their pictures and previews (`task_change_version`, `session_turn_version`,
//!   `session_worktree_image`), is not served, nor who wrote a line (`task_line_authors`), which
//!   is no part of reading the changes: each gets a decision of its own if it is missed.
//! - **What cannot be undone is never served**, whichever way `remote_shell` is: deleting a
//!   session with its conversation, and removing a task with its worktree.
//! - **Served behind `remote_shell`** ([`SHELL`]), off by default and the user's alone: the
//!   session's terminal, Claude Code opened in one, an interactive helper's, the task's browser
//!   and its Android emulator. A paired device then types into a shell as the user. While it is
//!   off, `GET /api` does not list them and a call is refused in words that name the setting
//!   (`desk.rs`); what they print and show reaches the event stream only while it is on
//!   (`events.rs`); and Claude Code's screens are blanked (`kept.rs`), in the stream and in
//!   `session_events`, the one answer that holds them, which runs as [`Run::Screens`] to be
//!   told whether it is on.
//! - **No device puts a session in a mode in which its agent asks nothing,** Bypass or on some
//!   agents Auto, whichever way `remote_shell` is. The commands that could go through
//!   `Core::from_device` (`from_device.rs` in the core), which refuses it on the typed value and is
//!   else the core's own command of that name. `tests/bypass.rs` finds which those are and holds
//!   them to it, one added later too.
//! - **`shell`, wherever it is asked for here,** is whether all that is served to whoever calls,
//!   which `Caller::shells` alone says (`caller.rs`): as `remote_shell` stands for a paired
//!   browser, and false for the phone app, always.
//! - **A document for a frame is handed out by the server.** `view_put` and `app_put` run as
//!   [`Run::Shown`]: in order, as the app's plain commands of those names, with the same one
//!   call of the core. What the core answers names the document by the core's own id;
//!   `Desk::run` (`desk.rs`) then swaps it for a random one, kept with the device that asked,
//!   which the document is served by (`views.rs`).
//! - **`view_rule` is the one command that asks the core for something else than the app's does.**
//!   Whether views are kept off the network is another question in the app's own window than in a
//!   page elsewhere, and the window's answer is not to be had here.
//! - **One definition of a start.** What a session runs with and how a task is started
//!   (`Running`, `Start`, `TaskChoice`) are the core's (`start_options.rs`), which the app's
//!   commands take too: a field added there reaches both.
//! - **Refused words:** arguments a command does not take are `400`; a command the core
//!   refused is `422` with the core's words, which the window shows as it shows the app's
//!   `CommandError`; one that failed outright is `500`.

use std::collections::BTreeMap;

use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use hyper::StatusCode;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use swarmed_core::agent::Auth;
use swarmed_core::{
    AccountChoice, AppCsp, Attached, BrowserGo, Core, DeviceKey, DevicePlatform, DeviceTouch,
    DeviceWheel, EnvironmentChoice, KeyInput, MouseInput, PageFound, ROLES, Running, SiteChoice,
    Start, TaskChoice, Viewport, hooks,
};

use crate::events::HookLine;
use crate::kept;
use crate::ordered::Ordered;
use crate::server::Hooks;
use crate::views::Kind;

/// Why a command was not run, or failed, as a browser is told.
#[derive(Debug)]
pub(crate) struct Refusal {
    pub(crate) status: StatusCode,
    pub(crate) message: String,
}

impl Refusal {
    /// A command that failed outright, such as by a panic.
    pub(crate) fn failed(command: &str) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: format!("`{command}` failed on the Mac."),
        }
    }
}

impl From<swarmed_core::Error> for Refusal {
    fn from(error: swarmed_core::Error) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            message: error.to_string(),
        }
    }
}

/// What a command answers: its result as JSON, `null` for none.
pub(crate) type Answer = Result<Value, Refusal>;

/// A command running on the runtime.
pub(crate) type Pending = Pin<Box<dyn Future<Output = Answer> + Send>>;

/// How a command runs, as the app runs the command of its name.
pub(crate) enum Run {
    /// A plain `#[tauri::command]`: in order, on the thread with no runtime.
    Ordered(fn(&Arc<Core>, Value) -> Answer),
    /// A `#[tauri::command(async)]`: on a blocking thread.
    Blocking(fn(&Arc<Core>, Value) -> Answer),
    /// An `async fn` command: on the runtime.
    Awaited(fn(Arc<Core>, Hooks, Value) -> Pending),
    /// A plain `#[tauri::command]` that hands over a document of this kind for a frame: in
    /// order, as [`Run::Ordered`]; the server then hands out an id of its own for the
    /// document in place of the core's (`views.rs`).
    Shown(Kind, fn(&Arc<Core>, Value) -> Answer),
    /// A `#[tauri::command(async)]` whose answer may hold Claude Code's screens: on a blocking
    /// thread, as [`Run::Blocking`], told whether they are served (`remote_shell`), so that it
    /// blanks them while they are not (`kept.rs`).
    Screens(fn(&Arc<Core>, Value, bool) -> Answer),
}

/// A command a browser elsewhere may call.
pub(crate) struct Command {
    pub(crate) name: &'static str,
    run: Run,
}

impl Command {
    /// Whether it runs in order, after the one before it has answered.
    pub(crate) const fn ordered(&self) -> bool {
        matches!(self.run, Run::Ordered(_) | Run::Shown(..))
    }

    /// The kind of document it hands over for a frame, if it hands one over.
    pub(crate) const fn shows(&self) -> Option<Kind> {
        match self.run {
            Run::Shown(kind, _) => Some(kind),
            Run::Ordered(_) | Run::Blocking(_) | Run::Awaited(_) | Run::Screens(_) => None,
        }
    }

    /// How it runs, for the test that holds it to the app's command of its name.
    #[cfg(test)]
    pub(crate) const fn run(&self) -> &Run {
        &self.run
    }
}

/// The commands served, while `shell` says whether terminals, Claude Code's screens and the
/// tasks' browsers and emulators are too (`remote_shell`): [`SERVED`], and [`SHELL`] with it.
pub(crate) fn offered(shell: bool) -> impl Iterator<Item = &'static Command> {
    let shells: &'static [Command] = if shell { SHELL } else { &[] };
    SERVED.iter().chain(shells)
}

/// The command served by this name, if it is: one of [`SHELL`] only while `shell` says so.
pub(crate) fn served(name: &str, shell: bool) -> Option<&'static Command> {
    offered(shell).find(|command| command.name == name)
}

/// Whether the command of this name is served only while `remote_shell` is on.
pub(crate) fn of_shell(name: &str) -> bool {
    SHELL.iter().any(|command| command.name == name)
}

/// Runs `command` on `core` with `arguments`, as the app would; `shell` says whether Claude
/// Code's screens are served (`remote_shell`), for a command whose answer may hold them.
pub(crate) async fn run(
    command: &'static Command,
    core: Arc<Core>,
    ordered: &Ordered,
    hooks: &Hooks,
    shell: bool,
    arguments: Value,
) -> Answer {
    let failed = || Refusal::failed(command.name);
    match command.run {
        Run::Ordered(call) | Run::Shown(_, call) => {
            ordered.run(move || call(&core, arguments), failed).await
        }
        Run::Blocking(call) => tokio::task::spawn_blocking(move || call(&core, arguments))
            .await
            .unwrap_or_else(|_| Err(failed())),
        Run::Screens(call) => tokio::task::spawn_blocking(move || call(&core, arguments, shell))
            .await
            .unwrap_or_else(|_| Err(failed())),
        Run::Awaited(call) => tokio::spawn(call(core, hooks.clone(), arguments))
            .await
            .unwrap_or_else(|_| Err(failed())),
    }
}

/// Reads a command's arguments as `A`.
fn taken<A: DeserializeOwned>(arguments: Value) -> Result<A, Refusal> {
    serde_json::from_value(arguments).map_err(|error| Refusal {
        status: StatusCode::BAD_REQUEST,
        message: format!("invalid arguments: {error}"),
    })
}

/// A command's result as JSON.
fn given<T: Serialize>(result: swarmed_core::Result<T>) -> Answer {
    let result = result?;
    serde_json::to_value(result).map_err(|error| Refusal {
        status: StatusCode::INTERNAL_SERVER_ERROR,
        message: error.to_string(),
    })
}

/// Reads the arguments as `A`, calls `call` with them, and gives its result.
fn answer<A: DeserializeOwned, T: Serialize>(
    arguments: Value,
    call: impl FnOnce(A) -> swarmed_core::Result<T>,
) -> Answer {
    given(call(taken(arguments)?))
}

/// The same for a command that runs on the runtime.
fn awaited<A, T, F>(arguments: Value, call: impl FnOnce(A) -> F + Send + 'static) -> Pending
where
    A: DeserializeOwned + Send + 'static,
    T: Serialize,
    F: Future<Output = swarmed_core::Result<T>> + Send + 'static,
{
    Box::pin(async move { given(call(taken(arguments)?).await) })
}

/// A hook's lines for task `task` of `project`, sent to every event stream, as the app's
/// `hook_sink` emits them to every window. Nobody listening is no reason to fail the hook.
fn hook_sink(hooks: Hooks, project: String, task: String) -> impl Fn(&str) + Send + Sync {
    move |line| {
        let line = HookLine {
            project: project.clone(),
            task: task.clone(),
            line: line.to_owned(),
        };
        hooks.send(line).ok();
    }
}

// The arguments of the commands, each as `tauri.ts` sends it, in camelCase as Tauri takes them.
// Several commands take the same. What is inside one argument keeps its own names, as in the app.

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Nothing {}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfProject {
    project: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfTask {
    project: String,
    name: String,
}

/// One changed file of a task's.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChangeOfTask {
    project: String,
    name: String,
    path: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfSession {
    id: i64,
}

/// A session's turn, by the message that began it.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfTurn {
    id: i64,
    message: usize,
}

/// One file a session's turn changed.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChangeOfTurn {
    id: i64,
    message: usize,
    path: String,
}

/// A session's history, or with `waiting` only the events in it that still wait for the user, and
/// how its agent stopped if it failed (`Core::session_waiting`).
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct History {
    id: i64,
    waiting: Option<bool>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct MaybeOfSession {
    id: Option<i64>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct EffortOf {
    agent: String,
    model: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Search {
    query: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Find {
    words: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClosedIn {
    project: String,
    task: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Descendants {
    id: i64,
    closed: bool,
}

/// A message with what it points at besides its words: none of each left out.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Message {
    id: i64,
    text: String,
    files: Option<Vec<PathBuf>>,
    sessions: Option<Vec<i64>>,
    github: Option<Vec<u64>>,
    elements: Option<Vec<u64>>,
}

impl Message {
    fn attached(&self) -> Attached {
        Attached {
            files: self.files.clone().unwrap_or_default(),
            sessions: self.sessions.clone().unwrap_or_default(),
            github: self.github.clone().unwrap_or_default(),
            elements: self.elements.clone().unwrap_or_default(),
        }
    }
}

/// A queued message changed: its number, and the message as it is now.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueueEdit {
    message: u64,
    #[serde(flatten)]
    edited: Message,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Queued {
    id: i64,
    message: u64,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Allow {
    id: i64,
    request_id: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Deny {
    id: i64,
    request_id: String,
    reason: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answering {
    id: i64,
    request_id: String,
    answers: BTreeMap<String, String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommandAnswers {
    id: i64,
    request_id: String,
    answers: Option<BTreeMap<String, String>>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConfigAnswer {
    request_id: String,
    accepted: bool,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SiteAnswer {
    session_id: i64,
    request_id: String,
    choice: SiteChoice,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Configure {
    id: i64,
    how: Running,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snooze {
    id: i64,
    until: Option<i64>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pinned {
    id: i64,
    pinned: bool,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rename {
    id: i64,
    title: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Close {
    id: i64,
    with_workers: bool,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct FinishTask {
    project: String,
    name: String,
    close_workers: bool,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewSession {
    project: String,
    task: String,
    agent: Option<String>,
    role: Option<String>,
    how: Running,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct NameFor {
    project: String,
    prompt: String,
    agent: Option<String>,
    account: Option<AccountChoice>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewTask {
    project: String,
    name: String,
    branch: Option<String>,
    environment: Option<EnvironmentChoice>,
    account: Option<AccountChoice>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartTask {
    project: String,
    name: String,
    start: Start,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ViewPut {
    document: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ViewRuleOf {
    found: PageFound,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppPut {
    id: i64,
    tool_use_id: String,
    document: PathBuf,
    csp: AppCsp,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppCall {
    id: i64,
    tool_use_id: String,
    tool: String,
    arguments: Value,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImageOf {
    id: i64,
    path: PathBuf,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImagesPasted {
    id: i64,
    images: Vec<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct TerminalSize {
    id: i64,
    cols: u16,
    rows: u16,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Typed {
    id: i64,
    data: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClaudeTerminal {
    id: i64,
    command: String,
    cols: u16,
    rows: u16,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfTaskId {
    task_id: i64,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrowserShown {
    task_id: i64,
    tab: Option<String>,
    viewport: Viewport,
}

/// What the pointer, a key, a finger or the wheel did on a picture of the task's.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Input<T> {
    task_id: i64,
    input: T,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pasted {
    task_id: i64,
    text: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct TabGoes {
    task_id: i64,
    tab: String,
    go: BrowserGo,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewTab {
    task_id: i64,
    url: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfTab {
    task_id: i64,
    tab: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Dialog {
    task_id: i64,
    tab: String,
    accept: bool,
    text: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pick {
    task_id: i64,
    session_id: i64,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Elements {
    id: i64,
    numbers: Vec<u64>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfPlatform {
    task_id: i64,
    platform: DevicePlatform,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeviceShown {
    task_id: i64,
    viewport: Viewport,
}

/// Makes a task as the app's `task_new` does: a name that is taken gives way to the first
/// free one, and no environment or account named is the project's default
/// (`TaskChoice::options`).
async fn task_new(core: Arc<Core>, hooks: Hooks, asked: NewTask) -> Answer {
    let NewTask {
        project,
        name,
        branch,
        environment,
        account,
    } = asked;
    let task = TaskChoice {
        branch,
        environment,
        account,
        ..TaskChoice::default()
    };
    let sink = hook_sink(hooks, project.clone(), name.clone());
    given(core.task_new(&project, &name, task.options(), &sink).await)
}

/// Starts a task from a prompt as the app's `task_start` does: the task and its first session
/// are made and returned while the setup goes on without anybody waiting for it.
async fn task_start(core: Arc<Core>, hooks: Hooks, asked: StartTask) -> Answer {
    let StartTask {
        project,
        name,
        start,
    } = asked;
    let (task, first) = start.split();
    let sink = hook_sink(hooks, project.clone(), name.clone());
    let options = task.options();
    let starting =
        core.from_device()
            .task_start(&project, &name, options, first, Auth::default(), &sink);
    given(starting.await.map(|(started, _going)| started))
}

/// Puts a task away as the app's `task_done` does: answers what went wrong on the way, to be
/// said, and the window reads the tree again for the sessions it closed.
async fn task_done(core: Arc<Core>, hooks: Hooks, asked: FinishTask) -> Answer {
    let FinishTask {
        project,
        name,
        close_workers,
    } = asked;
    let sink = hook_sink(hooks, project.clone(), name.clone());
    let done = core.task_done(&project, &name, close_workers, &sink).await;
    given(done.map(|done| done.notes))
}

/// Every command served, by the name the UI calls it.
#[rustfmt::skip]
pub(crate) static SERVED: &[Command] = &[
    // What the window reads.
    Command { name: "overview", run: Run::Blocking(|core, a| answer(a, |_: Nothing| core.overview())) },
    Command { name: "agents", run: Run::Blocking(|core, a| answer(a, |_: Nothing| Ok(core.agents()))) },
    Command { name: "roles", run: Run::Ordered(|_, a| answer(a, |_: Nothing| Ok(ROLES.to_vec()))) },
    Command { name: "accounts", run: Run::Blocking(|core, a| answer(a, |_: Nothing| core.accounts())) },
    Command { name: "account_default", run: Run::Blocking(|core, a| answer(a, |a: OfProject| core.account_default(&a.project))) },
    Command { name: "settings", run: Run::Blocking(|core, a| answer(a, |_: Nothing| core.settings().map(kept::settings_passed))) },
    Command { name: "config_problems", run: Run::Blocking(|core, a| answer(a, |_: Nothing| core.config_problems())) },
    Command { name: "custom_layout", run: Run::Blocking(|core, a| answer(a, |_: Nothing| core.custom_layout())) },
    Command { name: "stylesheet", run: Run::Blocking(|core, a| answer(a, |_: Nothing| core.stylesheet())) },
    Command { name: "terminal_config", run: Run::Blocking(|core, a| answer(a, |_: Nothing| core.terminal_config())) },
    Command { name: "templates", run: Run::Blocking(|core, a| answer(a, |_: Nothing| core.templates())) },
    Command { name: "account_usages", run: Run::Blocking(|core, a| answer(a, |_: Nothing| core.account_usages())) },
    Command { name: "effort_default", run: Run::Blocking(|core, a| answer(a, |a: EffortOf| core.effort_default(&a.agent, a.model.as_deref()))) },
    Command { name: "agent_setups", run: Run::Blocking(|core, a| answer(a, |_: Nothing| core.agent_setups())) },
    Command { name: "environments", run: Run::Blocking(|core, a| answer(a, |a: OfProject| core.environments(&a.project).map(kept::without_values))) },
    Command { name: "environment_default", run: Run::Blocking(|core, a| answer(a, |a: OfProject| core.environment_default(&a.project))) },
    Command { name: "branch_choices", run: Run::Awaited(|core, _, a| awaited(a, move |a: OfProject| async move { core.branch_choices(&a.project).await })) },
    Command { name: "task_setup_log", run: Run::Blocking(|core, a| answer(a, |a: OfTask| core.task_setup_log(&a.project, &a.name))) },
    Command { name: "session_events", run: Run::Screens(|core, a, shell| answer(a, |a: History| core.session_history(a.id, a.waiting.unwrap_or(false)).map(|history| kept::history_passed(history, shell)))) },
    Command { name: "session_queue", run: Run::Blocking(|core, a| answer(a, |a: OfSession| core.session_queue(a.id))) },
    Command { name: "session_reachable", run: Run::Blocking(|core, a| answer(a, |a: OfSession| core.session_reachable(a.id))) },
    Command { name: "project_reachable", run: Run::Blocking(|core, a| answer(a, |a: OfProject| core.project_reachable(&a.project))) },
    Command { name: "slash_commands", run: Run::Blocking(|core, a| answer(a, |a: MaybeOfSession| core.slash_commands(a.id))) },
    Command { name: "status_line", run: Run::Awaited(|core, _, a| awaited(a, move |a: OfSession| async move { core.status_line(a.id).await })) },
    Command { name: "sessions_search", run: Run::Blocking(|core, a| answer(a, |a: Search| core.sessions_search(&a.query))) },
    Command { name: "find", run: Run::Blocking(|core, a| answer(a, |a: Find| core.find(&a.words))) },
    Command { name: "sessions_closed", run: Run::Blocking(|core, a| answer(a, |a: ClosedIn| core.sessions_closed(&a.project, &a.task))) },
    Command { name: "session_descendants", run: Run::Blocking(|core, a| answer(a, |a: Descendants| core.session_descendants(a.id, a.closed))) },
    // What a task has changed, and what one turn did: the files, and each one's diff.
    Command { name: "task_changes", run: Run::Awaited(|core, _, a| awaited(a, move |a: OfTask| async move { core.task_changes(&a.project, &a.name).await })) },
    Command { name: "task_diff", run: Run::Awaited(|core, _, a| awaited(a, move |a: ChangeOfTask| async move { core.task_diff(&a.project, &a.name, &a.path).await })) },
    Command { name: "session_turns", run: Run::Blocking(|core, a| answer(a, |a: OfSession| core.session_turns(a.id))) },
    Command { name: "session_turn_changes", run: Run::Awaited(|core, _, a| awaited(a, move |a: OfTurn| async move { core.session_turn_changes(a.id, a.message).await })) },
    Command { name: "session_turn_diff", run: Run::Awaited(|core, _, a| awaited(a, move |a: ChangeOfTurn| async move { core.session_turn_diff(a.id, a.message, &a.path).await })) },
    // Sending, and the queue.
    Command { name: "session_send", run: Run::Awaited(|core, _, a| awaited(a, move |a: Message| async move { core.session_message(a.id, &a.text, &a.attached(), Auth::default()) })) },
    Command { name: "session_enqueue", run: Run::Ordered(|core, a| answer(a, |a: Message| core.session_enqueue_message(a.id, &a.text, &a.attached()))) },
    Command { name: "session_queue_edit", run: Run::Ordered(|core, a| answer(a, |a: QueueEdit| core.session_queue_edit_message(a.edited.id, a.message, &a.edited.text, &a.edited.attached()))) },
    Command { name: "session_queue_hold", run: Run::Ordered(|core, a| answer(a, |a: Queued| core.session_queue_hold(a.id, a.message))) },
    Command { name: "session_queue_let_go", run: Run::Ordered(|core, a| answer(a, |a: Queued| core.session_queue_let_go(a.id, a.message))) },
    Command { name: "session_send_queued", run: Run::Awaited(|core, _, a| awaited(a, move |a: OfSession| async move { core.session_resume_queue(a.id, Auth::default()) })) },
    Command { name: "session_send_now", run: Run::Awaited(|core, _, a| awaited(a, move |a: Queued| async move { core.session_send_now(a.id, a.message, Auth::default()) })) },
    Command { name: "session_message_now", run: Run::Awaited(|core, _, a| awaited(a, move |a: Message| async move { core.session_message_now(a.id, &a.text, &a.attached(), Auth::default()) })) },
    Command { name: "session_tell_now", run: Run::Ordered(|core, a| answer(a, |a: Queued| core.session_tell_now(a.id, a.message))) },
    Command { name: "session_mark_read", run: Run::Ordered(|core, a| answer(a, |a: OfSession| core.session_mark_read(a.id))) },
    // Permission requests and questions.
    Command { name: "session_allow", run: Run::Ordered(|core, a| answer(a, |a: Allow| core.from_device().session_allow(a.id, &a.request_id))) },
    Command { name: "session_deny", run: Run::Ordered(|core, a| answer(a, |a: Deny| core.session_deny(a.id, &a.request_id, &a.reason))) },
    Command { name: "session_answer", run: Run::Ordered(|core, a| answer(a, |a: Answering| core.from_device().session_answer(a.id, &a.request_id, a.answers))) },
    Command { name: "session_command_answer", run: Run::Awaited(|core, _, a| awaited(a, move |a: CommandAnswers| async move { core.session_command_answer(a.id, &a.request_id, a.answers, Auth::default()) })) },
    Command { name: "config_answer", run: Run::Ordered(|core, a| answer(a, |a: ConfigAnswer| core.from_device().config_answer(&a.request_id, a.accepted))) },
    Command { name: "browser_site_answer", run: Run::Awaited(|core, _, a| awaited(a, move |a: SiteAnswer| async move { core.browser_site_answer(a.session_id, &a.request_id, a.choice).await })) },
    // Stopping a turn, and how a session runs.
    Command { name: "session_interrupt", run: Run::Ordered(|core, a| answer(a, |a: OfSession| core.session_interrupt(a.id))) },
    Command { name: "session_configure", run: Run::Ordered(|core, a| answer(a, |a: Configure| core.from_device().session_configure(a.id, &a.how.settings()))) },
    // Starting a session or a task.
    Command { name: "session_new", run: Run::Ordered(|core, a| answer(a, |a: NewSession| core.from_device().session_new(&a.project, &a.task, &a.how.options(a.agent, a.role)))) },
    Command { name: "task_name_for", run: Run::Awaited(|core, _, a| awaited(a, move |a: NameFor| async move { core.task_name_for(&a.project, &a.prompt, a.agent.as_deref(), &a.account.unwrap_or_default()).await })) },
    Command { name: "task_new", run: Run::Awaited(|core, hooks, a| Box::pin(async move { task_new(core, hooks, taken(a)?).await })) },
    Command { name: "task_start", run: Run::Awaited(|core, hooks, a| Box::pin(async move { task_start(core, hooks, taken(a)?).await })) },
    Command { name: "task_setup", run: Run::Awaited(|core, _, a| awaited(a, move |a: OfTask| async move { core.task_setup(&a.project, &a.name, Some(Auth::default()), &hooks::discard).await })) },
    Command { name: "task_setup_stop", run: Run::Awaited(|core, _, a| awaited(a, move |a: OfTask| async move { core.task_setup_stop(&a.project, &a.name).await })) },
    Command { name: "task_start_anyway", run: Run::Awaited(|core, _, a| awaited(a, move |a: OfTask| async move { core.task_start_anyway(&a.project, &a.name, &Auth::default()) })) },
    // Tidying that can be undone: a session's title, pin and snooze, closing and reopening it, and
    // putting a task away and bringing it back.
    Command { name: "session_rename", run: Run::Ordered(|core, a| answer(a, |a: Rename| core.session_rename(a.id, &a.title))) },
    Command { name: "session_pin", run: Run::Ordered(|core, a| answer(a, |a: Pinned| core.session_pin(a.id, a.pinned))) },
    Command { name: "session_snooze", run: Run::Ordered(|core, a| answer(a, |a: Snooze| core.session_snooze(a.id, a.until).map(|_| ()))) },
    Command { name: "session_close", run: Run::Ordered(|core, a| answer(a, |a: Close| core.session_close(a.id, a.with_workers))) },
    Command { name: "session_reopen", run: Run::Ordered(|core, a| answer(a, |a: OfSession| core.session_reopen(a.id))) },
    Command { name: "task_descendants_elsewhere", run: Run::Blocking(|core, a| answer(a, |a: OfTask| core.task_descendants_elsewhere(&a.project, &a.name))) },
    Command { name: "task_done", run: Run::Awaited(|core, hooks, a| Box::pin(async move { task_done(core, hooks, taken(a)?).await })) },
    Command { name: "task_undone", run: Run::Ordered(|core, a| answer(a, |a: OfTask| core.task_undone(&a.project, &a.name))) },
    // Agents' views and MCP apps, each handed out under an id of the server's (`views.rs`), and
    // the rule a page shows them by; an app's tool calls, decided by the agent as its own; and
    // images, shown and pasted.
    Command { name: "view_put", run: Run::Shown(Kind::View, |core, a| answer(a, |a: ViewPut| Ok(core.view_put(a.document)))) },
    Command { name: "view_rule", run: Run::Shown(Kind::Check, |core, a| answer(a, |a: ViewRuleOf| Ok(core.view_rule_elsewhere(&a.found)))) },
    Command { name: "app_put", run: Run::Shown(Kind::App, |core, a| answer(a, |a: AppPut| core.app_put(a.id, &a.tool_use_id, &a.document, &a.csp))) },
    Command { name: "session_app_call", run: Run::Awaited(|core, _, a| awaited(a, move |a: AppCall| async move { core.session_app_call(a.id, &a.tool_use_id, &a.tool, a.arguments).await })) },
    Command { name: "session_image", run: Run::Blocking(|core, a| answer(a, |a: ImageOf| core.session_image(a.id, &a.path))) },
    Command { name: "session_images_keep", run: Run::Blocking(|core, a| answer(a, |a: ImagesPasted| core.session_images_keep(a.id, &a.images))) },
    Command { name: "attachments_root", run: Run::Ordered(|core, a| answer(a, |_: Nothing| Ok(core.attachments_root()))) },
];

/// Every command served only while the user has `remote_shell` on too, by the name the UI
/// calls it: a shell and a Chrome as the user, and the task's emulator.
#[rustfmt::skip]
pub(crate) static SHELL: &[Command] = &[
    // The session's terminal, Claude Code opened in one of the session's own, and an
    // interactive helper's: each opened on the runtime, which the core spawns the terminal's
    // tasks on, and typed into and sized in order.
    Command { name: "terminal_open", run: Run::Awaited(|core, _, a| awaited(a, move |a: TerminalSize| async move { core.terminal_open(a.id, a.cols, a.rows) })) },
    Command { name: "terminal_write", run: Run::Ordered(|core, a| answer(a, |a: Typed| core.terminal_write(a.id, &a.data))) },
    Command { name: "terminal_resize", run: Run::Ordered(|core, a| answer(a, |a: TerminalSize| core.terminal_resize(a.id, a.cols, a.rows))) },
    Command { name: "claude_terminal_open", run: Run::Awaited(|core, _, a| awaited(a, move |a: ClaudeTerminal| async move { core.claude_terminal_open(a.id, &a.command, (a.cols, a.rows)) })) },
    Command { name: "claude_terminal_write", run: Run::Ordered(|core, a| answer(a, |a: Typed| core.claude_terminal_write(a.id, &a.data))) },
    Command { name: "claude_terminal_resize", run: Run::Ordered(|core, a| answer(a, |a: TerminalSize| core.claude_terminal_resize(a.id, a.cols, a.rows))) },
    Command { name: "claude_terminal_close", run: Run::Ordered(|core, a| answer(a, |a: OfSession| { core.claude_terminal_close(a.id); Ok(()) })) },
    Command { name: "helper_terminal_open", run: Run::Awaited(|core, _, a| awaited(a, move |a: TerminalSize| async move { core.helper_terminal_open(a.id, a.cols, a.rows) })) },
    // The task's browser: its tabs shown and driven, the pointer, keys and text in the order
    // they came, an element picked for a session, and those picked.
    Command { name: "browser_setup", run: Run::Blocking(|core, a| answer(a, |_: Nothing| core.browser_setup())) },
    Command { name: "browser_state", run: Run::Blocking(|core, a| answer(a, |a: OfTaskId| core.browser_state(a.task_id))) },
    Command { name: "browser_open", run: Run::Awaited(|core, _, a| awaited(a, move |a: OfTaskId| async move { core.browser_open(a.task_id).await })) },
    Command { name: "browser_stop", run: Run::Awaited(|core, _, a| awaited(a, move |a: OfTaskId| async move { core.browser_stop(a.task_id).await })) },
    Command { name: "browser_show", run: Run::Awaited(|core, _, a| awaited(a, move |a: BrowserShown| async move { core.browser_show(a.task_id, a.tab.as_deref(), a.viewport).await })) },
    Command { name: "browser_hide", run: Run::Awaited(|core, _, a| awaited(a, move |a: OfTaskId| async move { core.browser_hide(a.task_id).await })) },
    Command { name: "browser_mouse", run: Run::Ordered(|core, a| answer(a, |a: Input<MouseInput>| core.browser_mouse(a.task_id, &a.input))) },
    Command { name: "browser_key", run: Run::Ordered(|core, a| answer(a, |a: Input<KeyInput>| core.browser_key(a.task_id, &a.input))) },
    Command { name: "browser_text", run: Run::Ordered(|core, a| answer(a, |a: Pasted| core.browser_text(a.task_id, &a.text))) },
    Command { name: "browser_go", run: Run::Awaited(|core, _, a| awaited(a, move |a: TabGoes| async move { core.browser_go(a.task_id, &a.tab, &a.go).await })) },
    Command { name: "browser_tab_new", run: Run::Awaited(|core, _, a| awaited(a, move |a: NewTab| async move { core.browser_tab_new(a.task_id, a.url.as_deref()).await })) },
    Command { name: "browser_tab_close", run: Run::Awaited(|core, _, a| awaited(a, move |a: OfTab| async move { core.browser_tab_close(a.task_id, &a.tab).await })) },
    Command { name: "browser_dialog", run: Run::Awaited(|core, _, a| awaited(a, move |a: Dialog| async move { core.browser_dialog(a.task_id, &a.tab, a.accept, a.text.as_deref()).await })) },
    Command { name: "browser_console", run: Run::Blocking(|core, a| answer(a, |a: OfTab| core.browser_console(a.task_id, &a.tab))) },
    Command { name: "browser_pick", run: Run::Awaited(|core, _, a| awaited(a, move |a: Pick| async move { core.browser_pick(a.task_id, a.session_id).await })) },
    Command { name: "browser_pick_end", run: Run::Ordered(|core, a| answer(a, |a: OfTaskId| core.browser_pick_end(a.task_id))) },
    Command { name: "session_elements", run: Run::Blocking(|core, a| answer(a, |a: Elements| core.session_elements(a.id, &a.numbers))) },
    // The task's device: its state, started and stopped, and its Android emulator in the
    // Device pane, shown, hidden and driven, fingers, keys and the wheel in the order they came.
    Command { name: "device_state", run: Run::Blocking(|core, a| answer(a, |a: OfPlatform| core.device_state(a.task_id, a.platform))) },
    Command { name: "device_open", run: Run::Awaited(|core, _, a| awaited(a, move |a: OfPlatform| async move { core.device_open(a.task_id, a.platform).await })) },
    Command { name: "device_stop", run: Run::Awaited(|core, _, a| awaited(a, move |a: OfPlatform| async move { core.device_stop(a.task_id, a.platform).await })) },
    Command { name: "device_show", run: Run::Awaited(|core, _, a| awaited(a, move |a: DeviceShown| async move { core.device_show(a.task_id, a.viewport).await })) },
    Command { name: "device_hide", run: Run::Ordered(|core, a| answer(a, |a: OfTaskId| { core.device_hide(a.task_id); Ok(()) })) },
    Command { name: "device_touch", run: Run::Ordered(|core, a| answer(a, |a: Input<DeviceTouch>| core.device_touch(a.task_id, &a.input))) },
    Command { name: "device_key", run: Run::Ordered(|core, a| answer(a, |a: Input<DeviceKey>| core.device_key(a.task_id, &a.input))) },
    Command { name: "device_text", run: Run::Ordered(|core, a| answer(a, |a: Pasted| core.device_text(a.task_id, &a.text))) },
    Command { name: "device_wheel", run: Run::Ordered(|core, a| answer(a, |a: Input<DeviceWheel>| core.device_wheel(a.task_id, &a.input))) },
];

/// Every command `tauri.ts` invokes that is never served to a browser elsewhere, by why. A
/// test holds this list, [`SERVED`] and [`SHELL`] to what `tauri.ts` invokes: none misses one,
/// holds one it does not invoke, or one another holds.
#[rustfmt::skip]
pub(crate) const NOT_SERVED: &[&str] = &[
    // Opens something on the Mac's screen, where nobody may be to see it.
    "builtin_mcp_open", "memory_open", "stylesheet_open", "task_open_editor", "task_open_terminal",
    "task_open_file", "task_open_url", "task_change_open", "session_turn_open", "task_pull_open",
    "cloud_task_open", "view_open", "session_image_open", "open_link", "links_waiting",
    "notify_try",
    "session_window_open", "session_window_forward", "session_window_draft",
    "session_window_dock", "session_show", "session_windows", "dictation_available",
    "dictation_languages", "dictation_start", "dictation_stop", "update_state", "update_check",
    "update_restart",
    // Of the task's browser, even with `remote_shell` on: installing one runs Homebrew on the
    // Mac, and raising its window acts on the Mac's screen.
    "browser_install", "browser_raise",
    // The settings of the tasks' browsers and devices: the sites agents may open, which widen
    // what they may do, and the devices the tasks are given.
    "browser_sites", "browser_site_add", "browser_site_remove", "device_choices",
    // The user's alone, or what widens what agents or devices may do: keys and secrets, sign-ins,
    // the settings, MCP servers, agents' setup, what styles the window, notes, and pairing.
    "api_keys", "set_api_key", "delete_api_key", "project_secrets", "set_project_secret",
    "delete_project_secret", "config_answer_secret", "tracker_sign_ins", "tracker_sign_in_start",
    "tracker_sign_in_finish", "tracker_sign_out", "jira_sites", "set_settings", "mcp_servers",
    "mcp_save", "mcp_remove", "builtin_mcp_servers", "builtin_mcp_check", "builtin_mcp_install",
    "builtin_mcp_turn_on", "builtin_mcp_turn_off", "builtin_mcp_remove_registration",
    "builtin_mcp_restart_sessions", "builtin_mcp_trash_old", "agent_install", "agent_configure",
    "agent_models_refresh", "claude_models_refresh", "agent_default_model", "openrouter_models",
    "stylesheet_save", "stylesheet_accept", "stylesheet_left_out", "custom_layout_save",
    "terminal_config_save", "note", "set_note", "remote_status", "pairing_start",
    "pairing_devices", "pairing_revoke", "phone_status", "phone_pairing_start",
    "phone_pairing_answer", "phone_pairing_end",
    // Cannot be undone: a session's conversation, and a task's worktree and what is not committed
    // in it, are gone for good.
    "session_delete", "task_remove",
    // Beside a task's changes: what would hand out whole files of the worktree, for their
    // pictures and previews, and who wrote a line, which is no part of reading the changes. Each
    // gets a decision of its own if it is missed.
    "task_change_version", "session_turn_version", "session_worktree_image", "task_line_authors",
    // Not offered yet: repositories, tasks and sessions beyond reading, answering and tidying,
    // browsing a worktree's files, git and pull requests, reviews, issues, schedules and
    // watches, actions, the cloud, and the rest.
    "usage", "cleanup", "cleanup_clean", "cleanup_run", "costs", "analytics", "snapshots",
    "snapshot_save", "snapshot_remove", "actions", "action_save", "action_move", "action_remove",
    "action_run", "action_run_stop", "action_run_output", "template_save", "template_move",
    "template_remove", "schedules", "schedule_add", "schedule_edit", "schedule_pause",
    "schedule_remove", "schedule_run_now", "watches", "watch_add", "watch_edit", "watch_pause",
    "watch_remove", "project_add", "group_add", "project_remove", "project_move", "task_move",
    "session_move", "cloud_task_move", "project_pin", "project_mute", "task_pin",
    "task_highlight", "session_highlight", "cloud_delegate", "cloud_delegate_conversation",
    "cloud_tasks", "cloud_task_forget", "cloud_task_diff", "cloud_task_apply", "stack_start",
    "stack_stop", "stack_log", "skills", "skill_body", "skill_save", "skill_remove",
    "skill_share", "environment_save", "environment_remove", "environment_set_default",
    "account_add", "account_remove", "account_set_default", "task_unpublished",
    "task_pull_message", "task_commit_message", "task_commit", "task_push", "task_hook_runs",
    "task_hook_stop", "task_switch",
    "task_pull_draft", "task_pull_create", "task_pull", "task_pull_link_siblings",
    "task_pull_failure", "task_pull_check_summaries", "task_pull_fixes", "task_pull_resume",
    "project_issues", "project_issue", "task_issue", "project_issue_source",
    "project_issue_source_set", "memories", "memory", "project_review_list",
    "project_review_pull", "project_review_head", "project_review_send", "project_review_reply",
    "project_review_viewed", "project_review_work", "project_review_guide",
    "project_review_guide_write", "project_merge_rules", "task_pull_merge",
    "task_pull_auto_merge_off", "task_pull_reviewers", "task_pull_ask_review",
    "session_rewind_check", "session_rewind", "session_files_put_back", "task_files", "task_file",
    "branch_example", "notify_sounds", "session_fork", "session_fork_into", "outside_sessions",
    "session_take_in",
    "session_side_question", "session_side_keep", "session_side_stop", "project_github_items",
    "project_github_read", "session_export", "task_background", "session_stop_background",
    "session_send_to_background", "session_background_output", "session_set_agent",
    "session_usage_refresh", "session_remote_control", "session_continue_at_reset",
    "session_continue_cancel", "session_go_on", "session_set_parent", "session_set_role",
    "session_mark",
];
