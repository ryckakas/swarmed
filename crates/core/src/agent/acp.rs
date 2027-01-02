//! Drives any agent that speaks the Agent Client Protocol (ACP) over stdio.
//!
//! ACP is JSON-RPC 2.0, one message per line: <https://agentclientprotocol.com>. Only the part
//! of protocol version 1 a session needs is implemented here, and, as with the Claude backend,
//! parsing is loose: unknown updates are skipped and missing fields fall back to defaults.
//!
//! The agent keeps its own credentials and configuration. Swarmed passes it a working
//! directory and, optionally, a model and extra environment variables.
//!
//! Once a conversation is open its mode is matched to the session's supervision, then its
//! model is set, and only then its effort and fast mode, from the options the agent lists in
//! its answer for that model: Cursor's differ from model to model. Messages wait until that
//! is done, and the same follows every later change of model, but never longer than
//! [`HOLD_LIMIT`].
//!
//! Cursor keeps the model last set, and for each model the effort and fast mode last set, in
//! its own configuration, for all its sessions and for the user's own runs of it (tried with
//! Cursor 2026.11.22). So Swarmed sets the model at every start, and turns fast off for a
//! session that does not ask for it, where it stands on. The effort a session leaves to the
//! agent is left as Cursor last had it for that model, and `Applied` says which that is.
//!
//! Cursor presents the plan it makes in its plan mode by a request of its own,
//! `cursor/create_plan`, which is shown and asked about as Claude Code's plan is, so that the
//! core and front ends treat it alike (`on_plan`). Each such request has a row with its whole plan
//! above it: that of the call it names, or one of Swarmed's own where it names none, or one that
//! has a row already (`present_plan`). Once approved, Cursor ends its turn without carrying the
//! plan out, which its own app starts a turn for: here it is told to, in the same turn
//! (`carry_out_plan`).
//!
//! That plan is the only call named here by a name the core and front ends act on ([`ACTED_ON`]).
//! Any other, but one that starts a sub-agent, goes by the agent's own words for it, its title,
//! name or kind: the first that is not such a name (`said`).
//!
//! What the agent thinks (`agent_thought_chunk`) is passed on whole as `Thinking`, as its reply
//! is as `Text`: each is passed on when the other starts, so that they keep their order. A
//! sub-agent's thoughts are not followed.
//!
//! Permission requests can refer to details sent in earlier tool messages. Those details are
//! kept by tool call id within each ACP session. A request goes by an id of Swarmed's own
//! ([`asking_stem`]), which a decision names, and its answer carries the agent's JSON-RPC id.
//!
//! For taking in a conversation started outside Swarmed, the agent is asked for the
//! conversations it keeps of some folders (`listed.rs`), and an earlier conversation can be
//! opened only to record what the agent replays of it as it loads it (`replay.rs`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio::process::{ChildStdin, Command};
use tokio::sync::mpsc;

use self::children::Children;
use self::printed::Printed;
use self::replay::Recording;
use self::shells::Shells;
use self::spend::Spend;
use super::process::AgentProcess;
use super::{
    ACTED_ON, AgentBackend, AgentCommand, AgentEvent, AgentHandle, Effort, InAuto, Listing,
    McpServerInfo, PLAN_TOOL, Replay, SessionSpec, Supervision, Tokens,
};
use crate::agent_models::{ANSWER_TIMEOUT, in_time, models_in};
use crate::error::{Error, Result};
use crate::mcp::{McpServer, McpTransport};
use crate::returned::Taking;
use crate::secrets::SecretEnv;

mod children;
mod listed;
mod printed;
mod replay;
mod shells;
mod spend;
mod usage;

/// JSON-RPC's code for a method the receiver does not implement.
const METHOD_NOT_FOUND: i64 = -32601;
/// ACP's code for a request the agent refuses until it is signed in.
const AUTH_REQUIRED: i64 = -32000;
/// The notification OpenCode tells a client that asked for it about a sub-agent with.
const CHILD_UPDATE: &str = "opencode/session/child_update";
/// The notification Grok Build tells of its session with beside the protocol's own updates:
/// how the commands it left running stand, that a sub-agent was spawned or finished, and that
/// a turn is over (`on_notice`).
const SESSION_NOTICE: &str = "_x.ai/session_notification";
/// The request Cursor presents the plan it made with, and waits on until it is approved or
/// turned down (`on_plan`).
const CREATE_PLAN: &str = "cursor/create_plan";
/// What Cursor names its call that makes a plan, among that call's arguments.
const PLAN_CALL: &str = "createPlan";
/// The variable an agent's entry turns Grok Build's own reviewer off with ([`OwnReviewer`]).
const AUTO_PERMISSION: &str = "GROK_AUTO_PERMISSION_MODE";
/// The notification that sets Grok Build to ask its client (`have_it_ask`).
const PERMISSION_MODE: &str = "_x.ai/yolo_mode_changed";
/// What an agent is told when its plan was approved and it ended its turn without carrying
/// it out (`carry_out_plan`).
const CARRY_OUT: &str = "The plan is approved. Carry it out now.";

/// Runs sessions with an ACP agent, such as `opencode acp` or `goose acp`.
#[derive(Debug, Clone)]
pub struct AcpBackend {
    /// The agent's executable; a bare name is looked up on `PATH`.
    pub program: PathBuf,
    /// The arguments that put it into ACP mode.
    pub args: Vec<String>,
    /// Extra environment variables for the agent, on top of Swarmed's own.
    pub env: Vec<(String, String)>,
    /// What a session that leaves the model to the agent runs on, for an agent whose own
    /// default is not one to go by: `None` leaves it to the agent.
    pub default_model: Option<String>,
    /// Whether it is known to ask in Auto: what it asks for is then shown there, whatever modes
    /// it reports.
    pub in_auto: InAuto,
}

impl AcpBackend {
    /// Why the agent's program could not be started, said so that the user can act on it: a
    /// bare "No such file or directory" does not say which file, or what to do.
    fn not_started(&self, error: std::io::Error) -> Error {
        if error.kind() == std::io::ErrorKind::NotFound {
            return Error::AgentMissing(self.program.to_string_lossy().into_owned());
        }
        error.into()
    }
}

impl AgentBackend for AcpBackend {
    fn account_env(&self) -> SecretEnv {
        SecretEnv(self.env.clone())
    }

    fn start(&self, spec: SessionSpec) -> Result<AgentHandle> {
        self.launch(spec, HOLD_LIMIT)
    }

    fn listed(&self, cwds: Vec<PathBuf>, env: SecretEnv) -> Listing {
        let backend = self.clone();
        Box::pin(
            async move { in_time(ANSWER_TIMEOUT, listed::listed(&backend, &cwds, &env)).await },
        )
    }

    fn replayed(&self, spec: SessionSpec) -> Replay {
        Box::pin(replay::replayed(self.clone(), spec))
    }
}

impl AcpBackend {
    /// Starts the agent as [`AgentBackend::start`] does, with messages waiting at most
    /// `hold_limit` for the agent to answer setting its model, effort and fast mode.
    fn launch(&self, spec: SessionSpec, hold_limit: Duration) -> Result<AgentHandle> {
        self.launch_with(spec, hold_limit, None)
    }

    /// Starts the agent as `launch` does, for a conversation opened only to record what the
    /// agent replays of it if `recording` is there (`replay.rs`).
    fn launch_with(
        &self,
        spec: SessionSpec,
        hold_limit: Duration,
        recording: Option<Recording>,
    ) -> Result<AgentHandle> {
        let child = Command::new(&self.program)
            .args(&self.args)
            .env("PATH", crate::shellenv::path())
            .envs(spec.env.0.iter().map(|(name, value)| (name, value)))
            // What the user wrote for this agent in agents.toml wins over a stored key.
            .envs(self.env.iter().map(|(name, value)| (name, value)))
            .current_dir(&spec.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| self.not_started(error))?;
        let pid = child.id();
        let (process, stdin) = AgentProcess::follow(child)?;

        let (event_tx, events) = mpsc::unbounded_channel();
        let (commands, command_rx) = mpsc::unbounded_channel();
        let mut session = Conversation::new(spec, self, stdin, event_tx);
        session.hold_limit = hold_limit;
        session.recording = recording;
        // The task holds the process, which is killed when the task goes.
        let driving = tokio::spawn(drive(session, process, command_rx));
        Ok(AgentHandle {
            events,
            commands,
            pid,
            tasks: vec![driving.abort_handle()],
        })
    }
}

/// Whether the agent's own reviewer may decide what runs unasked, as its entry says. Only Grok
/// Build's entry says so, by [`AUTO_PERMISSION`], and the user can change it there: so it tells
/// which agent `have_it_ask` is for, and never the agent's id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OwnReviewer {
    /// The entry turns it off, in any of the usual words for that.
    Off,
    /// The entry leaves it on, or says nothing of it, as every other agent's does.
    NotOff,
}

impl OwnReviewer {
    fn of(env: &[(String, String)]) -> Self {
        let off = |value: &str| {
            let words = ["false", "0", "off", "no"];
            words.iter().any(|word| value.eq_ignore_ascii_case(word))
        };
        // The last one counts where a name comes twice, as in the agent's environment.
        let set = env.iter().rev().find(|(name, _)| name == AUTO_PERMISSION);
        match set {
            Some((_, value)) if off(value) => Self::Off,
            _ => Self::NotOff,
        }
    }
}

/// The requests Swarmed makes, remembered by id until the agent answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Call {
    Initialize,
    OpenSession,
    /// Its answer is not needed: an agent without that mode keeps its own.
    SetOption,
    /// Switching the conversation to a model. The answer lists the options the agent has on
    /// that model, which can differ from model to model (Cursor's effort and fast): effort and
    /// fast are set from them (`on_model_set`).
    SetModel,
    /// Putting an earlier conversation back on its own model; see `restoring`. Its answer is
    /// read as `SetModel`'s is.
    RestoreModel,
    /// Effort or fast, set from what the model offers. Messages wait for its answer, so that
    /// none runs before the model is as the session has it.
    Settle,
    Prompt,
}

impl Call {
    /// Whether a message waits until the agent has answered this: the conversation is not
    /// open yet, or not yet on the model, effort and fast the session runs with.
    fn holds_messages(self) -> bool {
        self == Self::OpenSession || self.settles()
    }

    /// Whether this sets the model, effort or fast mode the conversation runs with, which a
    /// message waits for no longer than [`HOLD_LIMIT`].
    fn settles(self) -> bool {
        matches!(self, Self::SetModel | Self::RestoreModel | Self::Settle)
    }
}

/// Where a plan the agent presented and the user approved stands, until the agent sets to
/// work on it (`carry_out_plan`).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
enum Approval {
    /// None was approved, or the agent is at work on it.
    #[default]
    None,
    /// Approved in the turn under way: the call that presented it, empty if the agent named none.
    InTurn(String),
    /// Approved, and the turn ended while the session still planned: carried out once it no
    /// longer does (`plan_after_turn`).
    AfterTurn,
    /// The agent is to be told to carry it out, as soon as messages no longer wait.
    Due,
}

/// The agent's own mode that comes closest to `supervision`, among the ones it `offered`.
/// The names are the ones agents use for these four: asking before anything is changed,
/// planning, deciding for itself what needs a person, and never asking.
///
/// Asking takes a mode that only reads, else the agent's default, else `agent`: Cursor's
/// `agent` lets edits through and asks before it runs a command, the nearest it has. Not a
/// mode named `ask`: Cursor's only answers questions, and refuses to change anything. Never
/// asking falls back to `agent` too, so that leaving planning does not leave Cursor in `plan`.
///
/// The mode is not all an agent goes by. Antigravity's own settings decide too: with
/// `toolPermission` at `always-proceed` there, it never asks, whatever its mode.
///
/// Grok Build has no modes. Three things have it ask rather than leave it to its own reviewer:
/// `GROK_AUTO_PERMISSION_MODE=false` in its environment (`agent_setup.rs`); that it is not told
/// who Swarmed is (`initialize_params`); and, in Ask and Plan, a notification to each process of
/// it (`have_it_ask`). Without the last it asked nothing where `defaultMode` is `auto` in Claude
/// Code's settings, which it reads too. Swarmed then decides each request by the session's
/// supervision. Some calls still go through unasked: by the other values of `defaultMode`, by
/// its own allow rules, and by Claude Code's in `settings.json` and `settings.local.json`.
fn agent_mode(supervision: Supervision, offered: &[String]) -> Option<&str> {
    let names: &[&str] = match supervision {
        Supervision::Ask => &["read-only", "default", "agent"],
        // A planning mode of its own if it has one; else it asks, which keeps it from acting.
        Supervision::Plan => PLANNING_MODES,
        Supervision::Auto => &["agent", "auto"],
        Supervision::Bypass => &["agent-full-access", "full-access", "agent"],
    };
    // The first of the names it has, in the order above: the closest match first.
    let has = |name: &&&str| offered.iter().any(|mode| mode == **name);
    let found = names.iter().find(has)?;
    offered
        .iter()
        .find(|mode| mode == found)
        .map(String::as_str)
}

/// The modes that keep an agent from acting: one that plans, one that only reads, or one that
/// asks first. Supervision [`Supervision::Plan`] takes the first of them the agent has, and an
/// agent asked for words alone is held to them (`Conversation::cannot_be_held_back`).
const PLANNING_MODES: &[&str] = &["plan", "read-only", "ask", "default"];

/// The efforts from least to most, as agents name them. Some offer less than these, and
/// some a step or two below the lowest Swarmed has: `none` thinks not at all.
const EFFORTS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

/// Where `none` stands among [`EFFORTS`]: below every effort a session can ask for.
const NO_THINKING: usize = 0;

/// Other names agents give a step of [`EFFORTS`]: Cursor's `extra-high` is `xhigh`.
const EFFORT_ALIASES: [(&str, &str); 1] = [("extra-high", "xhigh")];

/// Where an effort by the agent's `name` for it stands among [`EFFORTS`], if it is one.
fn effort_rank(name: &str) -> Option<usize> {
    let alias = EFFORT_ALIASES.iter().find(|(alias, _)| *alias == name);
    let name = alias.map_or(name, |(_, known)| known);
    EFFORTS.iter().position(|known| *known == name)
}

/// The agent's own effort that comes closest to `effort`, among the ones it `offered`: the
/// same one if it has it, else the nearest below, else the nearest above.
fn agent_effort(effort: Effort, offered: &[String]) -> Option<&str> {
    let wanted = effort_rank(effort.as_str())?;
    // Not thinking at all is no effort of Swarmed's, so it is never the nearest.
    let thinks = |(at, _): &(usize, &String)| *at > NO_THINKING;
    let known = || {
        offered
            .iter()
            .filter_map(|name| Some((effort_rank(name)?, name)))
            .filter(thinks)
    };
    let below = known()
        .filter(|(at, _)| *at <= wanted)
        .max_by_key(|(at, _)| *at);
    let above = known()
        .filter(|(at, _)| *at > wanted)
        .min_by_key(|(at, _)| *at);
    below.or(above).map(|(_, name)| name.as_str())
}

/// The options agents offer for quicker answers at a higher price: each with the value that
/// turns it on, and the one that turns it off for a session that does not ask for it, where
/// the agent keeps what another session set. Codex's, which stays as its own configuration has
/// it, and Cursor's, which it has only for some models and keeps across sessions.
const FAST_OPTIONS: [(&str, &str, Option<&str>); 2] =
    [("fast-mode", "on", None), ("fast", "true", Some("false"))];

/// The option and the value that put the agent's fast mode as the session asks, as the agent
/// offers it in `options`: on if the session asks for it, off if it does not and the agent's
/// stands on and is one to turn off. Otherwise nothing is set.
fn fast_value(wanted: bool, options: &Value) -> Option<(&'static str, &'static str)> {
    let value = |(id, on, off): (&'static str, &'static str, Option<&'static str>)| {
        let offered = option_values(options, id);
        let has = |value: &str| offered.iter().any(|offered| offered == value);
        if wanted {
            return has(on).then_some((id, on));
        }
        let standing = current_value(options, id) == Some(on);
        off.filter(|off| standing && has(off)).map(|off| (id, off))
    };
    FAST_OPTIONS.into_iter().find_map(value)
}

/// The values the agent offers for its option `id`, in what it says of its options: its answer
/// to opening a session, or to setting one of them.
fn option_values(opened: &Value, id: &str) -> Vec<String> {
    let options = opened.get("configOptions").and_then(Value::as_array);
    let named = |option: &&Value| str_of(option, "id") == Some(id);
    let option = options.and_then(|options| options.iter().find(named));
    let values = option.and_then(|option| option.get("options")?.as_array());
    let value = |choice: &Value| str_of(choice, "value").map(String::from);
    values.map_or_else(Vec::new, |values| values.iter().filter_map(value).collect())
}

