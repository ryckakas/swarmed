//! Interactive helpers: a session another session's agent starts (`spawn_session` with
//! `interactive`) that runs Claude Code with its own screen rather than headless, for one job
//! that needs a tool Claude Code offers only there. They were made for `Artifact`, which reads
//! and publishes claude.ai artifacts by their link. Swarmed now turns that on in headless runs
//! (`CLAUDE_CODE_ARTIFACT`, `agent/claude.rs`), and a Claude Code session is told to use it
//! first: a helper is the way left where its account or version does not offer it headless,
//! and for any other tool offered only with Claude Code's own screen.
//!
//! Headless stays the way every other session runs: the transcript, messages in the middle of a
//! turn and the supervision of permission requests rest on flags that work only with `-p`. A
//! helper gives Swarmed a screen instead of events, so it is kept to what needs it.
//!
//! - **How it runs.** Claude Code starts in its session's terminal for Claude Code
//!   (`terminal.rs`, where `/vim` and the like open), in the task's worktree, on the user's own
//!   sign-in or its session's account's (`accounts.rs`), with what a headless start of the
//!   session would get (`Core::spec_for`): its MCP
//!   servers in a file only the user can read, Swarmed's guidance with a paragraph of its own,
//!   the supervision as its permission mode, the model and effort. Its prompt is its first
//!   message. Only a process that stays ([`Core::set_stays`]) and has a window
//!   ([`Core::arrive`]) starts one, since the helper ends with it and its terminal is shown
//!   there: not a command, and not `swarmed serve`. The run is claimed as an agent's is
//!   (`elsewhere.rs`), so no other Swarmed closes it from under this one.
//! - **Its conversation is its session's.** Claude Code keeps a transcript of it in the
//!   worktree's folder, as of any conversation there. It is started on an id Swarmed chooses
//!   (`--session-id`), which its session holds as its agent's own (`agent_session_id`), so that
//!   the transcript is never offered as a conversation started outside Swarmed (`outside.rs`):
//!   that would make what only the user sees a session's events. One a `/clear` in it starts
//!   has an id Swarmed never learns, and is offered once something answered in it.
//! - **What the user sees.** Its view is its live terminal, where the user watches it and
//!   answers its permission prompts and questions. Once it has ended, the terminal stays with
//!   its last screen until the session is closed.
//! - **How its work stands.** Claude Code's own hooks, given to it with `--settings`, run
//!   Swarmed's tool server ([`HOOK_ENV`]), which tells the core which hook ran and nothing else
//!   of what the hook was handed. What a hook is called and what it says are Claude Code's
//!   shapes, read in `agent/claude.rs` alone (`AgentBackend::helper_heard`); this module keeps
//!   what follows from them. From them the session is working, waiting for the user (a
//!   permission prompt, a question, a plan to approve) or idle once its turn ended, as any
//!   session is, and the sidebar and notices follow ([`AgentEvent::HelperState`]). A helper
//!   that says nothing at all for a while after it started is taken to wait too: hooks run only
//!   once the user has said whether to trust the folder. Its transcript file is never read: it
//!   is Claude Code's own, and the hooks say what is needed through a documented interface.
//! - **What its parent gets.** Only what the helper sends with `send_message`. Nothing of its
//!   screen reaches an agent, as with Claude Code's screens: a screen can show a balance or
//!   card digits. A helper that has never reported to its parent and whose turn ends, whose
//!   Claude Code ends, or that the user closes, is reported to its parent by Swarmed, so that it
//!   does not wait for good. Messages to a helper are refused: what is typed into its terminal
//!   is the user's, and a message typed there could answer a prompt the user was asked.
//! - **Kept for now.** With `Artifact` headless, a helper is rarely needed for it; it stays for
//!   where that is not offered, and for whatever else is interactive-only.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;
use tokio::sync::oneshot;

use crate::agent::{AgentEvent, Auth, HelperHeard};
use crate::error::{Error, Result};
use crate::peers::{PeerSpawn, started_by};
use crate::sessions::ClosedBy;
use crate::store::Store;
use crate::terminal::{Held, TerminalOpened, as_the_users, size};
use crate::toolserver::{HOOK_ENV, SESSION_ENV, SOCKET_ENV, TOOL_SERVER_ARG};
use crate::{Core, elsewhere, lock};