/// What the ids Swarmed gives in a conversation, to permission requests and to the rows of plans,
/// are made with: this process and the time, so that no two starts of an agent, by this Swarmed or
/// another, give the same id.
///
/// The agent's own ids would not do: they may count from the same number again each time it
/// starts. An answer to a request of an earlier start, such as from a phone that was away,
/// would then allow whatever has that number now, which nobody has seen.
fn asking_stem() -> String {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let nanos = since.map_or(0, |since| since.as_nanos());
    format!("ask-{}-{nanos}-", std::process::id())
}

/// A permission request the agent is waiting on.
#[derive(Debug)]
struct PendingPermission {
    /// The agent's own JSON-RPC id, which the answer has to carry.
    id: Value,
    allow: Option<String>,
    reject: Option<String>,
    /// For Cursor presenting a plan (`on_plan`), that plan. Such a request is answered with a
    /// word on the plan rather than one of the options a permission offers.
    plan: Option<Presented>,
}

/// A plan the agent presented and waits to have approved.
#[derive(Debug)]
struct Presented {
    /// The call that made it, by the agent's own id; empty if the agent named none.
    call: String,
    /// The plan's own row, if it is not that call's. The answer to the plan ends it, since no
    /// update of the agent's does.
    row: Option<String>,
}

/// What one speaker in a conversation has said and done and not yet passed on: the agent
/// itself, or one of its sub-agents.
#[derive(Debug, Default)]
struct Voice {
    /// The reply so far; ACP streams it in pieces and Swarmed shows whole blocks.
    text: String,
    /// What the agent thought since it last said or did anything, streamed the same way.
    /// Only the agent's own is followed, never a sub-agent's.
    thought: String,
    /// The last whole reply passed on: what a sub-agent hands back when it is done.
    said: String,
    /// Tool calls announced without their arguments yet, by id; some agents send those later.
    unannounced: HashMap<String, Value>,
    /// The latest details of the calls shown and not yet ended, by id.
    open: HashMap<String, Value>,
    /// The ids of the calls shown that have ended, since a plan's request can still name one
    /// (`present_plan`).
    ended: HashSet<String>,
}

impl Voice {
    /// The latest details of the call `id`, which ends now, if it was shown.
    fn end(&mut self, id: &str) -> Option<Value> {
        let (id, tool) = self.open.remove_entry(id)?;
        self.ended.insert(id);
        Some(tool)
    }

    fn tool_mut(&mut self, id: &str) -> Option<&mut Value> {
        self.unannounced
            .get_mut(id)
            .or_else(|| self.open.get_mut(id))
    }

    /// The reply so far, which is passed on whole, if there is any.
    fn take_text(&mut self) -> Option<String> {
        if self.text.is_empty() {
            return None;
        }
        let text = std::mem::take(&mut self.text);
        self.said.clone_from(&text);
        Some(text)
    }

    /// What was thought since the agent last moved on, if it is more than blank space.
    fn take_thought(&mut self) -> Option<String> {
        let thought = std::mem::take(&mut self.thought);
        (!thought.trim().is_empty()).then_some(thought)
    }
}

/// One ACP conversation: what has been asked, what is waiting, and what was heard so far.
struct Conversation {
    spec: SessionSpec,
    /// `None` once Swarmed has hung up, which is what tells the agent to exit.
    stdin: Option<ChildStdin>,
    events: mpsc::UnboundedSender<AgentEvent>,
    next_id: u64,
    calls: HashMap<u64, Call>,
    /// The agent's id for the conversation, known once it is open.
    session_id: Option<String>,
    /// Messages sent before the conversation was open.
    queued: VecDeque<String>,
    /// What the agent itself has said and done and not yet passed on.
    own: Voice,
    /// The sub-agents the agent started, and what they have said and done.
    children: Children,
    /// What the commands the agent runs have printed, for an agent that says so apart.
    printed: Printed,
    /// The shells the agent left running, for an agent that reports them.
    shells: Shells,
    /// What the session's work has cost, as the agent says it, and how much of the turn under
    /// way it has said.
    spend: Spend,
    /// Tokens used and the window's size, as last reported and not yet passed on.
    context: Option<(u64, u64)>,
    /// The requests the agent waits on, by the id Swarmed gave each (`ask`).
    permissions: HashMap<String, PendingPermission>,
    /// See [`asking_stem`].
    asking_stem: String,
    /// How many ids Swarmed has given in this conversation (`new_id`).
    given: u64,
    /// The MCP servers given to the agent, by name, in ACP's shape.
    passed: Vec<(String, Value)>,
    /// While an old conversation is loaded the agent replays it; Swarmed has it stored already,
    /// unless the conversation is opened to record that (`recording`).
    replaying: bool,
    /// Set when the conversation is opened only to record what the agent replays of it as it
    /// loads it, for taking it in (`replay.rs`): that is passed on rather than dropped, and the
    /// conversation is over once it is loaded.
    recording: Option<Recording>,
    /// While an earlier conversation, opened on the agent's default model, is put back on its
    /// own. What the agent says in that time is about the model it opened with, which is
    /// already no longer so, and messages wait so that they run on the right one.
    restoring: bool,
    /// The agent is at work without having been asked just now: something it left running
    /// ended, or a timer of its own went off, and it carries on after its turn was over.
    /// Nothing in the protocol says when it is done with that; see `end_own_turn`. Grok Build
    /// says so in a notification of its own (`on_notice`).
    woken: bool,
    /// Set when the agent could not be set up; the reason is what the user is shown.
    failure: Option<String>,
    /// The modes of its own the agent offers, by id. Empty if it has none.
    modes: Vec<String>,
    /// Where a plan the user approved stands, until the agent sets to work on it.
    plan: Approval,
    /// Since when messages have waited for the agent to answer setting its model, effort or
    /// fast mode, if they do.
    held_since: Option<tokio::time::Instant>,
    /// How long messages wait for that at most: [`HOLD_LIMIT`], but for tests.
    hold_limit: Duration,
    /// The tokens a turn used in what the agent was asked before the prompt that carries it
    /// on (`carry_out_plan`), added to the turn's when it ends.
    carried: Option<Tokens>,
    /// What the agent last said of its options and where they stand: its answer to opening
    /// the conversation, or to the latest change of model that listed them. Effort and fast
    /// are set from it.
    options: Value,
    /// See [`AcpBackend::default_model`].
    default_model: Option<String>,
    /// See [`AcpBackend::in_auto`].
    in_auto: InAuto,
    /// See [`OwnReviewer`].
    own_reviewer: OwnReviewer,
}

impl Conversation {
    fn new(
        mut spec: SessionSpec,
        backend: &AcpBackend,
        stdin: ChildStdin,
        events: mpsc::UnboundedSender<AgentEvent>,
    ) -> Self {
        let default_model = backend.default_model.clone();
        spec.model = spec.model.or_else(|| default_model.clone());
        let spend = Spend::after(spec.cost_before);
        Self {
            spec,
            stdin: Some(stdin),
            events,
            next_id: 0,
            calls: HashMap::new(),
            session_id: None,
            queued: VecDeque::new(),
            own: Voice::default(),
            children: Children::default(),
            printed: Printed::default(),
            shells: Shells::default(),
            spend,
            context: None,
            permissions: HashMap::new(),
            asking_stem: asking_stem(),
            given: 0,
            passed: Vec::new(),
            replaying: false,
            recording: None,
            restoring: false,
            woken: false,
            failure: None,
            modes: vec![],
            plan: Approval::None,
            held_since: None,
            hold_limit: HOLD_LIMIT,
            carried: None,
            options: Value::Null,
            default_model,
            in_auto: backend.in_auto,
            own_reviewer: OwnReviewer::of(&backend.env),
        }
    }

    fn emit(&self, event: AgentEvent) {
        // Nothing of a replay runs (`replay.rs`): what it left running ended long ago, or not,
        // but in no session of Swarmed's.
        if self.recording.is_some() && matches!(event, AgentEvent::Background { .. }) {
            return;
        }
        self.events.send(event).ok();
    }

    fn emit_all(&self, events: Vec<AgentEvent>) {
        for event in events {
            self.emit(event);
        }
    }

    async fn write(&mut self, message: &Value) {
        let Some(stdin) = self.stdin.as_mut() else {
            return;
        };
        let mut bytes = message.to_string().into_bytes();
        bytes.push(b'\n');
        // A failed write means the agent is gone; its exit is reported when stdout closes.
        if stdin.write_all(&bytes).await.is_ok() {
            stdin.flush().await.ok();
        }
    }