/// A new id for a conversation, as Claude Code takes one (`--session-id`): a random UUID of
/// version 4. Only told apart from every other, never kept secret.
fn fresh_conversation_id() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let half = |salt: u8| RandomState::new().hash_one((now, std::process::id(), salt));
    let bits = (u128::from(half(0)) << 64) | u128::from(half(1));
    // The version, 4, and the variant, `10`, in their places.
    let bits = (bits & !(0xF << 76)) | (0x4 << 76);
    let bits = (bits & !(0x3 << 62)) | (0x2 << 62);
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        bits >> 96,
        (bits >> 80) & 0xFFFF,
        (bits >> 64) & 0xFFFF,
        (bits >> 48) & 0xFFFF,
        bits & 0xFFFF_FFFF_FFFF
    )
}

/// How long a helper may say nothing after it started before it counts as waiting for the
/// user: Claude Code runs its first hook within a second, unless it asks whether to trust the
/// folder, or to sign in, first.
const QUIET_START: Duration = Duration::from_secs(5);

/// The size a helper's terminal starts at, until a front end shows it and says its own.
const FIRST_SIZE: (u16, u16) = (120, 40);

/// The interactive helpers this process runs, by session.
#[derive(Debug, Default)]
pub(crate) struct Helpers {
    runs: Mutex<HashMap<i64, HelperRun>>,
}

/// How a helper's work stands, as its hooks have said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Working,
    Waiting,
    Idle,
}

/// One run of a helper: its terminal's run, whom it works for, and what has been heard.
#[derive(Debug)]
struct HelperRun {
    /// The run of its terminal (`Terminals::start`).
    run: u64,
    /// The session it works for, which it reports to.
    parent: i64,
    state: State,
    /// Whether any hook has run yet.
    heard: bool,
    /// Whether it has sent its parent a message: once it has, its parent has what it needs.
    reported: bool,
    /// Who is closing its session, once it is being closed.
    closing: Option<ClosedBy>,
}

/// What follows from a hook: what to record, and whether to tell the parent that a turn ended
/// without a report.
#[derive(Debug, PartialEq)]
struct Step {
    event: Option<AgentEvent>,
    tell: bool,
}

impl HelperRun {
    /// Takes in what a hook said, and says what follows.
    fn hear(&mut self, heard: HelperHeard) -> Step {
        self.heard = true;
        let before = self.state;
        self.state = match (heard, before) {
            (HelperHeard::Waits, _) => State::Waiting,
            (HelperHeard::TurnEnded, _) => State::Idle,
            (HelperHeard::TurnBegan, _)
            | (HelperHeard::Works | HelperHeard::Started, State::Waiting) => State::Working,
            (HelperHeard::Works | HelperHeard::Started, state) => state,
        };
        let event = match self.state {
            _ if self.state == before => None,
            State::Working => Some(AgentEvent::HelperState { waiting: false }),
            State::Waiting => Some(AgentEvent::HelperState { waiting: true }),
            State::Idle => Some(AgentEvent::TurnDone {
                is_error: false,
                result: None,
                cost_usd: None,
                duration_ms: None,
                tokens: None,
            }),
        };
        let tell = self.state == State::Idle && before != State::Idle && !self.reported;
        Step { event, tell }
    }

    /// Takes it to wait for the user if no hook has run since it started and it still counts
    /// as working, which is Claude Code asking whether to trust the folder, or to sign in,
    /// before any hook runs. Whether it did.
    fn quiet(&mut self) -> bool {
        if self.heard || self.state != State::Working {
            return false;
        }
        self.state = State::Waiting;
        true
    }

    /// What its parent is told once it has ended without having reported, if anything:
    /// `code` is its exit code, if it ended by itself. Only for one that ended by itself or that
    /// the user closed alone: nothing for one closed along with its parent, by its parent or
    /// as its task was put away, nor for one told already when its turn ended that has said
    /// nothing since.
    fn last_word(&self, code: Option<i32>) -> Option<String> {
        if self.reported || self.state == State::Idle {
            return None;
        }
        match self.closing {
            None => {
                let how = code.map_or_else(String::new, |code| format!(" with exit code {code}"));
                Some(format!(
                    "{SWARMED_SAYS} Its Claude Code ended{how} before it reported to you. \
                     {NOTHING_SEEN} Close it with close_session once you have what you need."
                ))
            }
            Some(ClosedBy::User) => Some(format!(
                "{SWARMED_SAYS} The user closed it before it reported to you. {NOTHING_SEEN}"
            )),
            Some(_) => None,
        }
    }
}