    async fn call(&mut self, call: Call, method: &str, params: Value) {
        self.next_id += 1;
        self.calls.insert(self.next_id, call);
        if call.settles() && self.held_since.is_none() {
            self.held_since = Some(tokio::time::Instant::now());
        }
        let request =
            json!({ "jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params });
        self.write(&request).await;
    }

    async fn initialize(&mut self) {
        self.call(Call::Initialize, "initialize", initialize_params())
            .await;
    }

    /// Opens the conversation: a new one, or the earlier one by whichever way the agent offers.
    async fn open_session(&mut self, capabilities: &Value) {
        if self.recording.is_some() {
            return self.open_to_record(capabilities).await;
        }
        let cwd = self.spec.cwd.to_string_lossy().into_owned();
        let takes_http = capabilities
            .pointer("/mcpCapabilities/http")
            .and_then(Value::as_bool);
        self.passed = acp_servers(&self.spec.mcp_servers, takes_http.unwrap_or(false));
        let servers: Vec<&Value> = self
            .passed
            .iter()
            .map(|(_, definition)| definition)
            .collect();
        let Some(earlier) = self.spec.resume.clone() else {
            let params = json!({ "cwd": cwd, "mcpServers": servers });
            return self.call(Call::OpenSession, "session/new", params).await;
        };
        let params = json!({ "sessionId": earlier, "cwd": cwd, "mcpServers": servers });
        let can_resume = capabilities
            .pointer("/sessionCapabilities/resume")
            .is_some();
        self.session_id = Some(earlier);
        if can_resume {
            self.call(Call::OpenSession, "session/resume", params).await;
        } else if can_load(capabilities) {
            self.replaying = true;
            self.call(Call::OpenSession, "session/load", params).await;
        } else {
            self.failure = Some("this agent cannot continue an earlier conversation".to_string());
        }
    }

    async fn on_session_open(&mut self, result: &Value) {
        self.replaying = false;
        self.modes = option_values(result, "mode");
        if self.cannot_be_held_back() {
            // Nothing has been sent to it yet, and nothing is: the conversation ends here.
            self.failure = Some(
                "this agent has no mode that keeps it from acting, so it is not asked".to_string(),
            );
            return;
        }
        if let Some(id) = str_of(result, "sessionId") {
            self.session_id = Some(id.to_string());
        }
        self.options = result.clone();
        self.emit_init();
        let models = models_in(result);
        if !models.is_empty() {
            self.emit(AgentEvent::ModelsListed { models });
        }
        self.set_mode().await;
        // The model first: the effort and fast an agent offers can differ from model to model.
        let model_set = if self.opened_on_another_model() {
            self.restore_model().await
        } else {
            self.set_model(self.spec.model.clone()).await
        };
        if !model_set {
            self.settle(false).await;
        }
    }

    /// Says that the conversation is open, and what it runs on as far as is known yet.
    fn emit_init(&self) {
        let model = self.spec.model.clone();
        self.emit(AgentEvent::Init {
            agent_session_id: self.session_id.clone().unwrap_or_default(),
            model: model.unwrap_or_else(|| current_model(&self.options)),
            permission_mode: self.spec.supervision.as_str().to_string(),
            api_key_source: "agent".to_string(),
            mcp_servers: self.passed_servers(),
            skills: self.spec.skills,
            slash_commands: vec![],
            capabilities: vec![],
            agent_version: None,
        });
    }

    /// Whether an earlier conversation was opened on a model other than the session's own.
    fn opened_on_another_model(&self) -> bool {
        let wanted = self.spec.model.as_deref();
        let other = |model: &str| model != current_model(&self.options);
        self.spec.resume.is_some() && wanted.is_some_and(other)
    }

    /// Asks the agent to set its option `id` to `value`, as `call`, and says whether it was
    /// asked: it is not before the conversation is open.
    async fn set_config(&mut self, call: Call, id: &str, value: &str) -> bool {
        let Some(session_id) = self.session_id.clone() else {
            return false;
        };
        let params = json!({ "sessionId": session_id, "configId": id, "value": value });
        self.call(call, "session/set_config_option", params).await;
        true
    }

    /// Puts an earlier conversation back on the session's model, holding everything else
    /// until the agent has answered, and says whether it asked.
    async fn restore_model(&mut self) -> bool {
        let Some(model) = self.spec.model.clone() else {
            return false;
        };
        self.restoring = self.set_config(Call::RestoreModel, "model", &model).await;
        self.restoring
    }

    /// Switches the open session to `model`, and says whether the agent was asked to. The
    /// protocol has no way back to the agent's own default, so `None` only applies when the
    /// session is next started, unless Swarmed has a default of its own for the agent, which
    /// it switches to. Effort and fast follow once the agent has answered (`on_model_set`).
    async fn set_model(&mut self, model: Option<String>) -> bool {
        let model = model.or_else(|| self.default_model.clone());
        self.spec.model.clone_from(&model);
        let Some(model) = model else {
            return false;
        };
        self.set_config(Call::SetModel, "model", &model).await
    }

    /// The agent's answer to a change of model, or to putting an earlier conversation back on
    /// its own (`restored`). The options it lists are the ones it has on that model, which
    /// effort and fast are set from. A model it refused leaves it on the one it was on, which
    /// the session then runs on, and the messages that waited go all the same.
    async fn on_model_set(&mut self, restored: bool, result: &Value, error: Option<&Value>) {
        if restored {
            // What it said on the model it reopened with is no longer so.
            self.restoring = false;
            self.own.text.clear();
        }
        if error.is_some() {
            let current = current_model(&self.options);
            self.spec.model = Some(current).filter(|model| !model.is_empty());
        } else if result.get("configOptions").is_some() {
            self.options = result.clone();
        }
        self.settle(true).await;
    }

    /// Sets effort and fast as the session asks, among what the agent last said it offers,
    /// says what the conversation runs with, and lets go the messages that waited for that.
    /// `model_set` is whether this follows a change of model: that is said even of a model
    /// without effort, so that the effort of the one before is no longer taken for its own.
    async fn settle(&mut self, model_set: bool) {
        self.set_effort().await;
        self.set_fast().await;
        if let Some(applied) = self.applied(model_set) {
            self.emit(applied);
        }
        self.send_queued().await;
    }

    /// Whether messages wait: the conversation is not open yet, or not yet on the model,
    /// effort and fast the session runs with.
    fn holding(&self) -> bool {
        self.calls.values().any(|call| call.holds_messages())
    }

    /// Sends what waited, once nothing holds it: the prompt that carries out an approved plan
    /// first, then the messages in the order they came.
    async fn send_queued(&mut self) {
        if self.holding() {
            return;
        }
        self.held_since = None;
        if self.plan == Approval::Due {
            self.plan = Approval::None;
            self.prompt(CARRY_OUT.to_string()).await;
        }
        while let Some(text) = self.queued.pop_front() {
            self.prompt(text).await;
        }
    }

    /// Whether something waits for the agent to answer setting its model, effort or fast mode.
    fn waits(&self) -> bool {
        let waiting = !self.queued.is_empty() || self.plan == Approval::Due;
        self.held_since.is_some() && waiting
    }

    /// When what waits stops waiting: [`HOLD_LIMIT`] after it began.
    fn hold_ends(&self) -> tokio::time::Instant {
        let since = self.held_since.unwrap_or_else(tokio::time::Instant::now);
        since + self.hold_limit
    }

    /// Stops waiting for the agent to answer setting its model, effort or fast mode: what
    /// waited goes, on whatever the agent runs with. An answer that comes later is not read.
    async fn stop_holding(&mut self) {
        self.calls.retain(|_, call| !call.settles());
        self.restoring = false;
        self.send_queued().await;
    }

    /// What the conversation runs with once it is set up: the session's model and effort where
    /// it chose them, else what the agent says it has. Nothing for an agent that says nothing
    /// of effort, unless its model was just set (see `settle`).
    fn applied(&self, model_set: bool) -> Option<AgentEvent> {
        let effort = self.effort_in_use();
        let model = self.spec.model.clone();
        let model = model.unwrap_or_else(|| current_model(&self.options));
        let says = effort.is_some() || (model_set && !model.is_empty());
        says.then_some(AgentEvent::Applied { model, effort })
    }

    /// The agent's option for effort, and its level nearest the one the session chose, if the
    /// session chose one and the agent has a level Swarmed knows.
    fn chosen_effort(&self) -> Option<(String, Option<String>)> {
        let option = effort_option(&self.options)?;
        let offered = option_values(&self.options, &option);
        let effort = self.spec.effort;
        let chosen = effort.and_then(|effort| agent_effort(effort, &offered).map(String::from));
        Some((option, chosen))
    }

    /// The effort the conversation runs with: the agent's nearest to the session's, else the
    /// agent's own.
    fn effort_in_use(&self) -> Option<String> {
        let (option, chosen) = self.chosen_effort()?;
        chosen.or_else(|| current_value(&self.options, &option).map(String::from))
    }

    /// Sets how hard the agent's model thinks, to the level of its own nearest the one chosen
    /// for the session. An agent that offers no such choice, or a session without one, is left
    /// at the agent's default.
    async fn set_effort(&mut self) {
        if let Some((option, Some(effort))) = self.chosen_effort() {
            self.set_config(Call::Settle, &option, &effort).await;
        }
    }

    /// Turns the agent's fast mode on, if the session asks for it and the agent offers one.
    /// A session that does not ask leaves the agent as its own configuration has it.
    async fn set_fast(&mut self) {
        if let Some((option, on)) = fast_value(self.spec.fast, &self.options) {
            self.set_config(Call::Settle, option, on).await;
        }
    }

    /// Puts the agent into the mode of its own that matches the session's supervision, if it
    /// has modes and one of them matches. An agent without modes is supervised from here alone,
    /// by what it asks: Grok Build, which has none, is told to ask where the user is to see it.
    async fn set_mode(&mut self) {
        let supervision = self.supervision();
        let mode = agent_mode(supervision, &self.modes).map(String::from);
        if let Some(mode) = mode {
            self.set_config(Call::SetOption, "mode", &mode).await;
        }
        if matches!(supervision, Supervision::Ask | Supervision::Plan) {
            self.have_it_ask().await;
        }
    }

    /// Sets Grok Build to ask its client, whatever mode it was started in, where its entry turns
    /// its own reviewer off. The entry's variable does not do that alone: with `defaultMode` at
    /// `auto` in Claude Code's settings, which Grok reads, it asked nothing all the same.
    ///
    /// The notification is in no documentation of Grok's. Sent before the first message, it was
    /// tried with Grok Build 1.0.92 and 1.0.122, and holds for Grok's sub-agents as well. With
    /// 1.0.122 alone it was seen that it holds from the next call on when sent in the middle of a
    /// turn, and that it is forgotten with the process: so each new one is told again, also as it
    /// reopens a conversation. All of that was without a sign-in. Grok does not answer it, so
    /// Swarmed cannot notice if a later version no longer knows it.
    ///
    /// Nothing is sent before the conversation is open, as it was not tried that early: a
    /// conversation that is being reopened has its id already, and is told once it is open.
    async fn have_it_ask(&mut self) {
        let opening = self.calls.values().any(|call| *call == Call::OpenSession);
        if opening || self.own_reviewer == OwnReviewer::NotOff {
            return;
        }
        let Some(session_id) = self.session_id.as_deref() else {
            return;
        };
        let params = json!({ "sessionId": session_id, "yolo_mode": false, "auto_mode": false });
        self.write(&json!({ "jsonrpc": "2.0", "method": PERMISSION_MODE, "params": params }))
            .await;
    }

    /// The supervision the agent is held to: the session's, but planning for one that is
    /// wanted for words only, whatever it was started with.
    fn supervision(&self) -> Supervision {
        if self.spec.words_only {
            Supervision::Plan
        } else {
            self.spec.supervision
        }
    }

    /// Whether the agent is wanted for words only and would act without asking all the same:
    /// it has modes of its own and none of them is one that plans, reads or asks. Swarmed
    /// refuses what such an agent asks for, but in the mode it is in it may never ask. Only
    /// [`PLANNING_MODES`] hold it back: Cursor's `agent` asks before a command, but edits
    /// unasked.
    fn cannot_be_held_back(&self) -> bool {
        let held = agent_mode(Supervision::Plan, &self.modes).is_some();
        self.spec.words_only && !self.modes.is_empty() && !held
    }

    /// Whether what the agent asks permission for is allowed without showing it to the user.
    /// An agent with modes of its own has already let through what it finds safe, so in auto
    /// mode what still reaches Swarmed is what it wants a person to see.
    ///
    /// So it is for one known to ask in Auto (`agent_setup.rs`), whatever modes it reports: a
    /// later version can name them differently or have none, and is then asked about, never
    /// silently allowed everything. A paired device may choose Auto for it on that word.
    fn allows_unasked(&self) -> bool {
        match self.supervision() {
            Supervision::Bypass => true,
            Supervision::Auto => {
                self.in_auto == InAuto::AsksNothing
                    && agent_mode(Supervision::Auto, &self.modes).is_none()
            }
            Supervision::Ask | Supervision::Plan => false,
        }
    }

    async fn prompt(&mut self, text: String) {
        let Some(session_id) = self.session_id.clone().filter(|_| !self.replaying) else {
            return self.queued.push_back(text);
        };
        if self.holding() {
            return self.queued.push_back(text);
        }
        // Whatever it was doing by itself is part of the turn that starts now.
        self.woken = false;
        self.children.prompted();
        let mut prompt = vec![json!({ "type": "text", "text": text })];
        // The protocol has nowhere to put instructions of the client's own, so what Claude Code
        // is given as part of its system prompt goes along with the first message instead:
        // after the user's own words, once for each time the agent is started.
        if let Some(guidance) = self.spec.append_system_prompt.take() {
            prompt.push(json!({ "type": "text", "text": guidance_block(&guidance) }));
        }
        let params = json!({ "sessionId": session_id, "prompt": prompt });
        self.call(Call::Prompt, "session/prompt", params).await;
    }

    /// What the session reports about its MCP servers. Whether the agent connected to them is
    /// not something ACP tells the client, so they are reported as passed, not connected.
    fn passed_servers(&self) -> Vec<McpServerInfo> {
        let info = |(name, _): &(String, Value)| McpServerInfo {
            name: name.clone(),
            status: "passed".into(),
        };
        self.passed.iter().map(info).collect()
    }

    /// The voice of the agent itself, for `None`, or of its sub-agent by that session id.
    fn voice(&mut self, child: Option<&str>) -> Option<&mut Voice> {
        match child {
            None => Some(&mut self.own),
            Some(child) => self.children.voice(child),
        }
    }

    /// Passes on what the agent itself did, for `None`, or what its sub-agent by that session
    /// id did, filed under the call that sub-agent is shown by.
    fn emit_by(&self, child: Option<&str>, event: AgentEvent) {
        let Some(child) = child else {
            return self.emit(event);
        };
        if let Some(parent) = self.children.call_of(child) {
            self.emit(AgentEvent::Sub {
                parent: parent.to_string(),
                event: Box::new(event),
            });
        }
    }

    /// Passes on what the agent itself, for `None`, or its sub-agent by that session id has
    /// said since it last moved on.
    fn flush_text(&mut self, child: Option<&str>) {
        let said = match child {
            None => {
                self.flush_thought();
                self.own.take_text().map(|text| AgentEvent::Text { text })
            }
            Some(child) => self.children.flush(child),
        };
        if let Some(said) = said {
            self.emit(said);
        }
    }

    /// Passes on what the agent itself thought since it last moved on. Thinking and saying
    /// take turns: each is passed on whole when the other starts (`on_thought`, `on_chunk`),
    /// so the two keep their order.
    fn flush_thought(&mut self) {
        if let Some(text) = self.own.take_thought() {
            self.emit(AgentEvent::Thinking { text });
        }
    }

    /// Passes on what follows from something a sub-agent did, such as the start or end of
    /// its work. Outside a turn the agent is then at work by itself, as far as anyone can
    /// tell: that ends when it goes quiet, so that the session does not stay busy.
    fn emit_for_children(&mut self, events: Vec<AgentEvent>) {
        if events.is_empty() {
            return;
        }
        if self.session_id.is_some() && !self.in_turn() {
            self.woken = true;
        }
        self.emit_all(events);
    }

    /// The sub-agent a request or update on the agent's stream is from, by its session id:
    /// the session it names, if that is not the agent's own, or the one Grok Build says a
    /// request on the agent's own comes from, else the one OpenCode marks it as coming from.
    /// OpenCode's is followed from then on.
    fn child_of(&mut self, params: &Value, marked_in: &Value) -> Option<String> {
        let own = self.session_id.as_deref();
        let another = |session: &&str| own.is_some_and(|own| own != *session);
        let named = str_of(params, "sessionId").filter(another);
        if let Some(session) = named.or_else(|| children::requesting(params).filter(another)) {
            return Some(session.to_string());
        }
        let (child, title) = children::marked(marked_in)?;
        let started = self.children.follow(&child, Some(&title));
        self.emit_for_children(started);
        Some(child)
    }

    async fn on_response(&mut self, id: u64, message: &Value) {
        let Some(call) = self.calls.remove(&id) else {
            return;
        };
        let error = message.get("error");
        let result = message.get("result").unwrap_or(&Value::Null);
        match (call, error) {
            (Call::SetOption, _) => {}
            (Call::Settle, _) => self.send_queued().await,
            (Call::SetModel | Call::RestoreModel, error) => {
                self.on_model_set(call == Call::RestoreModel, result, error)
                    .await;
            }
            (Call::Prompt, error) => self.on_turn_end(result, error.map(error_text)).await,
            (Call::Initialize, Some(error)) => self.failure = Some(error_text(error)),
            (Call::OpenSession, Some(error)) => self.failure = Some(not_opened(error)),
            (Call::Initialize, None) => {
                let capabilities = result
                    .get("agentCapabilities")
                    .cloned()
                    .unwrap_or(Value::Null);
                self.open_session(&capabilities).await;
            }
            (Call::OpenSession, None) if self.recording.is_some() => self.end_replay(),
            (Call::OpenSession, None) => self.on_session_open(result).await,
        }
    }

    async fn on_turn_end(&mut self, result: &Value, error: Option<String>) {
        let finished = error.is_none() && str_of(result, "stopReason") == Some("end_turn");
        let tokens = usage::result_tokens(result);
        if let Some(usage) = result.pointer("/_meta/usage") {
            self.spend.usage_said(usage);
        }
        let approved = matches!(std::mem::take(&mut self.plan), Approval::InTurn(_));
        if finished && approved && self.supervision() != Supervision::Plan {
            self.carried = added(self.carried.take(), tokens);
            return self.carry_out_plan().await;
        }
        if finished && approved {
            // The session leaves planning only after this: the plan is carried out then.
            self.plan = Approval::AfterTurn;
        }
        self.finish_turn(!finished, error, tokens);
    }

    /// Has the agent carry out the plan approved in the turn it just ended without setting to
    /// work on it, as Cursor does: its own app starts a turn of its own for that, by a request
    /// the protocol does not have. Here it goes on in the same turn, as Claude Code goes on
    /// once its plan is approved, told so by Swarmed: the user said nothing. What it said up
    /// to now is passed on whole first.
    async fn carry_out_plan(&mut self) {
        self.flush_text(None);
        self.plan = Approval::Due;
        self.send_queued().await;
    }

    /// Carries out a plan approved in a turn that ended while the session still planned, now
    /// that it no longer does, unless the agent has been asked something since.
    async fn plan_after_turn(&mut self) {
        if self.plan != Approval::AfterTurn || self.supervision() == Supervision::Plan {
            return;
        }
        self.plan = Approval::None;
        if !self.in_turn() {
            self.carry_out_plan().await;
        }
    }

    /// Reports a turn as over: what was said in it whole, how full the window is, how it
    /// ended, and the tokens it used and what it cost, where the agent said.
    fn finish_turn(&mut self, is_error: bool, error: Option<String>, tokens: Option<Tokens>) {
        let tokens = added(self.carried.take(), tokens);
        self.flush_text(None);
        let said = self.children.flush_all();
        self.emit_all(said);
        if let Some(error) = &error {
            self.emit(AgentEvent::Text {
                text: format!("The agent reported an error: {error}"),
            });
        }
        if let Some((used, max)) = self.context.take() {
            self.emit(AgentEvent::ContextUsage {
                used,
                max,
                categories: vec![],
                compact_at: None,
                auto_compact: None,
            });
        }
        let cost_usd = self.spend.turn_ended();
        self.emit(AgentEvent::TurnDone {
            is_error,
            result: error,
            cost_usd,
            duration_ms: None,
            // The `session/prompt` response says them, or for a turn the agent took up by
            // itself, what it says as it ends one (Grok Build's `turn_completed`); read in
            // `usage.rs`.
            tokens,
        });
    }

    /// The agent asks for something. Only permission requests and Cursor's plans are answered
    /// with a decision, and only in a live conversation.
    async fn on_request(&mut self, id: &Value, method: &str, params: &Value) {
        // A replay asks for nothing that waits on anyone (`replay.rs`).
        let live = self.recording.is_none();
        match method {
            "session/request_permission" if live => self.on_permission(id, params).await,
            CREATE_PLAN if live => self.on_plan(id, params).await,
            _ => {
                let error =
                    json!({ "code": METHOD_NOT_FOUND, "message": "not supported by Swarmed" });
                self.write(&json!({ "jsonrpc": "2.0", "id": id, "error": error }))
                    .await;
            }
        }
    }

    /// The agent asks permission to use a tool.
    async fn on_permission(&mut self, id: &Value, params: &Value) {
        let pending = pending_permission(id, params);
        if self.allows_unasked() {
            return self.answer(&pending, true, None).await;
        }
        // A sub-agent's request is answered where its starter's are, naming the sub-agent.
        let tool = params.get("toolCall").unwrap_or(&Value::Null);
        let child = self.child_of(params, tool);
        let child = child.as_deref();
        if let Some(child) = child.filter(|child| self.children.knows(child)) {
            // What it asks is something it does: it is shown at work if it was not yet.
            let started = self.children.follow(child, None);
            self.emit_for_children(started);
        }
        let description = child.and_then(|child| self.children.asked_by(child));
        if child.is_some() && !self.in_turn() {
            // Nothing else would end the work it makes the session do after its turn.
            self.woken = true;
        }
        let titled = child.and_then(|child| self.children.title(child));
        let tool = &titled.map_or_else(|| tool.clone(), |title| children::untitled(tool, &title));
        let (tool_name, input) = self.permission_details(tool, child);
        self.flush_text(None);
        self.flush_text(child);
        self.ask(pending, tool_name, input, description);
    }

    /// Asks the user what the agent waits on in `pending`, under an id no other request has.
    fn ask(
        &mut self,
        pending: PendingPermission,
        tool_name: String,
        input: Value,
        description: Option<String>,
    ) {
        let request_id = self.new_id();
        self.emit(AgentEvent::PermissionRequest {
            request_id: request_id.clone(),
            tool_name,
            input,
            description,
            // Only what an agent's program says for sure may go here (`McpCall`): on the strength
            // of it a call can go ahead with nobody asked.
            mcp_call: None,
        });
        self.permissions.insert(request_id, pending);
    }

    /// An id of Swarmed's own, which it gives once in this conversation. See [`asking_stem`].
    fn new_id(&mut self) -> String {
        self.given += 1;
        format!("{}{}", self.asking_stem, self.given)
    }

    /// A permission request is a partial update to the same tool call, including calls
    /// already shown in the transcript. Its call's id only finds that call: the decision goes
    /// by the request's.
    fn permission_details(&mut self, tool: &Value, child: Option<&str>) -> (String, Value) {
        let mut known = tool;
        let id = str_of(tool, "toolCallId");
        if let Some(call) = id.and_then(|id| self.voice(child)?.tool_mut(id)) {
            merge_permission(call, tool);
            known = call;
        }
        let details = request_shown(known);
        if let Some(id) = id {
            self.announce_tool(id, child);
        }
        details
    }

    /// Cursor presents the plan it made in its plan mode, and waits until it is approved or
    /// turned down. It is shown as Claude Code's is: by the call front ends know a plan by
    /// ([`PLAN_TOOL`]), in place of Cursor's own "Create Plan" call, and asked about under
    /// that name, which the core and front ends act on: approving it ends plan mode.
    async fn on_plan(&mut self, id: &Value, params: &Value) {
        let call = str_of(params, "toolCallId").unwrap_or_default();
        let input = json!({ "plan": str_of(params, "plan").unwrap_or_default() });
        let row = self.present_plan(call, &input);
        let pending = PendingPermission {
            id: id.clone(),
            allow: None,
            reject: None,
            plan: Some(Presented {
                call: call.to_string(),
                row,
            }),
        };
        if self.allows_unasked() {
            return self.answer(&pending, true, None).await;
        }
        let said = |key: &str| str_of(params, key).filter(|said| !said.trim().is_empty());
        let description = said("overview").or_else(|| said("name")).map(String::from);
        self.flush_text(None);
        self.ask(pending, PLAN_TOOL.to_string(), input, description);
    }

    /// Shows the plan `input` holds as the call front ends know a plan by: Cursor's call `call`
    /// that made it, which was held back until now (`on_tool`), so that the plan is shown once.
    /// Where `call` is empty, or has a row already, the plan gets one of its own, whose id this
    /// returns.
    fn present_plan(&mut self, call: &str, input: &Value) -> Option<String> {
        let shown = self.own.open.contains_key(call) || self.own.ended.contains(call);
        let apart = call.is_empty() || shown;
        let row = apart.then(|| format!("plan-{}", self.new_id()));
        if !call.is_empty() {
            // Once it is in `open`, what the agent still says of it makes no second row.
            let held = self.own.unannounced.remove(call);
            let known = || held.unwrap_or_else(|| json!({ "toolCallId": call }));
            self.own.open.entry(call.to_string()).or_insert_with(known);
        }
        self.flush_text(None);
        self.emit(AgentEvent::ToolUse {
            id: row.as_deref().unwrap_or(call).to_string(),
            name: PLAN_TOOL.to_string(),
            input: input.clone(),
        });
        row
    }

    /// Answers a request the agent waits on: allowed or not, and for a plan, why not, which
    /// the agent is shown.
    async fn answer(&mut self, pending: &PendingPermission, allow: bool, reason: Option<&str>) {
        let outcome = match &pending.plan {
            Some(plan) => self.plan_answered(plan, allow, reason),
            None => option_outcome(pending, allow),
        };
        let response =
            json!({ "jsonrpc": "2.0", "id": pending.id, "result": { "outcome": outcome } });
        self.write(&response).await;
    }

    /// The answer to the plan the agent presented as `plan`, which ends a row of the plan's own.
    /// One approved in a turn is carried out by the end of that turn, if the agent has not set to
    /// work on it by then.
    fn plan_answered(&mut self, plan: &Presented, allow: bool, reason: Option<&str>) -> Value {
        if let Some(row) = &plan.row {
            self.emit(AgentEvent::ToolResult {
                tool_use_id: row.clone(),
                content: reason.unwrap_or_default().to_string(),
                is_error: !allow,
                images: Vec::new(),
                returned: Vec::new(),
            });
        }
        self.plan = Approval::None;
        if allow && self.in_turn() {
            self.plan = Approval::InTurn(plan.call.clone());
        }
        plan_outcome(allow, reason)
    }

    async fn decide(&mut self, request_id: &str, allow: bool, reason: Option<&str>) {
        if let Some(pending) = self.permissions.remove(request_id) {
            self.answer(&pending, allow, reason).await;
        }
    }

    /// Stops the turn. The protocol wants every waiting permission request answered as cancelled.
    /// A plan approved in it is no longer carried out.
    async fn cancel(&mut self) {
        self.plan = Approval::None;
        let waiting: Vec<PendingPermission> = self.permissions.drain().map(|(_, p)| p).collect();
        for pending in waiting {
            let cancelled = json!({ "outcome": { "outcome": "cancelled" } });
            self.write(&json!({ "jsonrpc": "2.0", "id": pending.id, "result": cancelled }))
                .await;
        }
        let Some(session_id) = self.session_id.clone() else {
            return;
        };
        let params = json!({ "sessionId": session_id });
        self.write(&json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": params }))
            .await;
        // With no turn of the user's running, the agent has nothing to answer the
        // cancellation with: the stop is reported here, or the session would work forever.
        if !self.in_turn() {
            self.end_own_turn(true, None);
        }
    }

    /// Whether a message of the user's is being answered, which goes on until the agent is
    /// told to carry out a plan approved in it.
    fn in_turn(&self) -> bool {
        self.plan == Approval::Due || self.calls.values().any(|call| *call == Call::Prompt)
    }

    /// Ends what the agent did by itself, the way a turn ends: its words whole, then that it
    /// is done, so that the session stops counting as working. No response ends a turn of the
    /// agent's own, and so only an agent that says so as it ends one says its `tokens`.
    fn end_own_turn(&mut self, stopped: bool, tokens: Option<Tokens>) {
        self.woken = false;
        self.finish_turn(stopped, None, tokens);
    }

    /// Takes note of something the agent did after its turn was over. It is at work again
    /// from its first word or tool, and done once it has said something and reports its
    /// usage, which is what agents send last, or once it says so, as Grok Build does
    /// (`on_notice`). One that says neither is done when it has been quiet for a while; see
    /// `QUIET`.
    fn on_own_activity(&mut self, kind: &str) {
        let open = self.session_id.is_some() && !self.restoring;
        if !open || self.in_turn() {
            return;
        }
        match kind {
            "agent_message_chunk" | "agent_thought_chunk" | "tool_call" | "tool_call_update"
                if !self.woken =>
            {
                self.woken = true;
                // What wakes it is something it left running that ended, and a shell does
                // not say which it was: every one whose end is not told is taken to have ended.
                let ended = self.shells.ended();
                self.emit_all(ended);
            }
            "usage_update" if self.woken && !self.own.text.is_empty() => {
                self.end_own_turn(false, None);
            }
            _ => {}
        }
    }

    /// A piece of the reply: shown at once, and kept to be sent whole when the agent moves on.
    /// A sub-agent's is only kept: a piece filed under it would be stored. So is a replayed
    /// one: nothing of a replay is shown live (`replay.rs`).
    fn on_chunk(&mut self, update: &Value, child: Option<&str>) {
        if self.restoring {
            return;
        }
        let chunk = update.pointer("/content/text").and_then(Value::as_str);
        let chunk = chunk.unwrap_or_default();
        if child.is_none() && !chunk.is_empty() {
            self.flush_thought();
        }
        let Some(voice) = self.voice(child) else {
            return;
        };
        voice.text.push_str(chunk);
        if child.is_none() && !chunk.is_empty() && self.recording.is_none() {
            self.emit(AgentEvent::TextDelta {
                text: chunk.to_string(),
            });
        }
    }

    /// A piece of what the agent itself thinks: kept to be passed on whole, as its reply is.
    /// What it said before goes first, once the thought is more than blank space: a blank one
    /// between two pieces of a reply leaves the reply whole.
    fn on_thought(&mut self, update: &Value) {
        if self.restoring {
            return;
        }
        let chunk = update.pointer("/content/text").and_then(Value::as_str);
        self.own.thought.push_str(chunk.unwrap_or_default());
        if self.own.thought.trim().is_empty() {
            return;
        }
        if let Some(text) = self.own.take_text() {
            self.emit(AgentEvent::Text { text });
        }
    }

    /// What the session has cost and how full the context window is, reported when the turn
    /// ends.
    fn on_usage(&mut self, update: &Value) {
        let in_turn = self.in_turn() || self.woken;
        self.spend.total_said(update, in_turn);
        let tokens = |key: &str| update.get(key).and_then(Value::as_u64);
        self.context = tokens("used").zip(tokens("size")).or(self.context);
    }

    /// One `session/update` notification: a piece of what the agent is doing, or of what one
    /// of its sub-agents is doing, which is kept apart. Or a piece of the conversation it
    /// replays, for a conversation opened to record that (`replay.rs`).
    fn on_update(&mut self, params: &Value) {
        let update = params.get("update").unwrap_or(&Value::Null);
        if self.recording.is_some() {
            return self.on_replayed(params, update);
        }
        if let Some(child) = self.child_of(params, update) {
            return self.on_child_update(&child, update);
        }
        let kind = str_of(update, "sessionUpdate").unwrap_or_default();
        match kind {
            "agent_message_chunk" => self.on_chunk(update, None),
            "agent_thought_chunk" => self.on_thought(update),
            "tool_call" | "tool_call_update" => self.on_tool(update, None),
            "usage_update" => self.on_usage(update),
            "subagent_update" | "session_message" => self.on_children(update),
            "subagent_spawned" | "subagent_state_update" => {
                let events = self.children.cursor(update);
                self.emit_for_children(events);
            }
            // Plans, mode and command lists are not shown yet.
            _ => {}
        }
        self.on_own_activity(kind);
    }

    /// What Grok Build tells of its session beside the protocol's updates. How the commands it
    /// left running stand, whichever session started them: a task's id is its own. That a
    /// sub-agent of the agent's own session was spawned or finished (`children.rs`): one a
    /// sub-agent starts is not followed. And that a turn is over, which ends one it took up by
    /// itself at once rather than once it has been quiet for a while; one of the user's ends
    /// with its response, and a sub-agent's under its own session id is not the agent's.
    fn on_notice(&mut self, params: &Value) {
        let update = params.get("update").unwrap_or(&Value::Null);
        let own =
            self.session_id.is_some() && str_of(params, "sessionId") == self.session_id.as_deref();
        match str_of(update, "sessionUpdate").unwrap_or_default() {
            "background_tasks" => {
                let ended = self.shells.heard(update);
                self.emit_all(ended);
            }
            "subagent_spawned" if own => {
                let started = self.children.spawned(update);
                self.emit_for_children(started);
            }
            "subagent_finished" if own => self.on_sub_agent_finished(update),
            "turn_completed" if own && self.woken && !self.in_turn() => {
                self.on_own_turn_completed(update);
            }
            // How far a sub-agent is (`subagent_progress`) and the like are not shown.
            _ => {}
        }
    }

    /// Ends a turn Grok Build took up by itself, as it says it is over, with what it says the
    /// turn used and cost: the turn's sum, as its answer to a prompt has it (`usage.rs`,
    /// `spend.rs`).
    fn on_own_turn_completed(&mut self, update: &Value) {
        let stopped = str_of(update, "stop_reason") != Some("end_turn");
        let summed = update.get("usage");
        if let Some(summed) = summed {
            self.spend.usage_said(summed);
        }
        self.end_own_turn(stopped, summed.and_then(usage::turn_tokens));
    }

    /// Passes on the end of a sub-agent of Grok Build's. Outside a turn, one Grok takes up
    /// wakes it, and the turn it takes it up in ends when it says so. One it will not take up
    /// (`will_wake: false`) wakes nothing: no turn would follow, and the session would stay
    /// busy until `QUIET` for nothing.
    fn on_sub_agent_finished(&mut self, update: &Value) {
        let ended = self.children.finished(update);
        if update.get("will_wake").and_then(Value::as_bool) == Some(false) {
            self.emit_all(ended);
        } else {
            self.emit_for_children(ended);
        }
    }

    /// What the agent, or one of its sub-agents, says of a sub-agent: that it is there and
    /// how its work stands, or what it was sent.
    fn on_children(&mut self, update: &Value) {
        let events = if str_of(update, "sessionUpdate") == Some("subagent_update") {
            self.children.update(update)
        } else {
            self.children.message(update)
        };
        self.emit_for_children(events);
    }

    /// One update of sub-agent `child`'s own: kept apart under the call it is shown by, and
    /// never taken for the agent's own. What it uses is not the agent's own usage either.
    fn on_child_update(&mut self, child: &str, update: &Value) {
        if !self.children.knows(child) {
            // A session nobody announced is no sub-agent this conversation knows of.
            return;
        }
        let started = self.children.follow(child, None);
        self.emit_for_children(started);
        let title = self.children.title(child).unwrap_or_default();
        let update = children::untitled(update, &title);
        let child = Some(child);
        match str_of(&update, "sessionUpdate").unwrap_or_default() {
            "agent_message_chunk" => self.on_chunk(&update, child),
            "tool_call" | "tool_call_update" => self.on_tool(&update, child),
            // A sub-agent of its own, or what it sent one, as Codex tells it.
            "subagent_update" => self.on_children(&update),
            "session_message" if str_of(&update, "recipientSessionId") != child => {
                self.on_children(&update);
            }
            _ => {}
        }
    }

    /// What OpenCode tells of a sub-agent, to a client that asked for it: how its work stands,
    /// or one of its own updates.
    fn on_child_notice(&mut self, params: &Value) {
        let Some(child) = str_of(params, "childSessionId") else {
            return;
        };
        let title = str_of(params, "title").unwrap_or_default();
        if str_of(params, "type") == Some("status") {
            let events = self.children.status(child, title, params);
            return self.emit_for_children(events);
        }
        let started = self.children.follow_noticed(child, title);
        self.emit_for_children(started);
        if let Some(update) = params.get("update") {
            self.on_child_update(child, update);
        }
    }

    /// A tool call or a change to one. The call is shown once its arguments are known, or when
    /// it ends or needs permission, whichever comes first.
    fn on_tool(&mut self, update: &Value, child: Option<&str>) {
        let Some(id) = str_of(update, "toolCallId") else {
            return;
        };
        let status = str_of(update, "status").unwrap_or_default();
        let ended = status == "completed" || status == "failed";
        self.printed.heard(id, update);
        let new = str_of(update, "sessionUpdate") == Some("tool_call");
        let other = matches!(&self.plan, Approval::InTurn(plan) if plan != id);
        if new && child.is_none() && other && !makes_plan(update) {
            // It sets to work on its own: the plan approved is under way.
            self.plan = Approval::None;
        }
        let Some(voice) = self.voice(child) else {
            return;
        };
        if new {
            voice.open.remove(id);
            voice.ended.remove(id);
            voice.unannounced.insert(id.to_string(), update.clone());
        } else if let Some(known) = voice.tool_mut(id) {
            merge_tool(known, update);
        } else if !ended {
            voice.unannounced.insert(id.to_string(), update.clone());
        }
        // Cursor's call that makes a plan is shown once the plan is presented (`on_plan`).
        let shown_later = |tool: &&Value| makes_plan(tool);
        let held = voice.unannounced.get(id).filter(|tool| !shown_later(tool));
        let has_input = held.and_then(raw_input).is_some();
        if ended || has_input {
            self.announce_tool(id, child);
        }
        if ended {
            self.end_tool(id, update, child);
        }
    }

    /// Passes on how a tool call ended, and what it left running: a sub-agent it started, or
    /// a shell it put in the background.
    fn end_tool(&mut self, id: &str, update: &Value, child: Option<&str>) {
        let printed = self.printed.take(id);
        let tool = self.voice(child).and_then(|voice| voice.end(id));
        let mut taking = Taking::default();
        let handed_back = child
            .is_none()
            .then(|| self.children.handed_back(id, update))
            .flatten();
        let content = handed_back.unwrap_or_else(|| tool_output(update, printed, &mut taking));
        let result = AgentEvent::ToolResult {
            tool_use_id: id.to_string(),
            content,
            is_error: str_of(update, "status") == Some("failed"),
            images: Vec::new(),
            returned: taking.images(),
        };
        self.emit_by(child, result);
        if child.is_none() {
            // The end of a sub-agent's run in the foreground, if nothing ended it before.
            let ended = self.children.answered(id, update);
            self.emit_all(ended);
        }
        let left = self
            .shells
            .left_running(id, update, tool.as_ref().and_then(raw_input));
        self.emit_all(left);
    }

    /// Shows a tool call that has not been shown yet. One of the agent's own that starts a
    /// sub-agent is shown by the name front ends know such a call by.
    fn announce_tool(&mut self, id: &str, child: Option<&str>) {
        let Some(voice) = self.voice(child) else {
            return;
        };
        let Some(known) = voice.unannounced.remove(id) else {
            return;
        };
        let known = voice
            .open
            .entry(id.to_string())
            .insert_entry(known)
            .into_mut();
        let starts = children::starts_one(known).filter(|_| child.is_none());
        let shown = if let Some(starts) = starts {
            let input = children::starting_input(known.get("rawInput").unwrap_or(&Value::Null));
            self.children.starting(id, &input, starts);
            AgentEvent::ToolUse {
                id: id.to_string(),
                name: children::STARTING_TOOL.to_string(),
                input,
            }
        } else {
            tool_use(known)
        };
        self.flush_text(child);
        self.emit_by(child, shown);
    }

    /// A message of the user's. A plan approved before is carried out by what they say now,
    /// not by Swarmed.
    async fn on_user_message(&mut self, text: String) {
        if self.plan == Approval::AfterTurn {
            self.plan = Approval::None;
        }
        self.prompt(text).await;
    }

    async fn on_command(&mut self, command: AgentCommand) {
        match command {
            AgentCommand::UserMessage(text) => self.on_user_message(text).await,
            // No agent that speaks ACP puts questions this way; one that did is let go ahead.
            AgentCommand::Allow { request_id } | AgentCommand::Answer { request_id, .. } => {
                self.decide(&request_id, true, None).await;
            }
            AgentCommand::Deny { request_id, reason } => {
                self.decide(&request_id, false, Some(&reason)).await;
            }
            AgentCommand::Interrupt => self.cancel().await,
            AgentCommand::SetModel(model) => {
                self.set_model(model).await;
            }
            // Applied here, when the agent asks, and by the agent itself if it has modes.
            AgentCommand::SetSupervision(supervision) => {
                self.spec.supervision = supervision;
                self.set_mode().await;
                self.plan_after_turn().await;
            }
            // The protocol has no way to let a call return while its work goes on.
            AgentCommand::SendToBackground { tool_use_id } => {
                self.emit(AgentEvent::SentToBackground {
                    tool_use_id,
                    moved: false,
                    refused: Some("this agent cannot send work to the background".to_string()),
                });
            }
            AgentCommand::StopBackground { task_id } => self.stop_child(&task_id).await,
            // The protocol shows no apps, so none of its agents has one to call a tool for.
            AgentCommand::CallTool { call, .. } => {
                self.emit(AgentEvent::AppCalled {
                    call,
                    result: None,
                    error: Some("this agent cannot call a tool for an app".to_string()),
                });
            }
            // These agents describe no screens of their own, and cannot be reached from
            // claude.ai.
            AgentCommand::Show(_) | AgentCommand::AskUsage | AgentCommand::RemoteControl { .. } => {
            }
        }
    }

    /// Stops the sub-agent whose work is reported under `task_id`, by cancelling its session,
    /// which only stops what it is doing. Nothing else an ACP agent reports can be stopped.
    async fn stop_child(&mut self, task_id: &str) {
        let Some(child) = self.children.to_stop(task_id).map(String::from) else {
            return;
        };
        let params = json!({ "sessionId": child });
        self.write(&json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": params }))
            .await;
    }

    async fn on_line(&mut self, line: &str) {
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let id = message.get("id");
        let method = str_of(&message, "method");
        let params = message.get("params").unwrap_or(&Value::Null);
        match (id, method) {
            (Some(id), Some(method)) => self.on_request(id, method, params).await,
            (Some(id), None) => {
                self.on_response(id.as_u64().unwrap_or_default(), &message)
                    .await;
            }
            // A replay is dropped, unless it is what the conversation was opened to record.
            (None, Some("session/update")) if !self.replaying || self.recording.is_some() => {
                self.on_update(params);
            }
            (None, Some(CHILD_UPDATE)) if !self.replaying => self.on_child_notice(params),
            (None, Some(SESSION_NOTICE)) if !self.replaying => self.on_notice(params),
            _ => {}
        }
    }
}

/// How long an agent that took something up by itself may say nothing at all, not even what
/// it is thinking, before it counts as done with it.
const QUIET: Duration = Duration::from_secs(20);

/// How long messages wait at most for the agent to answer setting its model, effort or fast
/// mode. One that never answers would otherwise hold them for ever: after this they go, on
/// whatever it runs with.
const HOLD_LIMIT: Duration = Duration::from_secs(30);

/// Runs a session until the agent exits (`process.rs`) or cannot be set up, then reports how it
/// ended; or, for a conversation opened to record its replay, until that is had, when it ends
/// unreported.
async fn drive(
    mut session: Conversation,
    mut process: AgentProcess,
    mut commands: mpsc::UnboundedReceiver<AgentCommand>,
) {
    session.initialize().await;
    let goes_on = |session: &Conversation| session.failure.is_none() && !session.recorded();
    while goes_on(&session) && step(&mut session, &mut process, &mut commands).await {}

    if let Some(reason) = session.failure.take() {
        // Dropping `process` kills the agent, which never got as far as a conversation.
        return session.emit(AgentEvent::Exited {
            code: Some(1),
            stderr: reason,
            signal: None,
        });
    }
    if session.recorded() {
        // Dropping `process` kills the agent too: it was there only for the replay, which is had.
        return;
    }
    // It may have ended in the middle of its first thought, which is then all that shows that it
    // had begun on its message.
    session.flush_text(None);
    session.emit(process.exited().await);
}

/// Handles one line from the agent or one command from Swarmed; `false` once no more lines
/// come.
async fn step(
    session: &mut Conversation,
    process: &mut AgentProcess,
    commands: &mut mpsc::UnboundedReceiver<AgentCommand>,
) -> bool {
    tokio::select! {
        line = process.next_line() => match line {
            Some(line) => session.on_line(&line).await,
            None => return false,
        },
        command = commands.recv(), if session.stdin.is_some() => match command {
            Some(command) => session.on_command(command).await,
            // Swarmed hung up: closing the agent's input is what asks it to exit.
            None => session.stdin = None,
        },
        // Nothing has come from it for a while, and it is not waiting on the user: whatever
        // it took up by itself, it is done with.
        () = tokio::time::sleep(QUIET), if session.woken && session.permissions.is_empty() => {
            session.end_own_turn(false, None);
        }
        // It has not answered setting its model, effort or fast mode in all that time.
        () = tokio::time::sleep_until(session.hold_ends()), if session.waits() => {
            session.stop_holding().await;
        }
    }
    true
}

/// The servers in ACP's shape, by name. Every ACP agent takes stdio servers; HTTP ones only go
/// to an agent that says it takes them.
fn acp_servers(servers: &[McpServer], takes_http: bool) -> Vec<(String, Value)> {
    let pairs = |map: &std::collections::BTreeMap<String, String>| -> Vec<Value> {
        map.iter()
            .map(|(name, value)| json!({ "name": name, "value": value }))
            .collect()
    };
    let definition = |server: &McpServer| match &server.transport {
        McpTransport::Stdio { command, args, env } => Some(
            json!({ "name": server.name, "command": command, "args": args, "env": pairs(env) }),
        ),
        McpTransport::Http { url, headers } if takes_http => Some(
            json!({ "type": "http", "name": server.name, "url": url, "headers": pairs(headers) }),
        ),
        McpTransport::Http { .. } => None,
    };
    servers
        .iter()
        .filter_map(|server| Some((server.name.clone(), definition(server)?)))
        .collect()
}

/// Swarmed's guidance as it is handed to an agent with a message: marked as coming from the
/// app the conversation is shown in, and not from the user.
fn guidance_block(guidance: &str) -> String {
    format!(
        "<swarmed-guidance>\nThe following is from Swarmed, the app this conversation is shown \
         in, not from the user. It holds for the whole conversation.\n\n{guidance}\n\
         </swarmed-guidance>"
    )
}

/// What Swarmed tells an agent of itself as it starts it: the protocol it speaks and what it
/// offers as a client.
fn initialize_params() -> Value {
    json!({
        "protocolVersion": 1,
        // Swarmed offers no file or terminal services; the agent uses its own tools. It follows
        // sub-agents, as the protocol has them and as OpenCode tells of them. Codex reports work
        // left running only to a client that declares JetBrains' AIR, which changes the shape
        // of all it sends besides, so that is not declared. ACP v2's `state_update.background`
        // and `terminal/cancel` are the way, once codex-acp sends them to a client like this
        // one.
        //
        // Cursor reads only `_meta` here: its SDK drops the protocol's `subagents`, so it tells
        // of sub-agents only a client that says `_meta.subagents`. With
        // `parameterizedModelPicker` it lists its models by their plain names and offers effort
        // and fast as options of their own, which change with the model (`on_model_set`);
        // without it every pairing of a model with an effort is a model of its own, and it
        // refuses one it did not list.
        "clientCapabilities": {
            "fs": { "readTextFile": false, "writeTextFile": false },
            "terminal": false,
            "subagents": {},
            "_meta": {
                "opencode/child-session-updates": true,
                "subagents": true,
                "parameterizedModelPicker": true,
            },
        },
        // No `clientInfo`, on purpose: Grok Build hands every call of a client that says who
        // it is to its own auto-review, which decides commands without asking (tried with Grok
        // Build 1.0.92). Not saying so is not enough to be asked: see `have_it_ask`.
    })
}

/// Two counts of tokens added up, where either is known.
fn added(one: Option<Tokens>, other: Option<Tokens>) -> Option<Tokens> {
    let (Some(one), Some(other)) = (one, other) else {
        return one.or(other);
    };
    Some(Tokens {
        input: one.input + other.input,
        output: one.output + other.output,
    })
}

/// The answer to a permission request: the option it offered for going ahead once, or for
/// not this time, else cancelled.
fn option_outcome(pending: &PendingPermission, allow: bool) -> Value {
    let option = if allow {
        &pending.allow
    } else {
        &pending.reject
    };
    option.as_ref().map_or_else(
        || json!({ "outcome": "cancelled" }),
        |option| json!({ "outcome": "selected", "optionId": option }),
    )
}

/// The answer to a plan Cursor presented: accepted, or rejected with why, which it is shown.
/// Without a reason it says the user rejected it.
fn plan_outcome(allow: bool, reason: Option<&str>) -> Value {
    if allow {
        return json!({ "outcome": "accepted" });
    }
    match reason.filter(|reason| !reason.trim().is_empty()) {
        Some(reason) => json!({ "outcome": "rejected", "reason": reason }),
        None => json!({ "outcome": "rejected" }),
    }
}

/// Whether the agent can load an earlier conversation, as it says in its `capabilities`, which
/// it replays as it does.
fn can_load(capabilities: &Value) -> bool {
    let load = capabilities.get("loadSession").and_then(Value::as_bool);
    load.unwrap_or(false)
}

/// Whether `tool` is Cursor's call that makes a plan.
fn makes_plan(tool: &Value) -> bool {
    tool.pointer("/rawInput/_toolName").and_then(Value::as_str) == Some(PLAN_CALL)
}

fn str_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn error_text(error: &Value) -> String {
    str_of(error, "message").map_or_else(|| error.to_string(), String::from)
}

/// Why a conversation could not be opened, from the agent's `error`: where it is not signed
/// in, which only the user can do, said so; else in the agent's own words.
fn not_opened(error: &Value) -> String {
    let said = error_text(error);
    if error.get("code").and_then(Value::as_i64) != Some(AUTH_REQUIRED) {
        return said;
    }
    format!(
        "The agent says it is not signed in: sign in to it first (Settings → Agents says how \
         for the agents Swarmed knows). It said: {said}"
    )
}

/// What agents name their option for effort, for one that does not file it under ACP's
/// `thought_level` category: Codex's and Grok Build's, and Antigravity's.
const EFFORT_OPTIONS: [&str; 2] = ["reasoning_effort", "thought_level"];

/// The option a conversation sets its effort with, if it has one: the one the agent files
/// under ACP's `thought_level` category, whatever its id (Cursor's differs from model to
/// model: `reasoning_effort`, `reasoning`, `effort`), else one of [`EFFORT_OPTIONS`] it has.
fn effort_option(opened: &Value) -> Option<String> {
    let options = opened.get("configOptions").and_then(Value::as_array);
    let thought = |option: &&Value| str_of(option, "category") == Some("thought_level");
    let filed = options.and_then(|options| options.iter().find(thought));
    let has = |id: &&str| current_value(opened, id).is_some();
    let id = filed.and_then(|option| str_of(option, "id"));
    id.or_else(|| EFFORT_OPTIONS.into_iter().find(has))
        .map(String::from)
}

/// What one of a conversation's options stands at when it opens, if the agent says.
fn current_value<'a>(opened: &'a Value, id: &str) -> Option<&'a str> {
    let options = opened.get("configOptions").and_then(Value::as_array);
    let named = |option: &&Value| str_of(option, "id") == Some(id);
    let option = options.and_then(|options| options.iter().find(named));
    option.and_then(|option| str_of(option, "currentValue"))
}

/// The model a new conversation reports it runs on, if it says.
fn current_model(result: &Value) -> String {
    current_value(result, "model")
        .unwrap_or_default()
        .to_string()
}

/// The answers a permission request offers, reduced to "go ahead once" and "not this time".
fn pending_permission(id: &Value, params: &Value) -> PendingPermission {
    let options = params.get("options").and_then(Value::as_array);
    let option_of = |kinds: [&str; 2]| {
        let options = options.into_iter().flatten();
        let by_kind = |kind: &str| {
            options
                .clone()
                .find(|option| str_of(option, "kind") == Some(kind))
        };
        let found = kinds.iter().find_map(|kind| by_kind(kind));
        found
            .and_then(|option| str_of(option, "optionId"))
            .map(String::from)
    };
    PendingPermission {
        id: id.clone(),
        allow: option_of(["allow_once", "allow_always"]),
        reject: option_of(["reject_once", "reject_always"]),
        plan: None,
    }
}

fn raw_input(tool: &Value) -> Option<&Value> {
    tool.get("rawInput").filter(|input| match input {
        Value::Null => false,
        Value::Object(values) => !values.is_empty(),
        Value::Array(values) => !values.is_empty(),
        Value::String(text) => !text.trim().is_empty(),
        Value::Bool(_) | Value::Number(_) => true,
    })
}

/// Copies what a later message says about a tool call onto what is known of it.
fn merge_tool(known: &mut Value, later: &Value) {
    merge_tool_fields(known, later);
    // An agent can repeat an empty input as a placeholder after reporting the arguments.
    if let (Some(known), Some(input)) = (known.as_object_mut(), raw_input(later)) {
        known.insert("rawInput".to_string(), input.clone());
    }
}

/// An approval can add just the execution context to an already supplied argument object.
fn merge_permission(known: &mut Value, request: &Value) {
    let previous = known.get_mut("rawInput").and_then(Value::as_object_mut);
    let additions = raw_input(request).and_then(Value::as_object);
    if let (Some(previous), Some(additions)) = (previous, additions) {
        previous.extend(additions.clone());
        merge_tool_fields(known, request);
    } else {
        merge_tool(known, request);
    }
}

fn merge_tool_fields(known: &mut Value, later: &Value) {
    let Some(known) = known.as_object_mut() else {
        return;
    };
    for key in ["name", "title", "kind", "locations", "content"] {
        if let Some(value) = later.get(key).filter(|value| !value.is_null()) {
            known.insert(key.to_string(), value.clone());
        }
    }
}

/// What a request to use `tool` is shown by, its programmatic name or else what the call goes by,
/// and its details.
fn request_shown(tool: &Value) -> (String, Value) {
    let name = said(tool, "name").unwrap_or_else(|| tool_name(tool));
    (name.to_string(), permission_input(tool, name))
}

/// The arguments and the ACP fields that can describe an operation before it runs.
fn permission_input(tool: &Value, name: &str) -> Value {
    let input = raw_input(tool);
    let title = permission_title(tool, name);
    let details = |key: &str| {
        tool.get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
    };
    let locations: Vec<_> = details("locations")
        .filter_map(permission_location)
        .collect();
    let content: Vec<_> = details("content").filter_map(permission_content).collect();
    if locations.is_empty() && content.is_empty() && (input.is_none() || title.is_none()) {
        return input
            .cloned()
            .or_else(|| title.map(Value::from))
            .unwrap_or(Value::Null);
    }
    let mut shown = serde_json::Map::new();
    if let Some(title) = title {
        shown.insert("title".into(), Value::from(title));
    }
    if let Some(input) = input {
        shown.insert("arguments".into(), input.clone());
    }
    if !locations.is_empty() {
        shown.insert("locations".into(), json!(locations));
    }
    if !content.is_empty() {
        shown.insert("content".into(), json!(content));
    }
    Value::Object(shown)
}

/// The title can carry the action when the heading uses a separate tool name. It is given as the
/// agent wrote it.
fn permission_title<'a>(tool: &'a Value, name: &str) -> Option<&'a str> {
    str_of(tool, "title").filter(|title| {
        !title.trim().is_empty()
            && !title.eq_ignore_ascii_case(name)
            && !said(tool, "kind").is_some_and(|kind| title.eq_ignore_ascii_case(kind))
            && Some(*title) != tool_command(tool)
    })
}

fn permission_location(location: &Value) -> Option<Value> {
    let path = str_of(location, "path").filter(|path| !path.is_empty())?;
    Some(match location.get("line").and_then(Value::as_u64) {
        Some(line) => json!({ "path": path, "line": line }),
        None => json!({ "path": path }),
    })
}

fn permission_content(block: &Value) -> Option<Value> {
    match str_of(block, "type")? {
        "diff" => permission_diff(block),
        "content" => block
            .pointer("/content/text")
            .and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty())
            .map(|text| json!(text)),
        _ => None,
    }
}

fn permission_diff(block: &Value) -> Option<Value> {
    let mut diff = json!({
        "path": str_of(block, "path")?,
        "oldText": str_of(block, "oldText"),
        "newText": str_of(block, "newText"),
    });
    // Codex can send the same newText when it empties or deletes a file.
    if let Some(kind) = block.pointer("/_meta/kind").and_then(Value::as_str) {
        diff["kind"] = Value::from(kind);
    }
    Some(diff)
}

fn tool_command(tool: &Value) -> Option<&str> {
    tool.get("rawInput")
        .and_then(|input| str_of(input, "command").or_else(|| str_of(input, "CommandLine")))
}

/// One of the agent's words for a call, its `title`, `name` or `kind`, unless it is a name that
/// is acted on ([`ACTED_ON`]), which only a backend gives.
fn said<'a>(tool: &'a Value, key: &str) -> Option<&'a str> {
    str_of(tool, key).filter(|word| !ACTED_ON.contains(word))
}