/// How what Swarmed tells a parent about its helper begins, so that it is not taken for the
/// helper's own report.
const SWARMED_SAYS: &str =
    "(Said by Swarmed, not by this interactive helper, which has not reported to you.)";

/// What a parent is reminded of when its helper stops without a report.
const NOTHING_SEEN: &str = "What it did shows only in its terminal, which no agent is shown: \
     ask the user how it went.";

/// What a parent is told when its helper's turn ends without a report.
fn turn_ended() -> String {
    format!(
        "{SWARMED_SAYS} Its turn ended without a message to you, and it waits in its terminal \
         for the user. {NOTHING_SEEN} Close it with close_session once you have what you need."
    )
}

/// What an interactive helper is told of itself, on top of Swarmed's guidance: `parent` is the
/// session it works for.
fn helper_section(parent: i64) -> String {
    format!(
        "# You are an interactive helper

Session {parent} started you for a job that needs a tool only interactive Claude Code has, \
such as `Artifact`. You run with your own screen, in a terminal of yours that the user \
watches: they answer your permission prompts and questions there. Session {parent} sees \
nothing of your screen. When the job is done, or if you cannot do it, send your result to \
session {parent} with the `send_message` tool: what you found or did, and the paths of any \
files you saved. That message is all it gets of your work. Then stop: the user may ask you for \
more in your terminal, or close you."
    )
}

/// What a session whose agent has its tools for claude.ai artifacts turned on is told on top
/// of what its backend says of them (`AgentBackend::artifact_guidance`), where it can start an
/// interactive helper: the way left when it has no such tools after all.
const ARTIFACTS_WITHOUT_THE_TOOL: &str = " If you have no `Artifact` tool, say so in your first \
reply and offer an interactive helper instead: `spawn_session` with `interactive`, whose prompt \
says what to read or publish, and where in the worktree to save a copy. It runs Claude Code \
with its own screen, which offers `Artifact`, in a terminal the user watches and answers, and \
reports back to you with what it did.";

/// A word for a POSIX shell that reads back as `word` and nothing else.
fn shell_word(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// The command each of a helper's hooks runs: Swarmed's tool server, told it is a hook and
/// which session's, and where the core listens. Each value is one quoted word, never read as
/// anything else; none goes into the helper's environment, where its commands would find the
/// core's address.
fn hook_command(executable: &str, session: i64, socket: &str) -> String {
    format!(
        "{HOOK_ENV}=1 {SESSION_ENV}={session} {SOCKET_ENV}={} {} {TOOL_SERVER_ARG}",
        shell_word(socket),
        shell_word(executable),
    )
}

/// A refusal of a helper, said so the agent that asked can tell the user why.
fn refused(reason: &str) -> Error {
    Error::Peers(reason.to_string())
}

impl Core {
    /// Starts an interactive helper beside session `from`, in the same task and worktree, on
    /// the same agent, given the prompt `asked` holds, and says so in words for the agent that
    /// asked. As [`Core::peer_spawn_asked`] starts a session, but with no role, and with Claude
    /// Code's own screen in the session's terminal instead of a headless agent (see the module).
    ///
    /// Refused for an agent with no such mode, in a process that does not stay, and as a
    /// spawn is refused: for a session another session's agent started, and while as many
    /// sessions work for `from` as the settings allow. If the helper cannot be started, the
    /// session made for it is deleted again. With `beside`, front ends are asked to show it
    /// beside `from` once it started (`put_beside`).
    pub(crate) fn helper_spawn_said(
        self: &Arc<Self>,
        from: i64,
        asked: PeerSpawn<'_>,
    ) -> Result<String> {
        let parent = self.session(from)?;
        if asked.role.is_some() {
            return Err(refused(
                "an interactive helper has no role; leave `role` out",
            ));
        }
        if asked.skill.is_some() {
            return Err(refused(
                "an interactive helper is started on a prompt alone; leave `skill` out",
            ));
        }
        // Its Claude Code runs a prompt that begins with a call as well.
        self.skill_to_start(&parent, None, asked.prompt)?;
        let backend = self.agents_now().backend(&parent.agent)?;
        if !backend.offers_helpers() {
            return Err(refused(
                "your agent has no interactive mode Swarmed can run a helper in; only Claude \
                 Code sessions can start interactive helpers",
            ));
        }
        if !self.shows_helpers() {
            return Err(refused(
                "interactive helpers are started only by Swarmed's window, which shows their \
                 terminal; this Swarmed has no window",
            ));
        }
        let child = self.spawn_beside(&parent, asked)?;
        let started = self.helper_start(child.id, from, asked.prompt);
        if let Err(error) = started {
            self.session_delete(child.id).ok();
            return Err(error);
        }
        if child.title.is_empty() {
            self.name_later(child.id, asked.prompt);
        }
        self.put_beside(from, child.id, asked.beside);
        let child = self.session(child.id)?;
        let runs_on = self.started_said(&child, asked.model)?;
        Ok(format!(
            "Started interactive helper {}, {runs_on}: Claude Code in a terminal of its own, which \
             the user sees and answers in Swarmed's window. It may first ask them whether to \
             trust the folder. It takes no messages, and reports back to you with a message \
             when it is done; if it stops without one, Swarmed tells you. Nothing of its screen \
             is shown to you.",
            child.id
        ))
    }

    /// Starts the Claude Code of helper `id`, which works for `parent`, on `prompt`, and
    /// follows it until it ends.
    fn helper_start(self: &Arc<Self>, id: i64, parent: i64, prompt: &str) -> Result<()> {
        let session = self.session(id)?;
        let task = self.task_of(&session)?;
        let worktree = task.worktree_path.clone();
        let backend = self.agents_now().backend(&session.agent)?;
        let spool = self.paths.view_spool(id);
        let (mut spec, _) = self.spec_for(session, task, &spool, Auth::Subscription)?;
        // Its transcript is this session's, never a conversation started outside Swarmed: held
        // before it starts, and gone with the session if it does not.
        let conversation = fresh_conversation_id();
        self.store()
            .session_set_agent_session_id(id, &conversation)?;
        spec.new_conversation = Some(conversation);
        let executable = self
            .tool_server
            .as_ref()
            .ok_or_else(|| refused("no tool server"))?;
        let socket = lock(&self.session_tools)
            .as_ref()
            .map(|tools| tools.socket.to_string_lossy().into_owned())
            .ok_or_else(|| refused("Swarmed does not answer session tools here"))?;
        let hook = hook_command(&executable.to_string_lossy(), id, &socket);
        let message = started_by(prompt, parent);
        let launch = backend
            .helper(&spec, &message, &hook)
            .ok_or_else(|| refused("your agent has no interactive mode Swarmed can run"))??;
        elsewhere::claim_run(&self.live, &self.paths, id)?;
        // As the starting agent's words, never a command of the user's.
        let said = AgentEvent::UserMessage {
            text: message,
            remote: false,
            outside: false,
            at_reset: false,
            after_error: false,
            from_session: Some(parent),
            scheduled: None,
            watched: None,
            pull_fix: None,
        };
        let command = pty_process::Command::new(&launch.program)
            .args(&launch.args)
            .envs(launch.env);
        let at = (worktree.as_path(), size(FIRST_SIZE.0, FIRST_SIZE.1));
        let held: Held = launch.held;
        let command = as_the_users(command, spec.auth.config_dir());
        let history = self.terminal_history();
        let started = self
            .claude_terminals
            .start(id, at, (command, held), history);
        let (run, ended) = match started {
            Ok(started) => started,
            Err(error) => {
                self.helper_let_go(id);
                return Err(error);
            }
        };
        lock(&self.helpers.runs).insert(
            id,
            HelperRun {
                run,
                parent,
                state: State::Working,
                heard: false,
                reported: false,
                closing: None,
            },
        );
        self.live.note(&self.store, id, said)?;
        let home = Arc::downgrade(self);
        drop(tokio::spawn(follow(Weak::clone(&home), (id, run), ended)));
        drop(tokio::spawn(quiet_start(home, (id, run))));
        Ok(())
    }

    /// Takes in one of helper `from`'s hooks, as its tool server reports it (`arguments`, which
    /// its agent's backend reads: `AgentBackend::helper_heard`). Refused for a session that is
    /// no helper this process runs.
    pub(crate) fn helper_heard(&self, from: i64, arguments: &Value) -> Result<String> {
        let agent = self.session(from)?.agent;
        let said = self.agents_now().backend(&agent)?.helper_heard(arguments);
        let mut runs = lock(&self.helpers.runs);
        let run = runs
            .get_mut(&from)
            .ok_or_else(|| refused("only an interactive helper's hooks are heard"))?;
        let Some(said) = said else {
            return Ok(String::new());
        };
        let step = run.hear(said);
        let parent = run.parent;
        drop(runs);
        if let Some(event) = step.event {
            self.live.note(&self.store, from, event)?;
        }
        if step.tell {
            // A parent that is closed, or gone, hears nothing; the helper waits for the user.
            self.peer_message(from, parent, &turn_ended()).ok();
        }
        Ok(String::new())
    }

    /// Notes that session `from` left session `to` a message, which for a helper writing to the
    /// session it works for is its report.
    pub(crate) fn helper_reported(&self, from: i64, to: i64) {
        let mut runs = lock(&self.helpers.runs);
        if let Some(run) = runs.get_mut(&from).filter(|run| run.parent == to) {
            run.reported = true;
        }
    }

    /// Notes that helper `id`'s session is being closed, by `by`, before its terminal is: its
    /// parent hears of it only if it waits for a report and is not the one closing it.
    pub(crate) fn helper_closing(&self, id: i64, by: Option<ClosedBy>) {
        if let Some(run) = lock(&self.helpers.runs).get_mut(&id) {
            // Closed by nobody known is only ever a session closed again as it was.
            run.closing = Some(by.unwrap_or(ClosedBy::User));
        }
    }

    /// Records that run `run` of helper `id` has ended, with `code` if it ended by itself,
    /// lets go of the claim on it, and tells its parent if it is still owed a report.
    fn helper_ended(&self, (id, run): (i64, u64), code: Option<i32>) {
        let mut runs = lock(&self.helpers.runs);
        // Another run's entry is left alone, not taken out and dropped.
        if runs.get(&id).is_none_or(|held| held.run != run) {
            return;
        }
        let Some(ended) = runs.remove(&id) else {
            return;
        };
        drop(runs);
        self.helper_let_go(id);
        // Gone with its session, there is nothing to record it in.
        if self.session(id).is_err() {
            return;
        }
        let exited = AgentEvent::Exited {
            code,
            stderr: String::new(),
        };
        self.live.note(&self.store, id, exited).ok();
        if let Some(word) = ended.last_word(code) {
            self.peer_message(id, ended.parent, &word).ok();
        }
    }

    /// Takes helper `id` to wait for the user if run `run` of it has said nothing since it
    /// started: it asks whether to trust the folder, or to sign in, before any hook runs.
    fn helper_quiet(&self, (id, run): (i64, u64)) {
        let mut runs = lock(&self.helpers.runs);
        let helper = runs.get_mut(&id).filter(|helper| helper.run == run);
        let quiet = helper.is_some_and(HelperRun::quiet);
        drop(runs);
        if quiet {
            let waits = AgentEvent::HelperState { waiting: true };
            self.live.note(&self.store, id, waits).ok();
        }
    }

    /// Forgets helper `id`'s run before what is about to end it, deleting its session or
    /// removing its task, so that its end records nothing and tells nobody: its parent's agent
    /// must not be started by it, least of all in a worktree that is going.
    pub(crate) fn helper_forget(&self, id: i64) {
        if lock(&self.helpers.runs).remove(&id).is_some() {
            self.helper_let_go(id);
        }
    }

    /// Records the end of every open interactive helper whose Claude Code went with the
    /// Swarmed that ran it, which never heard it end: one no Swarmed runs, of `running` and
    /// this one, with no end recorded. Its view then says it ended. The session it works for is
    /// not told: its own agent went with that Swarmed too, and telling it would start it by
    /// itself.
    pub(crate) fn helpers_settle(&self, running: &[i64]) -> Result<()> {
        let gone = self.store().helpers_gone_unrecorded()?;
        for id in gone.into_iter().filter(|id| !running.contains(id)) {
            let exited = AgentEvent::Exited {
                code: None,
                stderr: String::new(),
            };
            self.live.note(&self.store, id, exited)?;
        }
        Ok(())
    }

    /// Lets go of the claim on helper `id`'s run, which said this process runs it.
    fn helper_let_go(&self, id: i64) {
        elsewhere::let_go_run(&mut lock(&self.live.runs_held), id);
    }

    /// The terminal of interactive helper `session_id`, for a front end to show and type into
    /// with [`Core::claude_terminal_write`] and [`Core::claude_terminal_resize`]: what it printed
    /// so far, told its size, or as it was when it ended. One that no longer runs here, since
    /// Swarmed started again, is ended with nothing to show. Refused for a session that is no
    /// helper, and for one another Swarmed runs, whose window shows it.
    pub fn helper_terminal_open(
        &self,
        session_id: i64,
        cols: u16,
        rows: u16,
    ) -> Result<TerminalOpened> {
        let session = self.session(session_id)?;
        if !session.interactive {
            return Err(refused("that session is no interactive helper"));
        }
        match self.claude_terminals.attach(session_id, size(cols, rows)) {
            Err(Error::TerminalNotOpen(_)) if self.runs_elsewhere(session_id) => {
                Err(Error::RunsElsewhere(session_id))
            }
            Err(Error::TerminalNotOpen(_)) => Ok(TerminalOpened {
                ended: true,
                ..TerminalOpened::default()
            }),
            opened => opened,
        }
    }

    /// Whether this process starts interactive helpers: one that stays and has a window, which
    /// shows their terminal, and names the executable their hooks and tools are served by. A
    /// command ends with its turn, and `swarmed serve` has no window to show a terminal in.
    fn shows_helpers(&self) -> bool {
        self.stays && self.live.window.load(Ordering::Relaxed) && self.tool_server.is_some()
    }

    /// What a session on `agent` is told of interactive helpers and the tools they stand in
    /// for: being one, when it works for `helper_of`; else, where its agent's tools for claude.ai
    /// artifacts are on (`wanted` is `Settings::claude_artifacts`), what its backend says of them
    /// (`AgentBackend::artifact_guidance`), and a helper for where it has none after all, if its
    /// agent offers helpers and one can be started here. Nothing where those tools are off.
    pub(crate) fn helpers_guidance(
        &self,
        agent: &str,
        helper_of: Option<i64>,
        wanted: bool,
    ) -> Option<String> {
        if let Some(parent) = helper_of {
            return Some(helper_section(parent));
        }
        let backend = self.agents_now().backend(agent).ok()?;
        let artifacts = backend.artifact_guidance(wanted)?;
        // A Swarmed with no window starts no helper (`helper_spawn_said`).
        let fallback = backend.offers_helpers() && self.shows_helpers();
        let fallback = if fallback {
            ARTIFACTS_WITHOUT_THE_TOOL
        } else {
            ""
        };
        Some(format!("{artifacts}{fallback}"))
    }
}

impl Store {
    /// The open interactive helpers with no end recorded.
    fn helpers_gone_unrecorded(&self) -> Result<Vec<i64>> {
        // The event's type is the first thing in its JSON, which keeps the prefix match.
        let mut statement = self.conn.prepare(
            "SELECT s.id FROM sessions s
             WHERE s.interactive = 1 AND s.closed_at IS NULL
               AND NOT EXISTS (
                   SELECT 1 FROM session_events e
                   WHERE e.session_id = s.id AND e.event LIKE '{\"type\":\"exited\"%'
               )",
        )?;
        let ids = statement.query_map([], |row| row.get::<_, i64>(0))?;
        Ok(ids.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}

/// Waits for run `run` of helper `id` to end, and has the core take that in, if it is still
/// there.
async fn follow(home: Weak<Core>, (id, run): (i64, u64), ended: oneshot::Receiver<Option<i32>>) {
    let code = ended.await.ok().flatten();
    if let Some(core) = home.upgrade() {
        core.helper_ended((id, run), code);
    }
}

/// Takes run `run` of helper `id` to wait for the user if it is quiet a while after it started.
async fn quiet_start(home: Weak<Core>, (id, run): (i64, u64)) {
    tokio::time::sleep(QUIET_START).await;
    if let Some(core) = home.upgrade() {
        core.helper_quiet((id, run));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running(parent: i64) -> HelperRun {
        HelperRun {
            run: 1,
            parent,
            state: State::Working,
            heard: false,
            reported: false,
            closing: None,
        }
    }

    fn waits(waiting: bool) -> AgentEvent {
        AgentEvent::HelperState { waiting }
    }

    #[test]
    fn a_conversation_id_is_a_new_version_4_uuid_each_time() {
        let id = fresh_conversation_id();
        let groups: Vec<usize> = id.split('-').map(str::len).collect();
        assert_eq!(groups, [8, 4, 4, 4, 12], "{id}");
        assert!(
            id.chars().all(|c| c == '-' || c.is_ascii_hexdigit()),
            "{id}"
        );
        let version = id.chars().nth(14);
        let variant = id.chars().nth(19);
        assert_eq!(version, Some('4'), "{id}");
        assert!(matches!(variant, Some('8' | '9' | 'a' | 'b')), "{id}");
        assert_ne!(fresh_conversation_id(), id);
    }

    #[test]
    fn a_turn_that_ends_without_a_report_is_told_once_and_one_after_a_report_never() {
        let mut helper = running(5);
        let started = helper.hear(HelperHeard::Started);
        assert_eq!(
            started,
            Step {
                event: None,
                tell: false
            }
        );
        assert_eq!(helper.hear(HelperHeard::Waits).event, Some(waits(true)));
        // Said twice, as a prompt runs both `PermissionRequest` and a notification.
        assert_eq!(helper.hear(HelperHeard::Waits).event, None);
        assert_eq!(helper.hear(HelperHeard::Works).event, Some(waits(false)));
        let ended = helper.hear(HelperHeard::TurnEnded);
        assert!(matches!(
            ended.event,
            Some(AgentEvent::TurnDone {
                is_error: false,
                ..
            })
        ));
        assert!(ended.tell);
        // A minute at the prompt says it again, and nothing follows.
        assert_eq!(
            helper.hear(HelperHeard::TurnEnded),
            Step {
                event: None,
                tell: false
            }
        );
        // The user asks for more, and it reports this time.
        assert_eq!(
            helper.hear(HelperHeard::TurnBegan).event,
            Some(waits(false))
        );
        helper.reported = true;
        assert!(!helper.hear(HelperHeard::TurnEnded).tell);
        helper.hear(HelperHeard::TurnBegan);
        assert!(
            !helper.hear(HelperHeard::TurnEnded).tell,
            "its parent has its report"
        );
    }

    #[test]
    fn a_helper_that_says_nothing_after_it_started_waits_and_only_then() {
        let mut helper = running(5);
        assert!(helper.quiet());
        assert_eq!(helper.state, State::Waiting);
        assert!(!helper.quiet(), "said once");
        // One whose hooks were heard, or whose turn ended, is not waiting for the folder.
        let mut started = running(5);
        started.hear(HelperHeard::Started);
        assert!(!started.quiet());
        assert_eq!(started.state, State::Working);
        let mut done = running(5);
        done.state = State::Idle;
        assert!(!done.quiet());
        assert_eq!(done.state, State::Idle);
    }

    #[test]
    fn a_helper_that_waited_through_a_quiet_start_works_once_claude_code_has_started() {
        let mut helper = running(5);
        helper.state = State::Waiting;
        assert_eq!(helper.hear(HelperHeard::Started).event, Some(waits(false)));
        assert_eq!(helper.state, State::Working);
    }

    #[test]
    fn an_end_is_told_to_a_parent_still_owed_a_report_and_only_then() {
        let mut helper = running(5);
        let word = helper.last_word(Some(1)).expect("told");
        assert!(word.contains("ended with exit code 1"), "{word}");
        assert!(word.starts_with(SWARMED_SAYS));
        // Told when its turn ended, an end after says nothing new.
        helper.state = State::Idle;
        assert_eq!(helper.last_word(Some(0)), None);
        helper.state = State::Waiting;
        helper.closing = Some(ClosedBy::User);
        let closed = helper.last_word(None).expect("told");
        assert!(closed.contains("The user closed it"), "{closed}");
        helper.closing = Some(ClosedBy::Session { session: 5 });
        assert_eq!(helper.last_word(None), None, "its parent closed it");
        helper.closing = Some(ClosedBy::With { session: 5 });
        assert_eq!(helper.last_word(None), None, "closed along with its parent");
        helper.closing = Some(ClosedBy::PutAway { task: 2 });
        assert_eq!(helper.last_word(None), None, "its task was put away");
        helper.closing = None;
        helper.reported = true;
        assert_eq!(helper.last_word(Some(1)), None);
    }

    #[test]
    fn a_hook_command_takes_each_value_as_one_word() {
        let command = hook_command("/Apps/Swarmed it's.app/swarmed", 12, "/tmp/s x/tools.sock");
        assert_eq!(
            command,
            "SWARMED_HOOK=1 SWARMED_SESSION=12 SWARMED_SOCKET='/tmp/s x/tools.sock' \
             '/Apps/Swarmed it'\\''s.app/swarmed' tool-server"
        );
    }
}