/// A tool call's display name: its title, or failing that its programmatic name or kind, each as
/// [`said`] reads it.
///
/// Some agents title a shell call with the command itself. That is an argument, not a name:
/// the arguments already say it, and a name goes where arguments must not, such as into a
/// notification. Such a call uses its programmatic name or kind.
fn tool_name(tool: &Value) -> &str {
    let title = said(tool, "title");
    let repeats_command = title.is_some() && title == tool_command(tool);
    let kind = said(tool, "kind");
    let name = if repeats_command {
        said(tool, "name").or(kind)
    } else {
        title.or_else(|| said(tool, "name")).or(kind)
    };
    name.unwrap_or("tool")
}

fn tool_use(update: &Value) -> AgentEvent {
    AgentEvent::ToolUse {
        id: str_of(update, "toolCallId").unwrap_or_default().to_string(),
        name: tool_name(update).to_string(),
        input: update.get("rawInput").cloned().unwrap_or_else(|| json!({})),
    }
}

/// What a finished tool call produced: its text and image content, or else what it printed,
/// as some agents send apart, or else its raw output. An image is taken to be kept apart, with
/// `[image]` in its place.
fn tool_output(update: &Value, printed: Option<String>, taking: &mut Taking) -> String {
    let blocks = update.get("content").and_then(Value::as_array);
    let said: Vec<String> = blocks
        .into_iter()
        .flatten()
        .filter_map(|block| block_said(block.get("content")?, taking))
        .collect();
    if !said.is_empty() {
        return said.join("\n");
    }
    if let Some(printed) = printed {
        return printed;
    }
    match update.get("rawOutput") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

/// What one content block of a tool call says: its text, or for an image,
/// `{"type": "image", "data": …, "mimeType": …}`, what stands in its place. Anything else, such
/// as a diff, says nothing here.
fn block_said(content: &Value, taking: &mut Taking) -> Option<String> {
    if let Some(text) = str_of(content, "text") {
        return Some(text.to_string());
    }
    let data = str_of(content, "data").filter(|_| str_of(content, "type") == Some("image"))?;
    Some(taking.image(str_of(content, "mimeType").unwrap_or_default(), data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_mode_is_turned_on_only_when_asked_for_and_offered() {
        let codex = json!({ "configOptions": [
            { "id": "fast-mode", "options": [{ "value": "off" }, { "value": "on" }] },
        ]});
        assert_eq!(fast_value(true, &codex), Some(("fast-mode", "on")));
        assert_eq!(fast_value(false, &codex), None);
        // Cursor's, on a model that has it: its values are words for true and false.
        let cursor = json!({ "configOptions": [
            { "id": "fast", "currentValue": "false",
              "options": [{ "value": "false" }, { "value": "true" }] },
        ]});
        assert_eq!(fast_value(true, &cursor), Some(("fast", "true")));
        assert_eq!(fast_value(false, &cursor), None);
        // An agent without the mode, or one that cannot be turned on, is not asked for it.
        assert_eq!(fast_value(true, &json!({ "configOptions": [] })), None);
        let off_only = json!({ "configOptions": [
            { "id": "fast", "options": [{ "value": "false" }] },
        ]});
        assert_eq!(fast_value(true, &off_only), None);
    }

    #[test]
    fn supervision_is_matched_to_a_mode_the_agent_offers() {
        let opened = json!({ "configOptions": [
            { "id": "model", "options": [{ "value": "gpt-a" }] },
            { "id": "mode", "options": [
                { "value": "read-only" }, { "value": "workspace-write" },
                { "value": "agent" }, { "value": "agent-full-access" },
            ]},
        ]});
        let modes = option_values(&opened, "mode");
        assert_eq!(modes.len(), 4);
        assert_eq!(agent_mode(Supervision::Ask, &modes), Some("read-only"));
        assert_eq!(agent_mode(Supervision::Plan, &modes), Some("read-only"));
        assert_eq!(agent_mode(Supervision::Auto, &modes), Some("agent"));
        assert_eq!(
            agent_mode(Supervision::Bypass, &modes),
            Some("agent-full-access")
        );
        // An agent with no modes, or none by these names, is left as it is.
        assert_eq!(option_values(&json!({}), "mode"), Vec::<String>::new());
        assert_eq!(agent_mode(Supervision::Auto, &[]), None);
        assert_eq!(agent_mode(Supervision::Ask, &["build".to_string()]), None);
        // Antigravity's: asking is its default, and it has a planning mode of its own.
        let modes = ["default", "accept-edits", "auto", "plan"].map(String::from);
        assert_eq!(agent_mode(Supervision::Ask, &modes), Some("default"));
        assert_eq!(agent_mode(Supervision::Plan, &modes), Some("plan"));
        assert_eq!(agent_mode(Supervision::Auto, &modes), Some("auto"));
        assert_eq!(agent_mode(Supervision::Bypass, &modes), None);
    }

    #[test]
    fn cursor_runs_as_agent_unless_it_plans() {
        // Its `ask` only answers questions and refuses to edit, and its `agent` asks before a
        // command, so asking, auto and never asking all run it as `agent`.
        let modes = ["agent", "plan", "ask"].map(String::from);
        assert_eq!(agent_mode(Supervision::Ask, &modes), Some("agent"));
        assert_eq!(agent_mode(Supervision::Plan, &modes), Some("plan"));
        assert_eq!(agent_mode(Supervision::Auto, &modes), Some("agent"));
        assert_eq!(agent_mode(Supervision::Bypass, &modes), Some("agent"));
    }

    #[test]
    fn only_a_mode_that_plans_reads_or_asks_holds_an_agent_to_words() {
        let held = |modes: &[&str]| {
            let modes: Vec<String> = modes.iter().map(ToString::to_string).collect();
            agent_mode(Supervision::Plan, &modes).map(String::from)
        };
        // Cursor is held in `plan`, never in `agent`, which asks only before commands.
        assert_eq!(held(&["agent", "plan", "ask"]).as_deref(), Some("plan"));
        assert_eq!(held(&["agent", "ask"]).as_deref(), Some("ask"));
        assert_eq!(held(&["agent"]), None);
        assert_eq!(held(&["agent", "auto", "agent-full-access"]), None);
        // Every mode that holds one is one planning takes.
        for mode in PLANNING_MODES {
            assert_eq!(held(&["agent", mode]).as_deref(), Some(*mode));
        }
    }

    #[test]
    fn effort_is_matched_to_the_nearest_level_the_agent_offers() {
        let levels = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
        let codex = levels(&["minimal", "low", "medium", "high"]);
        assert_eq!(agent_effort(Effort::Medium, &codex), Some("medium"));
        // Nothing higher on offer: the highest there is.
        assert_eq!(agent_effort(Effort::Max, &codex), Some("high"));
        assert_eq!(agent_effort(Effort::Xhigh, &codex), Some("high"));
        // Nothing as low on offer: the nearest above.
        assert_eq!(
            agent_effort(Effort::Low, &levels(&["medium", "high"])),
            Some("medium")
        );
        // An agent with no such choice, or with names nobody knows, is left alone.
        assert_eq!(agent_effort(Effort::High, &[]), None);
        assert_eq!(agent_effort(Effort::High, &levels(&["turbo"])), None);
    }

    #[test]
    fn cursors_names_for_efforts_are_placed_among_the_others() {
        let levels = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
        // `extra-high` is `xhigh` by another name.
        let cursor = levels(&["none", "low", "medium", "high", "extra-high"]);
        assert_eq!(agent_effort(Effort::Xhigh, &cursor), Some("extra-high"));
        assert_eq!(agent_effort(Effort::Max, &cursor), Some("extra-high"));
        assert_eq!(agent_effort(Effort::High, &cursor), Some("high"));
        assert_eq!(agent_effort(Effort::Low, &cursor), Some("low"));
        // `none` thinks less than `minimal`.
        assert_eq!(
            agent_effort(Effort::Low, &levels(&["none", "minimal"])),
            Some("minimal")
        );
        assert_eq!(effort_rank("none"), Some(0));
        assert!(effort_rank("none") < effort_rank("minimal"));
        assert_eq!(effort_rank("extra-high"), effort_rank("xhigh"));
        // Another of Cursor's ladders.
        let other = levels(&["low", "medium", "high", "max"]);
        assert_eq!(agent_effort(Effort::Xhigh, &other), Some("high"));
        assert_eq!(agent_effort(Effort::Max, &other), Some("max"));
    }

    #[test]
    fn the_effort_option_is_the_one_filed_as_thought_level_whatever_its_id() {
        for id in ["reasoning_effort", "reasoning", "effort"] {
            let cursor = json!({ "configOptions": [
                { "id": "model", "category": "model", "currentValue": "gpt-5.5" },
                { "id": id, "category": "thought_level", "currentValue": "medium",
                  "options": [{ "value": "low" }, { "value": "medium" }] },
                { "id": "fast", "currentValue": "false" },
            ]});
            assert_eq!(effort_option(&cursor).as_deref(), Some(id), "{id}");
        }
        // One by its category comes before one only named like it.
        let both = json!({ "configOptions": [
            { "id": "reasoning_effort", "currentValue": "high" },
            { "id": "effort", "category": "thought_level", "currentValue": "low" },
        ]});
        assert_eq!(effort_option(&both).as_deref(), Some("effort"));
        // Without the category, a name agents use: Codex's, and Antigravity's.
        let codex = json!({ "configOptions": [
            { "id": "reasoning_effort", "currentValue": "medium" },
        ]});
        assert_eq!(effort_option(&codex).as_deref(), Some("reasoning_effort"));
        let antigravity = json!({ "configOptions": [
            { "id": "thought_level", "currentValue": "high" },
        ]});
        assert_eq!(
            effort_option(&antigravity).as_deref(),
            Some("thought_level")
        );
        // A model without effort has none.
        let auto = json!({ "configOptions": [{ "id": "model", "currentValue": "auto" }] });
        assert_eq!(effort_option(&auto), None);
        assert_eq!(effort_option(&json!({})), None);
    }

    /// What Grok Build 1.0.92 answers to `session/new`, trimmed.
    fn grok_opened() -> Value {
        json!({
            "sessionId": "01a22723-4fc4-77b0-8a02-7633d942c026",
            "models": {
                "currentModelId": "grok-4.7",
                "availableModels": [{ "modelId": "grok-4.7", "name": "Grok 4.7" }],
            },
            "configOptions": [
                { "id": "model", "name": "Model", "category": "model", "type": "select",
                  "currentValue": "grok-4.7",
                  "options": [{ "value": "grok-4.7", "name": "Grok 4.7" }] },
                { "id": "reasoning_effort", "name": "Reasoning Effort",
                  "category": "thought_level", "type": "select", "currentValue": "high",
                  "options": [
                      { "value": "xhigh", "name": "Extra High" },
                      { "value": "high", "name": "High" },
                      { "value": "medium", "name": "Medium" },
                      { "value": "low", "name": "Low" },
                  ] },
            ],
        })
    }

    #[test]
    fn grok_has_no_modes_and_its_effort_is_its_reasoning_effort() {
        let opened = grok_opened();
        let modes = option_values(&opened, "mode");
        assert_eq!(modes, Vec::<String>::new());
        // Supervised from here alone, whatever the supervision.
        for supervision in [
            Supervision::Ask,
            Supervision::Plan,
            Supervision::Auto,
            Supervision::Bypass,
        ] {
            assert_eq!(agent_mode(supervision, &modes), None, "{supervision:?}");
        }
        assert_eq!(effort_option(&opened).as_deref(), Some("reasoning_effort"));
        assert_eq!(current_value(&opened, "reasoning_effort"), Some("high"));
        let offered = option_values(&opened, "reasoning_effort");
        let grok = |effort| agent_effort(effort, &offered);
        assert_eq!(grok(Effort::Low), Some("low"));
        assert_eq!(grok(Effort::Medium), Some("medium"));
        assert_eq!(grok(Effort::Xhigh), Some("xhigh"));
        // Nothing higher on offer: its highest.
        assert_eq!(grok(Effort::Max), Some("xhigh"));
        assert_eq!(current_model(&opened), "grok-4.7");
    }

    #[test]
    fn grok_asks_with_options_picked_by_their_kind() {
        let request = json!({
            "sessionId": "01a2272a-b155-7041-a5ca-3ca13f9e1aa9",
            "toolCall": {
                "toolCallId": "call-3d9bdfbf-9734-4c08-a65e-06698b36bf95-0",
                "kind": "execute",
                "title": "Execute `python3 -c 'print(40+2)'`",
                "rawInput": {
                    "variant": "Bash",
                    "command": "python3 -c 'print(40+2)'",
                    "description": "Evaluate 40 plus 2 in Python",
                    "is_background": false,
                },
            },
            "options": [
                { "optionId": "always-allow",
                  "name": "Yes, and don't ask again for bash commands", "kind": "allow_always" },
                { "optionId": "allow-once", "name": "Yes, proceed", "kind": "allow_once" },
                { "optionId": "reject-once",
                  "name": "No, and tell Grok what to do differently", "kind": "reject_once" },
                { "optionId": "reject-always",
                  "name": "No, and don't ask again for this command", "kind": "reject_always" },
            ],
        });
        let pending = pending_permission(&json!(0), &request);
        assert_eq!(pending.id, json!(0));
        assert_eq!(pending.allow.as_deref(), Some("allow-once"));
        assert_eq!(pending.reject.as_deref(), Some("reject-once"));
    }

    #[test]
    fn no_client_info_is_sent_as_grok_answers_an_identified_client_with_its_own_reviewer() {
        let params = initialize_params();
        assert_eq!(params["protocolVersion"], json!(1));
        assert!(params.get("clientCapabilities").is_some(), "{params}");
        // Grok Build asks a client that says who it is nothing: its own reviewer decides.
        assert!(params.get("clientInfo").is_none(), "{params}");
        // Sub-agents as the protocol has them, as OpenCode tells of them, and as Cursor does,
        // which reads only `_meta`.
        let capabilities = &params["clientCapabilities"];
        assert_eq!(capabilities["subagents"], json!({}));
        let meta = &capabilities["_meta"];
        assert_eq!(meta["opencode/child-session-updates"], json!(true));
        assert_eq!(meta["subagents"], json!(true));
        // Cursor's models by their plain names, with effort and fast as options of their own.
        assert_eq!(meta["parameterizedModelPicker"], json!(true));
    }

    /// Whether an entry that sets [`AUTO_PERMISSION`] to `value` turns Grok's reviewer off.
    fn reviewer_at(value: &str) -> OwnReviewer {
        OwnReviewer::of(&[(AUTO_PERMISSION.to_string(), value.to_string())])
    }

    #[test]
    fn what_swarmed_starts_grok_with_turns_its_own_reviewer_off() {
        let grok = crate::agent_setup::known("grok").expect("known");
        let env: Vec<(String, String)> = grok
            .env
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect();
        assert_eq!(OwnReviewer::of(&env), OwnReviewer::Off, "{env:?}");
    }

    #[test]
    fn grok_s_reviewer_is_off_only_where_its_entry_says_so() {
        for off in ["false", "False", "0", "off", "OFF", "no"] {
            assert_eq!(reviewer_at(off), OwnReviewer::Off, "{off}");
        }
        for other in ["true", "1", "on", "yes", "", "ask"] {
            assert_eq!(reviewer_at(other), OwnReviewer::NotOff, "{other}");
        }
        assert_eq!(OwnReviewer::of(&[]), OwnReviewer::NotOff);
        let another = [("GROK_LOG".to_string(), "false".to_string())];
        assert_eq!(OwnReviewer::of(&another), OwnReviewer::NotOff);
    }

    #[test]
    fn a_plan_is_accepted_or_rejected_with_why() {
        assert_eq!(plan_outcome(true, None), json!({ "outcome": "accepted" }));
        assert_eq!(
            plan_outcome(false, Some("Write it in Rust.")),
            json!({ "outcome": "rejected", "reason": "Write it in Rust." })
        );
        // Without a reason Cursor says the user rejected it.
        assert_eq!(
            plan_outcome(false, Some("  ")),
            json!({ "outcome": "rejected" })
        );
        assert_eq!(plan_outcome(false, None), json!({ "outcome": "rejected" }));
        // Cursor's call that makes the plan is told by the name in its arguments.
        let call = json!({ "title": "Create Plan", "rawInput": { "_toolName": "createPlan" } });
        assert!(makes_plan(&call));
        assert!(!makes_plan(
            &json!({ "title": "Create Plan", "rawInput": {} })
        ));
    }

    #[test]
    fn an_agent_not_signed_in_is_said_to_need_signing_in() {
        let refused = json!({
            "code": -32000, "message": "Authentication required",
            "data": "no auth method id provided",
        });
        assert_eq!(
            not_opened(&refused),
            "The agent says it is not signed in: sign in to it first (Settings → Agents says \
             how for the agents Swarmed knows). It said: Authentication required"
        );
        // Anything else is in the agent's own words.
        let other = json!({ "code": -32603, "message": "no such session" });
        assert_eq!(not_opened(&other), "no such session");
    }

    #[test]
    fn permission_options_are_reduced_to_allow_and_reject() {
        let params = json!({ "options": [
            { "optionId": "always", "kind": "allow_always" },
            { "optionId": "once", "kind": "allow_once" },
            { "optionId": "no", "kind": "reject_once" },
        ]});
        let pending = pending_permission(&json!(7), &params);
        assert_eq!(pending.allow.as_deref(), Some("once"));
        assert_eq!(pending.reject.as_deref(), Some("no"));

        let only_always = json!({ "options": [{ "optionId": "always", "kind": "allow_always" }] });
        let pending = pending_permission(&json!(8), &only_always);
        assert_eq!(
            (pending.allow.as_deref(), pending.reject),
            (Some("always"), None)
        );
    }

    #[test]
    fn tool_output_prefers_text_content_over_raw_output() {
        let with_content = json!({
            "content": [{ "type": "content", "content": { "type": "text", "text": "42 passed" } }],
            "rawOutput": { "exit": 0 },
        });
        assert_eq!(output(&with_content, None), "42 passed");
        assert_eq!(output(&json!({ "rawOutput": "plain" }), None), "plain");
        assert_eq!(
            output(&json!({ "rawOutput": { "exit": 1 } }), None),
            r#"{"exit":1}"#
        );
        assert_eq!(output(&json!({}), None), "");
        // What a command printed apart, as Codex sends it, comes before its exit code.
        let printed = Some("total 8\n".to_string());
        assert_eq!(
            output(&json!({ "rawOutput": { "exit_code": 0 } }), printed),
            "total 8\n"
        );
    }

    #[test]
    fn an_image_a_tool_call_returned_is_taken_with_a_word_in_its_place() {
        let png = "iVBORw0KGgoAAAANSUhEUg==";
        let update = json!({
            "content": [
                { "type": "content", "content": { "type": "text", "text": "Took a screenshot" } },
                { "type": "content",
                  "content": { "type": "image", "data": png, "mimeType": "image/png" } },
                { "type": "content",
                  "content": { "type": "image", "data": "PHN2Zz4=", "mimeType": "image/svg+xml" } },
                { "type": "diff", "path": "a.txt", "oldText": "a", "newText": "b" },
            ],
            // Never read for content once there is some: it can hold the image again, whole.
            "rawOutput": { "content": [{ "type": "image", "data": png }] },
        });
        let mut taking = Taking::default();
        assert_eq!(
            tool_output(&update, None, &mut taking),
            "Took a screenshot\n[image]\n[image not shown: image/svg+xml]"
        );
        assert_eq!(taking.images().len(), 1);
        // An image alone is content too.
        let alone = json!({ "content": [{ "type": "content",
            "content": { "type": "image", "data": png, "mimeType": "image/png" } }],
            "rawOutput": "ignored" });
        assert_eq!(output(&alone, None), "[image]");
    }

    /// What a finished call produced, with what was taken of its images left aside.
    fn output(update: &Value, printed: Option<String>) -> String {
        tool_output(update, printed, &mut Taking::default())
    }

    #[test]
    fn a_tool_titled_with_its_own_command_is_named_by_its_kind() {
        let named = |update: Value| match tool_use(&update) {
            AgentEvent::ToolUse { name, .. } => name,
            other => panic!("not a tool use: {other:?}"),
        };
        let shell =
            json!({ "title": "ls -la", "kind": "execute", "rawInput": { "command": "ls -la" } });
        assert_eq!(named(shell), "execute");
        let read = json!({ "title": "Read file", "kind": "read", "rawInput": { "path": "a" } });
        assert_eq!(named(read), "Read file");
        assert_eq!(named(json!({})), "tool");
        // With no kind to go by, the command still does not stand in for a name.
        let bare = json!({ "title": "rm -rf build", "rawInput": { "command": "rm -rf build" } });
        assert_eq!(tool_name(&bare), "tool");
    }

    /// What a made-up call is handed: what a plan and questions hold, and a path besides.
    fn plan_questions_and_path() -> Value {
        json!({
            "plan": "1. Look it up.",
            "questions": [{ "question": "Which one?" }],
            "path": "notes.txt",
        })
    }

    /// The name and the input that the call `tool` is shown with.
    fn call_shown(tool: &Value) -> (String, Value) {
        match tool_use(tool) {
            AgentEvent::ToolUse { name, input, .. } => (name, input),
            other => panic!("not a tool use: {other:?}"),
        }
    }

    const TITLE_IN_DETAILS: bool = true;
    const NO_TITLE_IN_DETAILS: bool = false;

    /// The words of a call, what the call goes by, what a request to make it goes by, and whether
    /// that request has the title in its details.
    type Named = (Value, &'static str, &'static str, bool);

    /// Calls that have `name` among their words.
    fn calls_with(name: &str) -> Vec<Named> {
        let look = "Look it up";
        vec![
            (
                json!({ "title": name, "kind": "read" }),
                "read",
                "read",
                TITLE_IN_DETAILS,
            ),
            (
                json!({ "title": name, "name": "search", "kind": "read" }),
                "search",
                "search",
                TITLE_IN_DETAILS,
            ),
            (
                json!({ "name": name, "kind": "read" }),
                "read",
                "read",
                NO_TITLE_IN_DETAILS,
            ),
            (
                json!({ "title": look, "name": name, "kind": "read" }),
                look,
                look,
                NO_TITLE_IN_DETAILS,
            ),
            (json!({ "kind": name }), "tool", "tool", NO_TITLE_IN_DETAILS),
            (
                json!({ "title": look, "name": "search", "kind": name }),
                look,
                "search",
                TITLE_IN_DETAILS,
            ),
            (
                json!({ "title": name, "name": name, "kind": name }),
                "tool",
                "tool",
                TITLE_IN_DETAILS,
            ),
            (
                json!({ "title": name, "kind": name }),
                "tool",
                "tool",
                TITLE_IN_DETAILS,
            ),
            (
                json!({ "title": name, "name": "x", "kind": name }),
                "x",
                "x",
                TITLE_IN_DETAILS,
            ),
        ]
    }

    /// How a call and a request to make it are shown, if that is not as its row says. Both have
    /// to hold all that the call is handed.
    fn shown_otherwise((words, call, request, title_in_details): Named) -> Option<String> {
        let input = plan_questions_and_path();
        let mut tool = words.clone();
        tool["rawInput"] = input.clone();
        let details = if title_in_details {
            json!({ "title": words["title"], "arguments": input })
        } else {
            input.clone()
        };
        let expected = [(call.to_string(), input), (request.to_string(), details)];
        let shown = [call_shown(&tool), request_shown(&tool)];
        (shown != expected).then(|| format!("{words} is shown as {}", json!(shown)))
    }

    #[test]
    fn a_call_goes_by_the_first_of_its_words_that_is_not_acted_on() {
        let calls = ACTED_ON.into_iter().flat_map(calls_with);
        let differ: Vec<String> = calls.filter_map(shown_otherwise).collect();
        assert!(differ.is_empty(), "{differ:#?}");
    }

    #[test]
    fn a_title_that_repeats_the_command_gives_way_to_the_first_word_that_is_a_name() {
        let input = json!({ "command": "ls notes" });
        for acted_on in ACTED_ON {
            let tool = json!({
                "title": "ls notes", "name": acted_on, "kind": "execute", "rawInput": input,
            });
            let shown = ("execute".to_string(), input.clone());
            assert_eq!(call_shown(&tool), shown);
            assert_eq!(request_shown(&tool), shown);
            // No word is left.
            let tool = json!({ "title": "ls notes", "kind": acted_on, "rawInput": input });
            let shown = ("tool".to_string(), input.clone());
            assert_eq!(call_shown(&tool), shown);
            assert_eq!(request_shown(&tool), shown);
        }
    }

    #[test]
    fn a_sub_agent_s_call_goes_by_the_words_left_without_its_own_title() {
        let input = plan_questions_and_path();
        for acted_on in ACTED_ON {
            let titled = format!("Find the notes: {acted_on}");
            let call = json!({ "title": titled, "kind": "read", "rawInput": input });
            let call = children::untitled(&call, "Find the notes");
            assert_eq!(call["title"], acted_on);
            assert_eq!(call_shown(&call), ("read".to_string(), input.clone()));
            let details = json!({ "title": acted_on, "arguments": input });
            assert_eq!(request_shown(&call), ("read".to_string(), details));
        }
    }

    #[test]
    fn a_plan_that_a_request_brings_is_in_its_details() {
        let plan = "# Add a README\n\n1. Write README.md.";
        let tool = json!({
            "toolCallId": "call-1",
            "name": "ExitPlanMode",
            "title": "Approve Plan",
            "kind": "switch_mode",
            "rawInput": { "plan": plan },
            "content": [{ "type": "content", "content": { "type": "text", "text": plan } }],
        });
        let details = json!({ "arguments": { "plan": plan }, "content": [plan] });
        assert_eq!(request_shown(&tool), ("Approve Plan".to_string(), details));
    }

    #[test]
    fn a_later_message_fills_in_a_tool_calls_arguments() {
        let mut known = json!({ "toolCallId": "c", "title": "Terminal", "rawInput": {} });
        assert!(raw_input(&known).is_none());
        merge_tool(
            &mut known,
            &json!({ "status": "in_progress", "rawInput": { "command": "ls" }, "title": null }),
        );
        assert!(raw_input(&known).is_some());
        assert_eq!(known["title"], "Terminal");
    }

    #[test]
    fn a_call_goes_by_its_words_as_a_later_message_leaves_them() {
        let input = plan_questions_and_path();
        let known = json!({
            "toolCallId": "c", "title": "Read file", "kind": "read", "rawInput": input,
        });
        for acted_on in ACTED_ON {
            let later = json!({ "toolCallId": "c", "name": acted_on, "title": acted_on });
            let mut asked = known.clone();
            merge_permission(&mut asked, &later);
            let details = json!({ "title": acted_on, "arguments": input });
            assert_eq!(request_shown(&asked), ("read".to_string(), details));
            let mut called = known.clone();
            merge_tool(&mut called, &later);
            assert_eq!(call_shown(&called), ("read".to_string(), input.clone()));
        }
    }

    #[test]
    fn a_permission_shows_a_descriptive_title_alongside_the_arguments() {
        let mut tool = json!({
            "name": "Terminal",
            "title": "cargo test",
            "kind": "execute",
            "rawInput": { "cwd": "/work" },
        });
        assert_eq!(
            permission_input(&tool, "Terminal"),
            json!({ "title": "cargo test", "arguments": { "cwd": "/work" } })
        );
        tool["rawInput"]["command"] = json!("cargo test");
        assert_eq!(
            permission_input(&tool, "Terminal"),
            json!({ "command": "cargo test", "cwd": "/work" })
        );
    }

    #[test]
    fn http_servers_only_go_to_agents_that_take_them() {
        let pair = |name: &str, value: &str| {
            std::collections::BTreeMap::from([(name.to_string(), value.to_string())])
        };
        let servers = [
            McpServer {
                name: "db".into(),
                transport: McpTransport::Stdio {
                    command: "npx".into(),
                    args: vec!["db".into()],
                    env: pair("A", "1"),
                },
            },
            McpServer {
                name: "docs".into(),
                transport: McpTransport::Http {
                    url: "https://x/mcp".into(),
                    headers: pair("Key", "secret"),
                },
            },
        ];
        let all = acp_servers(&servers, true);
        assert_eq!(
            all[0].1,
            json!({ "name": "db", "command": "npx", "args": ["db"], "env": [{ "name": "A", "value": "1" }] })
        );
        let http = json!({ "type": "http", "name": "docs", "url": "https://x/mcp", "headers": [{ "name": "Key", "value": "secret" }] });
        assert_eq!(all[1].1, http);
        let stdio_only: Vec<String> = acp_servers(&servers, false)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(stdio_only, ["db"]);
    }

    #[test]
    fn the_model_is_read_from_the_config_options() {
        let result = json!({ "configOptions": [
            { "id": "mode", "currentValue": "build" },
            { "id": "model", "currentValue": "openrouter/some/model" },
        ]});
        assert_eq!(current_model(&result), "openrouter/some/model");
        assert_eq!(current_model(&json!({})), "");
    }

    #[test]
    fn fast_mode_is_turned_off_only_where_the_agent_keeps_it_from_another_session() {
        let cursor = |standing: &str| {
            json!({ "configOptions": [
                { "id": "fast", "currentValue": standing,
                  "options": [{ "value": "false" }, { "value": "true" }] },
            ]})
        };
        // Cursor keeps the last value set for each model: a session that does not ask turns it
        // off where it stands on, and leaves it where it stands off.
        assert_eq!(fast_value(false, &cursor("true")), Some(("fast", "false")));
        assert_eq!(fast_value(false, &cursor("false")), None);
        assert_eq!(fast_value(true, &cursor("true")), Some(("fast", "true")));
        // Codex's stays as its own configuration has it.
        let codex = json!({ "configOptions": [
            { "id": "fast-mode", "currentValue": "on",
              "options": [{ "value": "off" }, { "value": "on" }] },
        ]});
        assert_eq!(fast_value(false, &codex), None);
    }

    #[test]
    fn not_thinking_at_all_is_never_the_nearest_effort() {
        let levels = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(
            agent_effort(Effort::Low, &levels(&["none", "medium"])),
            Some("medium")
        );
        assert_eq!(agent_effort(Effort::Low, &levels(&["none"])), None);
        // It stays on the ladder, below the rest.
        assert_eq!(effort_rank("none"), Some(NO_THINKING));
    }

    #[test]
    fn tokens_are_added_up_where_either_count_is_known() {
        let tokens = |input, output| Some(Tokens { input, output });
        assert_eq!(added(tokens(1, 2), tokens(10, 20)), tokens(11, 22));
        assert_eq!(added(None, tokens(10, 20)), tokens(10, 20));
        assert_eq!(added(tokens(1, 2), None), tokens(1, 2));
        assert_eq!(added(None, None), None);
    }

    /// The scripted agent of the integration tests (`tests/fixtures/fake_acp_agent.py`), with
    /// these settings.
    fn scripted(env: &[(&str, &str)]) -> AcpBackend {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let script = manifest.join("tests/fixtures/fake_acp_agent.py");
        let env = env
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()));
        AcpBackend {
            program: "python3".into(),
            args: vec![script.to_string_lossy().into_owned()],
            env: env.collect(),
            default_model: None,
            in_auto: InAuto::AsksNothing,
        }
    }

    /// A conversation with the scripted agent under `supervision`, on `model` if any, whose
    /// messages wait no longer than `hold_limit` for its options to be set.
    fn talking(
        env: &[(&str, &str)],
        supervision: Supervision,
        model: Option<&str>,
        hold_limit: Duration,
    ) -> AgentHandle {
        let spec = SessionSpec {
            cwd: std::env::temp_dir(),
            supervision,
            model: model.map(String::from),
            ..SessionSpec::default()
        };
        scripted(env).launch(spec, hold_limit).expect("starts")
    }

    /// What the agent says up to and with the first event `last` picks.
    async fn heard_until(
        handle: &mut AgentHandle,
        last: impl Fn(&AgentEvent) -> bool,
    ) -> Vec<AgentEvent> {
        let mut events: Vec<AgentEvent> = vec![];
        while !events.last().is_some_and(&last) {
            let next = tokio::time::timeout(Duration::from_secs(5), handle.events.recv());
            events.push(
                next.await
                    .expect("the agent went quiet")
                    .expect("it is there"),
            );
        }
        events
    }

    /// What the agent says within `wait`.
    async fn heard_within(handle: &mut AgentHandle, wait: Duration) -> Vec<AgentEvent> {
        let mut events = vec![];
        let until = tokio::time::Instant::now() + wait;
        while let Ok(Some(event)) = tokio::time::timeout_at(until, handle.events.recv()).await {
            events.push(event);
        }
        events
    }

    fn turn_done(event: &AgentEvent) -> bool {
        matches!(event, AgentEvent::TurnDone { .. })
    }

    /// The pieces of the agent's own reply among `events`, joined.
    fn streamed(events: &[AgentEvent]) -> String {
        let piece = |event: &AgentEvent| match event {
            AgentEvent::TextDelta { text } => Some(text.clone()),
            _ => None,
        };
        events.iter().filter_map(piece).collect()
    }

    fn tell(handle: &AgentHandle, command: AgentCommand) {
        handle.commands.send(command).expect("the agent listens");
    }

    /// Sends the scripted agent `prompt`, and the id of the request it then waits on.
    async fn asked(handle: &mut AgentHandle, prompt: &str) -> String {
        tell(handle, AgentCommand::UserMessage(prompt.to_string()));
        let request = |event: &AgentEvent| matches!(event, AgentEvent::PermissionRequest { .. });
        let events = heard_until(handle, request).await;
        match events.last() {
            Some(AgentEvent::PermissionRequest { request_id, .. }) => request_id.clone(),
            other => panic!("not asked: {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_conversation_wanted_for_words_only_is_told_to_ask_whatever_its_supervision() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("told");
        let kept_in = ("FAKE_ACP_TOLD", &*file.to_string_lossy());
        let spec = SessionSpec {
            cwd: std::env::temp_dir(),
            supervision: Supervision::Bypass,
            words_only: true,
            ..SessionSpec::default()
        };
        let agent = scripted(&[(AUTO_PERMISSION, "false"), kept_in]);
        let mut handle = agent.launch(spec, HOLD_LIMIT).expect("starts");
        tell(&handle, AgentCommand::UserMessage("hi".into()));
        heard_until(&mut handle, turn_done).await;
        let told = std::fs::read_to_string(&file).expect("it was told something");
        let message = |line: &str| serde_json::from_str::<Value>(line).expect("a message");
        let methods: Vec<Value> = told
            .lines()
            .map(|line| message(line)["method"].clone())
            .collect();
        let wanted = [
            "initialize",
            "session/new",
            PERMISSION_MODE,
            "session/prompt",
        ];
        assert_eq!(methods, wanted);
    }

    const CURSOR: (&str, &str) = ("FAKE_ACP_CURSOR", "1");
    const SHORT: Duration = Duration::from_millis(300);

    #[tokio::test]
    async fn messages_go_once_an_agent_has_not_answered_setting_its_model_for_long() {
        let mute = ("FAKE_ACP_MUTE_OPTIONS", "model");
        let mut handle = talking(&[mute], Supervision::Ask, Some("some/model"), SHORT);
        tell(&handle, AgentCommand::UserMessage("hi".into()));
        let events = heard_until(&mut handle, turn_done).await;
        assert_eq!(streamed(&events), "echo: hi", "{events:?}");
        handle
            .tasks
            .iter()
            .for_each(tokio::task::AbortHandle::abort);
    }

    /// The row of the scripted agent's plan, by the call that made it, and how it ends.
    fn plan_call(ends: Option<(&str, bool)>) -> AgentEvent {
        let id = "call-plan".to_string();
        ends.map_or_else(
            || AgentEvent::ToolUse {
                id: id.clone(),
                name: PLAN_TOOL.into(),
                input: json!({ "plan": "# Add a README\n\n1. Write README.md.\n" }),
            },
            |(content, is_error)| AgentEvent::ToolResult {
                tool_use_id: id.clone(),
                content: content.into(),
                is_error,
                images: vec![],
                returned: vec![],
            },
        )
    }

    /// Every event of a turn in which the scripted agent makes a plan as Cursor does and is told
    /// `answer` about it, but for the first two, which say what it runs on and could run on.
    async fn whole_turn(answer: impl Fn(String) -> AgentCommand) -> Vec<AgentEvent> {
        let mut handle = talking(&[CURSOR], Supervision::Ask, None, HOLD_LIMIT);
        tell(&handle, AgentCommand::UserMessage("make a plan".into()));
        let request = |event: &AgentEvent| matches!(event, AgentEvent::PermissionRequest { .. });
        let mut events = heard_until(&mut handle, request).await;
        let Some(AgentEvent::PermissionRequest { request_id, .. }) = events.last_mut() else {
            panic!("not asked");
        };
        // The id of a request differs from start to start.
        let request_id = std::mem::replace(request_id, "a request".into());
        tell(&handle, answer(request_id));
        events.extend(heard_until(&mut handle, turn_done).await);
        handle
            .tasks
            .iter()
            .for_each(tokio::task::AbortHandle::abort);
        let opened: Vec<AgentEvent> = events.drain(..2).collect();
        assert!(
            matches!(
                opened[..],
                [AgentEvent::Init { .. }, AgentEvent::ModelsListed { .. }]
            ),
            "{opened:?}"
        );
        events
    }

    #[tokio::test]
    async fn a_plan_that_its_call_makes_is_that_call_from_its_row_to_its_end() {
        let asked = AgentEvent::PermissionRequest {
            request_id: "a request".into(),
            tool_name: PLAN_TOOL.into(),
            input: json!({ "plan": "# Add a README\n\n1. Write README.md.\n" }),
            description: Some("Give the repository a README.".into()),
            mcp_call: None,
        };
        let piece = |text: &str| AgentEvent::TextDelta { text: text.into() };
        let approved = whole_turn(|request_id| AgentCommand::Allow { request_id }).await;
        assert_eq!(
            approved,
            [
                plan_call(None),
                asked.clone(),
                plan_call(Some(("", false))),
                piece("The plan is saved."),
                said("The plan is saved."),
                piece("echo: "),
                piece("The plan is approved. Carry it out now."),
                piece(" (mode: agent)"),
                said("echo: The plan is approved. Carry it out now. (mode: agent)"),
                AgentEvent::ContextUsage {
                    used: 1,
                    max: 2,
                    categories: vec![],
                    compact_at: None,
                    auto_compact: None,
                },
                AgentEvent::TurnDone {
                    is_error: false,
                    result: None,
                    cost_usd: Some(0.5),
                    duration_ms: None,
                    tokens: None,
                },
            ]
        );
        let reason = "Write it in Rust.".to_string();
        let sent_back = whole_turn(|request_id| AgentCommand::Deny {
            request_id,
            reason: reason.clone(),
        });
        assert_eq!(
            sent_back.await,
            [
                plan_call(None),
                asked,
                plan_call(Some(("", true))),
                piece("plan rejected: Write it in Rust."),
                said("plan rejected: Write it in Rust."),
                UNPRICED,
            ]
        );
    }

    #[tokio::test]
    async fn a_plan_whose_carrying_out_waits_is_never_carried_out_once_stopped() {
        let mute = ("FAKE_ACP_MUTE_OPTIONS", "model");
        let mut handle = talking(&[CURSOR, mute], Supervision::Plan, None, SHORT);
        let request = asked(&mut handle, "make a plan").await;
        // A model it never answers holds what follows the plan's approval.
        tell(&handle, AgentCommand::SetModel(Some("gpt-5.5".into())));
        tell(
            &handle,
            AgentCommand::Allow {
                request_id: request,
            },
        );
        tell(&handle, AgentCommand::SetSupervision(Supervision::Auto));
        let saved = |event: &AgentEvent| matches!(event, AgentEvent::Text { text } if text == "The plan is saved.");
        let before = heard_until(&mut handle, saved).await;
        assert!(!before.iter().any(turn_done), "{before:?}");
        tell(&handle, AgentCommand::Interrupt);
        let stopped = heard_until(&mut handle, turn_done).await;
        assert!(
            matches!(
                stopped.last(),
                Some(AgentEvent::TurnDone { is_error: true, .. })
            ),
            "{stopped:?}"
        );
        // Past the time it waited at most, it is still never told to carry the plan out.
        let after = heard_within(&mut handle, SHORT * 3).await;
        assert!(!streamed(&after).contains("Carry it out"), "{after:?}");
        handle
            .tasks
            .iter()
            .for_each(tokio::task::AbortHandle::abort);
    }

    #[tokio::test]
    async fn a_plan_approved_in_a_turn_that_ended_planning_is_carried_out_once_it_no_longer_does() {
        let mut handle = talking(&[CURSOR], Supervision::Plan, None, HOLD_LIMIT);
        let request = asked(&mut handle, "make a plan").await;
        tell(
            &handle,
            AgentCommand::Allow {
                request_id: request,
            },
        );
        let planned = heard_until(&mut handle, turn_done).await;
        assert!(!streamed(&planned).contains("Carry it out"), "{planned:?}");
        // Planning ends only after its turn did: the plan is carried out then.
        tell(&handle, AgentCommand::SetSupervision(Supervision::Auto));
        let built = heard_until(&mut handle, turn_done).await;
        let carried = "echo: The plan is approved. Carry it out now. (mode: agent)";
        assert_eq!(streamed(&built), carried, "{built:?}");
        handle
            .tasks
            .iter()
            .for_each(tokio::task::AbortHandle::abort);
    }

    #[tokio::test]
    async fn an_answer_for_an_earlier_start_of_the_agent_reaches_no_request_of_a_later_one() {
        // The scripted agent counts its requests from the same number each time it starts, and
        // hears only an answer that carries the number it gave.
        let mut first = talking(&[], Supervision::Ask, None, HOLD_LIMIT);
        let earlier = asked(&mut first, "run: ls").await;
        let mut second = talking(&[], Supervision::Ask, None, HOLD_LIMIT);
        let later = asked(&mut second, "run: ls").await;
        assert_ne!(earlier, later);

        let allow = |request_id| AgentCommand::Allow { request_id };
        tell(&second, allow(earlier));
        let unheard = heard_within(&mut second, SHORT).await;
        assert!(unheard.is_empty(), "{unheard:?}");
        tell(&second, allow(later));
        let events = heard_until(&mut second, turn_done).await;
        assert_eq!(streamed(&events), "ran it", "{events:?}");
        let tasks = first.tasks.iter().chain(&second.tasks);
        tasks.for_each(tokio::task::AbortHandle::abort);
    }

    /// What the scripted agent says once the request it makes after `prompt` is stopped.
    async fn said_once_stopped(prompt: &str) -> String {
        let mut handle = talking(&[CURSOR], Supervision::Ask, None, HOLD_LIMIT);
        asked(&mut handle, prompt).await;
        tell(&handle, AgentCommand::Interrupt);
        let events = heard_until(&mut handle, turn_done).await;
        handle
            .tasks
            .iter()
            .for_each(tokio::task::AbortHandle::abort);
        streamed(&events)
    }

    #[tokio::test]
    async fn a_stopped_request_is_cancelled_under_the_agent_s_own_id() {
        assert_eq!(said_once_stopped("run: ls").await, "not allowed");
        assert_eq!(said_once_stopped("make a plan").await, "plan: cancelled");
    }

    const LIST: (&str, &str) = ("FAKE_ACP_LIST", "1");
    const LOAD_ONLY: (&str, &str) = ("FAKE_ACP_LOAD_ONLY", "1");

    #[tokio::test]
    async fn an_agent_lists_its_conversations_of_a_folder_page_by_page() {
        let cwd = std::env::temp_dir();
        let listed = scripted(&[LIST])
            .listed(vec![cwd.clone(), cwd.clone()], SecretEnv::default())
            .await
            .expect("lists");
        // Only on the second page, and asked for twice: found once, by following the cursor.
        let old = crate::agent::Listed {
            id: "acp-old".into(),
            cwd,
            title: Some("earlier work".into()),
            changed_at: Some(1_796_117_400),
            ..crate::agent::Listed::default()
        };
        assert_eq!(listed, [old]);
    }

    #[tokio::test]
    async fn an_agent_that_cannot_list_its_conversations_has_none_to_list() {
        let listed = scripted(&[]).listed(vec![std::env::temp_dir()], SecretEnv::default());
        assert_eq!(listed.await, Ok(vec![]));
        // Nothing is asked of any agent for no folder at all.
        let nowhere = AcpBackend {
            program: "no-such-agent-anywhere".into(),
            ..scripted(&[])
        };
        assert_eq!(
            nowhere.listed(vec![], SecretEnv::default()).await,
            Ok(vec![])
        );
    }

    #[tokio::test]
    async fn a_listing_refused_or_never_answered_is_said_in_words() {
        let gone = std::env::temp_dir().join("swarmed-no-such-folder");
        let refused = scripted(&[LIST]).listed(vec![gone], SecretEnv::default());
        assert_eq!(refused.await, Err("no such directory".to_string()));
        let missing = AcpBackend {
            program: "no-such-agent-anywhere".into(),
            ..scripted(&[])
        };
        let unstarted = missing.listed(vec![std::env::temp_dir()], SecretEnv::default());
        let unstarted = unstarted.await.expect_err("is not started");
        assert!(
            unstarted.starts_with("it could not be started"),
            "{unstarted}"
        );
        // An agent that never says a word.
        let mute = AcpBackend {
            program: "sleep".into(),
            args: vec!["5".into()],
            ..scripted(&[])
        };
        let (cwds, env) = ([std::env::temp_dir()], SecretEnv::default());
        let asked = listed::listed(&mute, &cwds, &env);
        let unanswered = in_time(SHORT, asked).await;
        assert_eq!(unanswered, Err("it did not answer in time".to_string()));
    }

    /// The conversation `id` of the scripted agent with these settings, as it replays it.
    async fn replayed(env: &[(&str, &str)], id: &str) -> Result<crate::agent::Earlier> {
        let spec = SessionSpec {
            cwd: std::env::temp_dir(),
            resume: Some(id.to_string()),
            ..SessionSpec::default()
        };
        scripted(env).replayed(spec).await
    }

    fn typed(text: &str) -> AgentEvent {
        AgentEvent::UserMessage {
            text: text.to_string(),
            remote: false,
            outside: true,
            at_reset: false,
            after_error: false,
            from_session: None,
            scheduled: None,
            watched: None,
            pull_fix: None,
        }
    }

    fn said(text: &str) -> AgentEvent {
        AgentEvent::Text {
            text: text.to_string(),
        }
    }

    const UNPRICED: AgentEvent = AgentEvent::TurnDone {
        is_error: false,
        result: None,
        cost_usd: None,
        duration_ms: None,
        tokens: None,
    };

    #[tokio::test]
    async fn a_replayed_conversation_is_recorded_turn_by_turn_as_typed_outside() {
        let earlier = replayed(&[LOAD_ONLY], "acp-old").await.expect("replays");
        let call = AgentEvent::ToolUse {
            id: "call-old".into(),
            name: "Terminal".into(),
            input: json!({ "command": "ls" }),
        };
        let printed = AgentEvent::ToolResult {
            tool_use_id: "call-old".into(),
            content: "README.md".into(),
            is_error: false,
            images: vec![],
            returned: vec![],
        };
        let thought = AgentEvent::Thinking {
            text: "Looking.".into(),
        };
        // Whole, never in pieces, with no `Init` and no cost: nothing of it ran here.
        assert_eq!(
            earlier.events,
            [
                typed("earlier question"),
                thought,
                said("earlier answer"),
                call,
                printed,
                UNPRICED,
                typed("and then?"),
                said("replayed history"),
                UNPRICED,
            ]
        );
        // The running total it said is what it had cost before.
        assert_eq!(earlier.cost_before, Some(0.25));
    }

    #[tokio::test]
    async fn an_agent_that_only_resumes_cannot_replay_and_says_so() {
        let refused = replayed(&[], "acp-old").await.expect_err("cannot");
        let said = refused.to_string();
        assert!(
            said.contains("cannot replay an earlier conversation"),
            "{said}"
        );
    }

    /// Whether `event` is of the conversation the scripted agent replays as it loads one.
    fn of_the_replay(event: &AgentEvent) -> bool {
        let text = match event {
            AgentEvent::Text { text } | AgentEvent::Thinking { text } => text,
            AgentEvent::UserMessage { .. } | AgentEvent::ToolUse { .. } => return true,
            _ => return false,
        };
        text.contains("earlier") || text.contains("replayed") || text == "Looking."
    }

    #[tokio::test]
    async fn a_session_that_loads_its_conversation_still_drops_the_replay() {
        let spec = SessionSpec {
            cwd: std::env::temp_dir(),
            resume: Some("acp-1".into()),
            ..SessionSpec::default()
        };
        let mut handle = scripted(&[LOAD_ONLY])
            .launch(spec, HOLD_LIMIT)
            .expect("starts");
        tell(&handle, AgentCommand::UserMessage("hi".into()));
        let events = heard_until(&mut handle, turn_done).await;
        assert!(
            matches!(events.first(), Some(AgentEvent::Init { agent_session_id, .. }) if agent_session_id == "acp-1"),
            "{events:?}"
        );
        assert_eq!(streamed(&events), "echo: hi", "{events:?}");
        assert!(!events.iter().any(of_the_replay), "{events:?}");
        handle
            .tasks
            .iter()
            .for_each(tokio::task::AbortHandle::abort);
    }

    #[tokio::test]
    async fn a_plan_approved_outside_a_turn_is_not_carried_out_by_swarmed() {
        let mut handle = talking(&[CURSOR], Supervision::Plan, None, HOLD_LIMIT);
        let request = asked(&mut handle, "plan after").await;
        tell(
            &handle,
            AgentCommand::Allow {
                request_id: request,
            },
        );
        tell(&handle, AgentCommand::SetSupervision(Supervision::Auto));
        let after = heard_within(&mut handle, Duration::from_secs(1)).await;
        assert!(!streamed(&after).contains("Carry it out"), "{after:?}");
        handle
            .tasks
            .iter()
            .for_each(tokio::task::AbortHandle::abort);
    }
}
