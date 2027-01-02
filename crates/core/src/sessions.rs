//! Agent sessions: creating them, running them, and keeping what they said. How a message gets to
//! an agent that may end, be stopped or be started again meanwhile is in `sessions/handover.rs`.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::AbortHandle;

use crate::account_usage::{UsageHeard, seconds_now};
use crate::accounts::{AccountChoice, claude_dirs_in};
use crate::agent::{
    AgentBackend, AgentCommand, AgentEvent, Answering, Auth, BackgroundState, Effort, PLAN_TOOL,
    SessionSpec, Supervision,
};
use crate::agent_upkeep::reading::listed;
use crate::agents::DEFAULT_AGENT;
use crate::apps;
use crate::background::{self, BackgroundCount};
use crate::browser::{self, AgentBrowser};
use crate::builtin_mcp::{self, RepoloreUse};
use crate::chats;
use crate::checkpoints;
use crate::commands::SlashCommand;
use crate::compacting;
use crate::continuation;
use crate::deciding::{DecidedBy, Holder};
use crate::devices::DeviceIds;
use crate::devices::agents::{self as device_agents, AgentDevices};
use crate::error::{Error, Result};
use crate::git::Head;
use crate::git_hooks::GitHooks;
use crate::github_mentions;
use crate::groups;
use crate::marks::{Mark, MarkColour};
use crate::mcp::{McpServer, McpTransport};
use crate::memories;
use crate::own_config::Where;
use crate::paths::{ClaudeDirs, Paths};
use crate::queue::{self, Queues};
use crate::rewind;
use crate::secrets::SecretEnv;
use crate::server_name::ServerName;
use crate::settings::Settings;
use crate::store::{Store, Task};
use crate::switching;
use crate::terminal::Terminals;
use crate::toolserver::{
    SESSION_ENV, SHOW_HTML_FOR_CLAUDE, SOCKET_ENV, TOOL_SERVER_ARG, VIEW_SPOOL_ENV, take_views,
};
use crate::{
    Core, PullFix, Scheduled, Watched, elsewhere, git, lock, mcp_pool, outside, parents, peers,
    publish, remote, repo_servers, returned, roles, snooze, views,
};

mod handover;
mod waiting;

pub(crate) use handover::{Brought, Reached, Turn, in_a_command, send_text};

/// How long a session title derived from the first message may be.
/// What stands above the user's rules where an agent reads them.
const RULES_HEADING: &str = "The user has set these rules. They apply to everything you do and \
write in this session, and come before your own defaults:";

/// Where, in the data directory, each session has a folder for what its agent is handed as a
/// file and nobody else may read.
const PRIVATE_DIR: &str = "run/agents";

/// How long an agent that was stopped has to go by itself before it is killed. Closing its
/// input asks it to; one that carries on regardless would write into a worktree that is
/// being removed, or wait for ever on an answer nobody will give.
const GRACE: Duration = Duration::from_secs(3);

/// How many of the latest messages sent to an agent are kept, to tell them from messages it
/// says back that were typed elsewhere.
const SENT_KEPT: usize = 32;

const TITLE_CHARS: usize = 60;
/// How long a title the user typed may be.
const MAX_TITLE_CHARS: usize = 120;

/// What a session is doing, as far as the last recorded event tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    /// Waiting for the next message.
    Idle,
    /// A turn is running.
    Working,
    /// A permission request is waiting for a decision, or a site the task's browser held a
    /// navigation to waits for the user's answer.
    Waiting,
    /// The agent process ended with an error.
    Errored,
}

impl SessionStatus {
    /// The value stored in the database and shown to the user.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Working => "working",
            Self::Waiting => "waiting",
            Self::Errored => "errored",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "working" => Self::Working,
            "waiting" => Self::Waiting,
            "errored" => Self::Errored,
            _ => Self::Idle,
        }
    }

    /// The status an event leads to, or `None` if it changes nothing. `waiting` says whether a
    /// permission request is still open once the event has happened.
    pub(crate) fn after(event: &AgentEvent, waiting: bool) -> Option<Self> {
        match event {
            AgentEvent::UserMessage { .. } => Some(Self::Working),
            AgentEvent::HelperState { waiting } => Some(Self::busy(*waiting)),
            AgentEvent::Text { .. }
            | AgentEvent::Thinking { .. }
            | AgentEvent::ToolUse { .. }
            | AgentEvent::ToolResult { .. }
            | AgentEvent::PermissionRequest { .. }
            | AgentEvent::PermissionAnswered { .. }
            | AgentEvent::PermissionWithdrawn { .. } => Some(Self::busy(waiting)),
            AgentEvent::TurnDone { .. }
            | AgentEvent::Exited {
                code: None | Some(0),
                signal: None,
                ..
            } => Some(Self::Idle),
            AgentEvent::Exited { .. } => Some(Self::Errored),
            AgentEvent::Init { .. }
            | AgentEvent::Renamed { .. }
            | AgentEvent::Marked { .. }
            | AgentEvent::ConfigProposed { .. }
            | AgentEvent::ConfigAnswered { .. }
            | AgentEvent::ConfigChanged { .. }
            // Waited on apart from the turn: `Open::after`.
            | AgentEvent::SiteAsked { .. }
            | AgentEvent::SiteAnswered { .. }
            | AgentEvent::SupervisionChanged { .. }
            | AgentEvent::ParentChanged { .. }
            | AgentEvent::RoleChanged { .. }
            | AgentEvent::RequestPut { .. }
            | AgentEvent::Applied { .. }
            | AgentEvent::Continuation { .. }
            | AgentEvent::AccountSwitched { .. }
            | AgentEvent::SwitchFailed { .. }
            | AgentEvent::SwitchedFrom { .. }
            | AgentEvent::Suggestion { .. }
            | AgentEvent::Closed
            | AgentEvent::Deleted
            | AgentEvent::Reordered { .. }
            | AgentEvent::TreeChanged
            | AgentEvent::TaskRemoved { .. }
            | AgentEvent::SchedulePaused { .. }
            | AgentEvent::WatchPaused { .. }
            | AgentEvent::AccountUsage { .. }
            | AgentEvent::AgentUsage { .. }
            | AgentEvent::UsageReadFailed { .. }
            | AgentEvent::Setup { .. }
            | AgentEvent::PublishHook { .. }
            | AgentEvent::Cleanup { .. }
            | AgentEvent::Background { .. }
            | AgentEvent::View { .. }
            | AgentEvent::App { .. }
            | AgentEvent::AppCalled { .. }
            | AgentEvent::Artifact { .. }
            | AgentEvent::Queue { .. }
            | AgentEvent::ContextUsage { .. }
            | AgentEvent::ContextNow { .. }
            // A compaction runs inside a turn, the one `/compact` began or the agent's own.
            | AgentEvent::Compacted { .. }
            | AgentEvent::Compacting { .. }
            | AgentEvent::TerminalShared { .. }
            | AgentEvent::TextDelta { .. }
            | AgentEvent::TurnTokens { .. }
            | AgentEvent::RateLimit { .. }
            | AgentEvent::ExtraUsage { .. }
            | AgentEvent::NoExtraUsage
            | AgentEvent::UsageLimits { .. }
            | AgentEvent::Forked { .. }
            | AgentEvent::TakenIn { .. }
            | AgentEvent::CopyStartedAnew { .. }
            | AgentEvent::ResumePoint { .. }
            | AgentEvent::Rewound { .. }
            | AgentEvent::FilesPutBack { .. }
            | AgentEvent::Screen { .. }
            | AgentEvent::CommandAsked { .. }
            | AgentEvent::CommandAnswered { .. }
            | AgentEvent::TerminalOnly { .. }
            | AgentEvent::WorktreeMoved { .. }
            | AgentEvent::PullChanged { .. }
            | AgentEvent::PullRead { .. }
            | AgentEvent::ActionRun { .. }
            | AgentEvent::Beside { .. }
            | AgentEvent::RemoteControl { .. }
            | AgentEvent::Heard { .. }
            | AgentEvent::ModelsListed { .. }
            | AgentEvent::SentToBackground { .. }
            | AgentEvent::MemoryFolder { .. }
            // A sub-agent in the foreground works inside its starter's turn, which is busy
            // already; one in the background works between turns, when the session is not.
            | AgentEvent::Sub { .. }
            | AgentEvent::Other { .. } => None,
        }
    }

    fn busy(waiting: bool) -> Self {
        if waiting {
            Self::Waiting
        } else {
            Self::Working
        }
    }
}

/// What a session waits on besides its turn, from which its status follows with
/// [`SessionStatus::after`]: its open permission requests, and its open site questions
/// ([`AgentEvent::SiteAsked`]) with the status it would have without them.
///
/// A permission request belongs to its turn: the turn's end, the next message and the agent's
/// end close it. A site question is the task's browser's, held until the user answers it, and
/// only its [`AgentEvent::SiteAnswered`] closes it. While one is open the session waits, even
/// after its turn has ended, unless it failed; once the last one closes, it is what it would
/// have been without them. It waits on the user apart from the turn, and holds back no
/// message: whether the agent is busy is asked beneath it ([`Live::agent_busy`]), and what was
/// queued meanwhile goes once the last one closes ([`sites_settled`]).
#[derive(Debug, Default)]
pub(crate) struct Open {
    /// Each open permission request's id, and who has it to decide.
    requests: HashMap<String, Holder>,
    sites: HashSet<String>,
    /// The status the session would have without its site questions, while one is open.
    beneath: Option<SessionStatus>,
}

impl Open {
    /// The session's status after `event`, once what is open reflects it, or `None` if it
    /// changes nothing. `row` is the status the session's row has, which a first site question
    /// is asked over: read before `event` is recorded.
    pub(crate) fn after(
        &mut self,
        event: &AgentEvent,
        row: impl FnOnce() -> SessionStatus,
    ) -> Option<SessionStatus> {
        track(&mut self.requests, event);
        let plain = SessionStatus::after(event, !self.requests.is_empty());
        match event {
            AgentEvent::SiteAsked { request_id, .. } => Some(self.site_asked(request_id, row)),
            AgentEvent::SiteAnswered { request_id, .. } => self.site_answered(request_id, plain),
            _ if self.sites.is_empty() => plain,
            _ => {
                let beneath = plain?;
                self.beneath = Some(beneath);
                Some(over_sites(beneath))
            }
        }
    }

    /// Opens site question `request_id`, over `row`'s status if it is the first.
    fn site_asked(
        &mut self,
        request_id: &str,
        row: impl FnOnce() -> SessionStatus,
    ) -> SessionStatus {
        let beneath = *self.beneath.get_or_insert_with(row);
        self.sites.insert(request_id.to_string());
        over_sites(beneath)
    }

    /// Closes site question `request_id`: the session is what it would be without it once
    /// the last is closed. One that was not open changes nothing but what `plain` says.
    fn site_answered(
        &mut self,
        request_id: &str,
        plain: Option<SessionStatus>,
    ) -> Option<SessionStatus> {
        if !self.sites.remove(request_id) {
            return plain;
        }
        if self.sites.is_empty() {
            return self.beneath.take();
        }
        self.beneath.map(over_sites)
    }

    /// Whether permission request `request_id` waits for a decision.
    fn requests(&self, request_id: &str) -> bool {
        self.requests.contains_key(request_id)
    }

    /// Whether a site question is open.
    fn sites_open(&self) -> bool {
        !self.sites.is_empty()
    }

    /// Whether something here is the user's to answer: a site question, or a request an
    /// architect could not be asked about or left to them.
    fn with_the_user(&self) -> bool {
        self.sites_open() || self.requests.values().any(|has| *has == Holder::User)
    }

    /// The status the session would have without its site questions, while one is open.
    fn beneath_sites(&self) -> Option<SessionStatus> {
        self.beneath.filter(|_| self.sites_open())
    }

    /// Whether nothing is open, so that nothing need be kept.
    pub(crate) fn none(&self) -> bool {
        self.requests.is_empty() && self.sites.is_empty()
    }
}

/// What a session that would be `beneath` is while a site question is open: waiting, unless it
/// failed.
fn over_sites(beneath: SessionStatus) -> SessionStatus {
    match beneath {
        SessionStatus::Errored => SessionStatus::Errored,
        _ => SessionStatus::Waiting,
    }
}

/// Applies an event to a session's open permission requests. `waiting.rs` reads the same from a
/// stored history, by the rule front ends draw requests by.
fn track(open: &mut HashMap<String, Holder>, event: &AgentEvent) {
    match event {
        AgentEvent::PermissionRequest { request_id, .. } => {
            open.insert(request_id.clone(), Holder::Unput);
        }
        AgentEvent::RequestPut {
            request_id,
            to,
            failed,
        } => {
            if let Some(holder) = open.get_mut(request_id) {
                *holder = Holder::after_put(*to, failed.as_deref());
            }
        }
        AgentEvent::PermissionAnswered { request_id, .. }
        | AgentEvent::PermissionWithdrawn { request_id } => {
            open.remove(request_id);
        }
        _ if closes_requests(event) => open.clear(),
        _ => {}
    }
}

/// Whether an event closes every open permission request, which belongs to its turn: the next
/// message, the turn's end and the agent's end do.
fn closes_requests(event: &AgentEvent) -> bool {
    matches!(
        event,
        AgentEvent::UserMessage { .. } | AgentEvent::TurnDone { .. } | AgentEvent::Exited { .. }
    )
}

/// One conversation with an agent, in a task's worktree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a column of its own, apart from the others, which front ends read as it is"
)]
pub struct Session {
    /// The database id.
    pub id: i64,
    /// The task whose worktree the session runs in.
    pub task_id: i64,
    /// The id of the agent that runs the session.
    pub agent: String,
    /// A short label; taken from the first message unless one was given.
    pub title: String,
    /// The agent's own id for the conversation, known once it has started.
    pub agent_session_id: Option<String>,
    /// The model the session was created with; `None` is the agent's default.
    pub model: Option<String>,
    /// How much the agent may do without asking.
    pub supervision: Supervision,
    /// How hard the model thinks; `None` is the agent's default.
    pub effort: Option<Effort>,
    /// What the session is doing.
    pub status: SessionStatus,
    /// Whether its agent has finished a turn, or stopped with an error, that the user has not
    /// looked at yet. With many sessions, this is what tells the answered from the merely idle.
    pub unread: bool,
    /// The session this one works for, if any (`parents.rs`): the one whose agent started it,
    /// or one the user chose, in any task of the same repository. Stored as `spawned_by`, which
    /// once meant only the first.
    pub parent: Option<i64>,
    /// Whether another session's agent started it in its own worktree (`spawn_session`), not
    /// the user: its first message is that agent's words, and its turns are reported to that
    /// session rather than to the user, while that one is open. It keeps it from spawning
    /// unless its role starts sessions. A parent the user chooses never changes it.
    pub spawned: bool,
    /// What the session is for (`roles.rs`), by the name of its role: `planner` and the like.
    /// `None` for no role, which works as the user asks.
    pub role: Option<String>,
    /// Whether the agent is asked for its fast mode: quicker answers at a higher price, where
    /// the agent has such a thing. Off leaves the agent as it is set up.
    pub fast: bool,
    /// The mark an agent or the user put on it, if any.
    pub mark: Option<Mark>,
    /// Whether the message it was made with waits for its task's setup: it goes once that
    /// finishes well, or when the user sends it anyway.
    pub waits_for_setup: bool,
    /// Whether the user pinned it above its siblings that are not pinned. A closed session
    /// keeps its pin.
    pub pinned: bool,
    /// When it goes on by itself, the usage limit that stopped it reset, in seconds since
    /// 1970: a message is sent to it then. `None` for not.
    pub continue_at: Option<i64>,
    /// What its agent has running in the background now, sub-agents and commands apart. Not a
    /// status: the session stays idle, and takes a message.
    pub background: BackgroundCount,
    /// The colour the user highlighted it in, if any (`highlights.rs`). It stays when the
    /// user writes and while the session is closed; a fork starts without one.
    pub highlight: Option<MarkColour>,
    /// Until when the user snoozed it, in seconds since 1970 (`snooze.rs`): front ends leave
    /// it out of sight until then. `None` for awake; a time that has passed is as good as
    /// none. A message the user writes to it, a permission request, an exit with an error and
    /// closing it clear it; another session's message, the one sent at a usage limit's reset,
    /// one a schedule sent and a turn that ends well do not. A fork starts without one.
    pub snoozed_until: Option<i64>,
    /// Whether it is an interactive helper (`helpers.rs`): Claude Code with its own screen, in
    /// a terminal of the session's own that the user watches and answers, for a tool Claude
    /// Code offers only there. It has no conversation Swarmed can show or send to.
    pub interactive: bool,
    /// When it was last active, in seconds since 1970: when its latest event was stored, or
    /// when it was made if it has none (`session_times.rs`).
    pub active_at: i64,
    /// When its status or unread flag last changed, in seconds since 1970: how long it has
    /// waited, failed or held an answer (`session_times.rs`). `None` when not known, for a
    /// session an older Swarmed made.
    pub status_since: Option<i64>,
    /// The account its agent runs on, by name (`accounts.rs`); `None` for the main account.
    /// Set when it is made, and kept once it has begun: its conversation is in that account's
    /// directory, where a resume finds it.
    pub account: Option<String>,
    /// How full, in tokens, Claude Code lets the context get before it compacts by itself
    /// (`compacting.rs`); `None` is Claude Code's own `auto`. Only Claude Code takes it.
    pub compact_window: Option<u64>,
    /// The architect's session that has what this one waits for, to decide it in the user's
    /// place (`deciding.rs`); `None` where it is the user's. It says something only while the
    /// session waits.
    pub waits_on: Option<i64>,
}

/// What can be changed about a session after it was created.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SessionSettings {
    /// The model to run on; `None` is the agent's default.
    pub model: Option<String>,
    /// How much the agent may do without asking.
    pub supervision: Supervision,
    /// How hard the model thinks; `None` is the agent's default.
    pub effort: Option<Effort>,
    /// Whether the agent is asked for its fast mode, where it has one.
    pub fast: bool,
    /// How full, in tokens, Claude Code lets the context get before it compacts by itself
    /// (`compacting.rs`); `None` is Claude Code's own `auto`. At least
    /// [`MIN_COMPACT_WINDOW`](crate::MIN_COMPACT_WINDOW).
    pub compact_window: Option<u64>,
}

impl SessionSettings {
    /// The settings `session` has.
    pub(crate) fn of(session: &Session) -> Self {
        Self {
            model: session.model.clone(),
            supervision: session.supervision,
            effort: session.effort,
            fast: session.fast,
            compact_window: session.compact_window,
        }
    }
}

/// What a session still has to be as its settings are written, for them to be written at all.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Still<'a> {
    /// The agent it is on, which the Mac can change until it has begun.
    pub(crate) agent: &'a str,
    /// Whether it has to be supervised as the settings say already.
    pub(crate) supervised: bool,
}

/// Options for [`Core::session_new`].
#[derive(Debug, Clone, Default)]
pub struct SessionOptions {
    /// The id of the agent to run on; `None` is Claude Code.
    pub agent: Option<String>,
    /// A label; without one, the first message is used.
    pub title: Option<String>,
    /// The model to run on; `None` leaves the agent's default.
    pub model: Option<String>,
    /// How much the agent may do without asking.
    pub supervision: Supervision,
    /// How hard the model thinks; `None` leaves the agent's default.
    pub effort: Option<Effort>,
    /// Whether the agent is asked for its fast mode, where it has one.
    pub fast: bool,
    /// The name of its role (`roles.rs`); `None` for no role. One there is no such role of is
    /// refused.
    pub role: Option<String>,
    /// Whether it is an interactive helper (`helpers.rs`), which only another session's agent
    /// starts.
    pub interactive: bool,
    /// The account its agent runs on (`accounts.rs`): by default its task's, when that is for
    /// its agent, else the main account. One that is not for its agent is refused.
    pub account: AccountChoice,
}

/// Every reading of a session. The last column is when it was last active, from its latest
/// event, one seek down the events' index (`session_times.rs`). The commands in the background
/// are those its agent left and the actions run there (`action_runs.rs`), kept apart.
const SESSION_SELECT: &str = "SELECT id, task_id, title, agent_session_id, model, supervision, status, agent, effort, unread, spawned_by, fast, mark_colour, mark_label, \
     setup_prompt IS NOT NULL, pinned, continue_at, background_agents, \
     background_commands + background_actions, \
     highlight, spawned, role, snoozed_until, interactive, status_since, account, \
     compact_window, waits_on, \
     COALESCE((SELECT CAST(strftime('%s', e.created_at) AS INTEGER) FROM session_events AS e \
               WHERE e.session_id = sessions.id ORDER BY e.id DESC LIMIT 1), \
              CAST(strftime('%s', sessions.created_at) AS INTEGER)) FROM sessions";

/// What an agent's guidance tells of besides its task and the user's settings.
#[derive(Debug, Clone, Copy)]
struct Guided<'a> {
    /// The task's browser, when the session has an address of it.
    browser: Option<&'a AgentBrowser>,
    /// The task's devices, for a task that is no chat (`devices/agents.rs`).
    devices: Option<&'a AgentDevices>,
    /// What the session is for and who works with it, when either is anything (`roles.rs`).
    team: Option<&'a str>,
    /// The session an interactive helper works for (`helpers.rs`); `None` for any other.
    helper_of: Option<i64>,
    /// Where the conversation it took in as a copy began, and where it works now
    /// (`outside::copy_guidance`); `None` for any other.
    copied: Option<&'a str>,
    /// The hooks its own git goes through (`git_hooks.rs`); `None` when there are none.
    hooks: Option<&'a GitHooks>,
    /// Where Claude Code keeps its files for the session's account, its skills among them.
    claude: &'a ClaudeDirs,
    /// What it is given Swarmed's tool server as.
    server: &'a ServerName,
}

/// The order the sidebar lists a task's sessions in: the pinned ones first, then as the user
/// put them.
pub(crate) const SESSION_ORDER: &str = "pinned DESC, position, id";

fn session_from_row(row: &Row<'_>) -> rusqlite::Result<Session> {
    Ok(Session {
        id: row.get(0)?,
        task_id: row.get(1)?,
        title: row.get(2)?,
        agent_session_id: row.get(3)?,
        model: row.get(4)?,
        supervision: Supervision::parse(&row.get::<_, String>(5)?).unwrap_or_default(),
        status: SessionStatus::parse(&row.get::<_, String>(6)?),
        agent: row.get(7)?,
        effort: row
            .get::<_, Option<String>>(8)?
            .and_then(|effort| Effort::parse(&effort)),
        unread: row.get(9)?,
        parent: row.get(10)?,
        fast: row.get(11)?,
        mark: row
            .get::<_, Option<String>>(12)?
            .and_then(|colour| MarkColour::parse(&colour))
            .map(|colour| -> rusqlite::Result<Mark> {
                Ok(Mark {
                    colour,
                    label: row.get(13)?,
                })
            })
            .transpose()?,
        waits_for_setup: row.get(14)?,
        pinned: row.get(15)?,
        continue_at: row.get(16)?,
        background: BackgroundCount {
            agents: row.get(17)?,
            commands: row.get(18)?,
        },
        highlight: row
            .get::<_, Option<String>>(19)?
            .as_deref()
            .and_then(MarkColour::parse),
        spawned: row.get(20)?,
        role: row.get(21)?,
        snoozed_until: row.get(22)?,
        interactive: row.get(23)?,
        status_since: row.get(24)?,
        account: row.get(25)?,
        compact_window: row
            .get::<_, Option<i64>>(26)?
            .and_then(|tokens| u64::try_from(tokens).ok()),
        waits_on: row.get(27)?,
        active_at: row.get(28)?,
    })
}

/// What storing an event changed on its session's row ([`Store::record`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Recorded {
    /// The id it was stored under.
    pub(crate) id: i64,
    /// When it was stored, in seconds since 1970: the session was active then.
    pub(crate) at: i64,
    /// When the session came to stand as it does, if the event changed its status or its
    /// unread flag.
    pub(crate) status_since: Option<i64>,
    /// What its agent has running in the background, if the event could change that.
    pub(crate) background: Option<BackgroundCount>,
}

impl Store {
    /// Writes a session down as `options` say, on the account they name, or else the main
    /// account: choosing it by default is [`Core::session_insert`]'s.
    pub(crate) fn session_insert(&self, task_id: i64, options: &SessionOptions) -> Result<Session> {
        let title = options.title.clone().unwrap_or_default();
        let agent = options.agent.as_deref().unwrap_or(DEFAULT_AGENT);
        self.conn.execute(
            // At the end of its task's sessions, standing as it does since it was made.
            "INSERT INTO sessions (task_id, title, model, supervision, agent, effort, fast, \
             role, interactive, account, status_since, position) VALUES (?1, ?2, ?3, ?4, ?5, \
             ?6, ?7, ?8, ?9, ?10, CAST(strftime('%s', 'now') AS INTEGER), \
             (SELECT COALESCE(MAX(position), 0) + 1 FROM sessions WHERE task_id = ?1))",
            params![
                task_id,
                title,
                options.model,
                options.supervision.as_str(),
                agent,
                options.effort.map(Effort::as_str),
                options.fast,
                options.role,
                options.interactive,
                options.account.named()
            ],
        )?;
        // Read back as every reading is, the times as the store keeps them.
        self.session_by_id(self.conn.last_insert_rowid())
    }

    /// Keeps `prompt` as the message session `id` waits to send until its task is set up, with
    /// what a watch saw if one sent it (`watches.rs`), or with `None` forgets both: it went, or
    /// the user took it out.
    pub(crate) fn session_keep_setup_prompt(
        &self,
        id: i64,
        prompt: Option<&str>,
        watched: Option<&Watched>,
    ) -> Result<()> {
        let watched = watched.map(serde_json::to_string).transpose()?;
        self.conn.execute(
            "UPDATE sessions SET setup_prompt = ?2, setup_watched = ?3 WHERE id = ?1",
            params![id, prompt, watched],
        )?;
        Ok(())
    }

    /// The message session `id` keeps waiting for its task's setup, if any.
    pub(crate) fn session_setup_prompt(&self, id: i64) -> Result<Option<String>> {
        Ok(self.session_setup_kept(id)?.map(|(prompt, _)| prompt))
    }

    /// The message session `id` keeps waiting for its task's setup, if any, with what a watch
    /// saw if one sent it. What a newer Swarmed wrote of that, which this one cannot read,
    /// costs only itself: the message is kept without it.
    pub(crate) fn session_setup_kept(&self, id: i64) -> Result<Option<(String, Option<Watched>)>> {
        let kept: Option<(Option<String>, Option<String>)> = self
            .conn
            .query_row(
                "SELECT setup_prompt, setup_watched FROM sessions WHERE id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((Some(prompt), watched)) = kept else {
            return Ok(None);
        };
        let watched = watched.and_then(|json| serde_json::from_str(&json).ok());
        Ok(Some((prompt, watched)))
    }

    pub(crate) fn session_by_id(&self, id: i64) -> Result<Session> {
        let sql = format!("{SESSION_SELECT} WHERE id = ?1");
        let session = self
            .conn
            .query_row(&sql, params![id], session_from_row)
            .optional()?;
        session.ok_or(Error::SessionNotFound(id))
    }

    /// Whether the session was closed and has not been reopened since.
    pub(crate) fn session_is_closed(&self, id: i64) -> Result<bool> {
        let sql = "SELECT closed_at IS NOT NULL FROM sessions WHERE id = ?1";
        let closed: Option<bool> = self
            .conn
            .query_row(sql, params![id], |row| row.get(0))
            .optional()?;
        closed.ok_or(Error::SessionNotFound(id))
    }

    /// The ids of every session of a task, the closed ones too.
    pub(crate) fn session_ids(&self, task_id: i64) -> Result<Vec<i64>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM sessions WHERE task_id = ?1 ORDER BY id")?;
        let rows = stmt.query_map(params![task_id], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn sessions(&self, task_id: i64) -> Result<Vec<Session>> {
        let mut stmt = self.conn.prepare(&format!(
            "{SESSION_SELECT} WHERE task_id = ?1 AND closed_at IS NULL ORDER BY {SESSION_ORDER}"
        ))?;
        let rows = stmt.query_map(params![task_id], session_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// How many events are stored, over all sessions.
    pub(crate) fn event_count(&self) -> Result<u64> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM session_events", [], |row| row.get(0))?;
        Ok(u64::try_from(count).unwrap_or(0))
    }

    pub(crate) fn sessions_all(&self) -> Result<Vec<Session>> {
        let mut stmt = self.conn.prepare(&format!(
            "{SESSION_SELECT} WHERE closed_at IS NULL ORDER BY task_id, {SESSION_ORDER}"
        ))?;
        let rows = stmt.query_map([], session_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The id of the latest event of each open session that has any: the later, the more
    /// lately it was at work. One look up the index per session, never a scan of the events.
    pub(crate) fn sessions_last_active(&self) -> Result<HashMap<i64, i64>> {
        let mut stmt = self.conn.prepare(
            "SELECT s.id, (SELECT MAX(e.id) FROM session_events e WHERE e.session_id = s.id) \
             FROM sessions s WHERE s.closed_at IS NULL",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i64>>(1)?))
        })?;
        let rows: Vec<(i64, Option<i64>)> = rows.collect::<rusqlite::Result<_>>()?;
        let active = rows
            .into_iter()
            .filter_map(|(id, latest)| latest.map(|latest| (id, latest)));
        Ok(active.collect())
    }

    /// Changes a session's settings if it is as `still` says, and says whether it was: looked at
    /// and written in one statement.
    fn session_configure(
        &self,
        id: i64,
        settings: &SessionSettings,
        still: Option<Still<'_>>,
    ) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE sessions SET model = ?2, supervision = ?3, effort = ?4, fast = ?5, \
             compact_window = ?6 \
             WHERE id = ?1 AND (?7 IS NULL OR agent = ?7) AND (NOT ?8 OR supervision = ?3)",
            params![
                id,
                settings.model,
                settings.supervision.as_str(),
                settings.effort.map(Effort::as_str),
                settings.fast,
                settings
                    .compact_window
                    .and_then(|tokens| i64::try_from(tokens).ok()),
                still.map(|still| still.agent),
                still.is_some_and(|still| still.supervised),
            ],
        )?;
        Ok(changed > 0)
    }

    /// Changes a session's model alone, `None` for its agent's default.
    fn session_set_model(&self, id: i64, model: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET model = ?2 WHERE id = ?1",
            params![id, model],
        )?;
        Ok(())
    }

    /// Changes a session's effort alone, `None` for its agent's default.
    fn session_set_effort(&self, id: i64, effort: Option<Effort>) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET effort = ?2 WHERE id = ?1",
            params![id, effort.map(Effort::as_str)],
        )?;
        Ok(())
    }

    /// Puts a session on another agent. Its model, fast mode and compact window were that
    /// agent's own, so they go back to the default.
    pub(crate) fn session_set_agent(&self, id: i64, agent: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET agent = ?2, model = NULL, fast = 0, compact_window = NULL \
             WHERE id = ?1",
            params![id, agent],
        )?;
        Ok(())
    }

    fn session_rename(&self, id: i64, title: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET title = ?2 WHERE id = ?1",
            params![id, title],
        )?;
        Ok(())
    }

    /// Puts every session that counts as busy back to idle, but those in `except`, and says
    /// how many there were.
    pub(crate) fn sessions_settle(&self, except: &[i64]) -> Result<usize> {
        let mut statement = self
            .conn
            .prepare("SELECT id FROM sessions WHERE status IN ('working', 'waiting')")?;
        let busy = statement.query_map(params![], |row| row.get::<_, i64>(0))?;
        let busy = busy.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut settled = 0;
        for id in busy.into_iter().filter(|id| !except.contains(id)) {
            let idle = self.session_set_standing(id, Some(SessionStatus::Idle), None)?;
            settled += usize::from(idle.is_some());
        }
        Ok(settled)
    }

    /// Records the end of the agent of every session whose history has a report of something
    /// left in the background and no end after it: nothing outlives the agent, and one that
    /// went with its Swarmed never said so. Without it, a front end that reads the history
    /// takes a sub-agent left there to be at work for good. The sessions in `except` are
    /// passed over: their agent runs elsewhere, and what it left is still at work.
    fn background_settle(&self, except: &[i64]) -> Result<()> {
        // The event's type is the first thing in its JSON, which keeps these prefix matches.
        let mut statement = self.conn.prepare(
            "SELECT DISTINCT e.session_id FROM session_events e
             WHERE e.event LIKE '{\"type\":\"background\"%'
               AND NOT EXISTS (
                   SELECT 1 FROM session_events later
                   WHERE later.session_id = e.session_id AND later.id > e.id
                     AND later.event LIKE '{\"type\":\"exited\"%')",
        )?;
        let left = statement.query_map(params![], |row| row.get::<_, i64>(0))?;
        let sessions = left.collect::<rusqlite::Result<Vec<_>>>()?;
        for session in sessions.into_iter().filter(|id| !except.contains(id)) {
            self.background_ended(session)?;
        }
        Ok(())
    }

    /// Records the end of session `id`'s agent, which went without saying so, and returns
    /// the id it was stored under and the end recorded, with what that leaves running on the
    /// session's row: nothing.
    pub(crate) fn background_ended(&self, id: i64) -> Result<(i64, AgentEvent, BackgroundCount)> {
        let ended = AgentEvent::Exited {
            code: None,
            stderr: String::new(),
            signal: None,
        };
        let event_id = self.keep(id, &ended)?;
        let left = self.background_refresh(id)?;
        Ok((event_id, ended, left))
    }

    /// The sessions whose row says their agent has something running in the background.
    pub(crate) fn background_counted(&self) -> Result<Vec<i64>> {
        let mut statement = self.conn.prepare(
            "SELECT id FROM sessions WHERE background_agents > 0 OR background_commands > 0",
        )?;
        let counted = statement.query_map(params![], |row| row.get::<_, i64>(0))?;
        Ok(counted.collect::<rusqlite::Result<_>>()?)
    }

    /// Closes session `id`, and keeps who did, if that is known. A snooze goes with it: a
    /// closed session is out of sight anyway, and one reopened is reopened to be seen.
    pub(crate) fn session_close(&self, id: i64, by: Option<ClosedBy>) -> Result<()> {
        let by = by.map(|by| serde_json::to_string(&by)).transpose()?;
        self.session_set_standing(id, Some(SessionStatus::Idle), None)?;
        self.conn.execute(
            "UPDATE sessions SET closed_at = CURRENT_TIMESTAMP, snoozed_until = NULL, \
             closed_by = ?2 WHERE id = ?1",
            params![id, by],
        )?;
        Ok(())
    }

    /// The closed sessions that work for session `parent`, the one closed last first.
    pub(crate) fn sessions_closed_for(&self, parent: i64) -> Result<Vec<Session>> {
        let sql = format!(
            "{SESSION_SELECT} WHERE spawned_by = ?1 AND id <> ?1 AND closed_at IS NOT NULL \
             ORDER BY closed_at DESC, id DESC"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map(params![parent], session_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Who closed session `id`, while it is closed, if that is known: not for one closed
    /// before it was kept, nor by a newer Swarmed in a way this one does not know.
    pub(crate) fn session_closed_by(&self, id: i64) -> Result<Option<ClosedBy>> {
        let kept: Option<String> = self
            .conn
            .query_row(
                "SELECT closed_by FROM sessions WHERE id = ?1 AND closed_at IS NOT NULL",
                params![id],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        Ok(kept.and_then(|json| serde_json::from_str(&json).ok()))
    }

    /// Takes a session and everything said in it out of the database. A session that worked
    /// for it, or that its agent started, stays, working for nobody and started by nobody; a
    /// cloud task handed off from it stays, without it.
    pub(crate) fn session_delete(&self, id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET spawned_by = NULL WHERE spawned_by = ?1",
            params![id],
        )?;
        self.conn.execute(
            "UPDATE sessions SET started_by = NULL WHERE started_by = ?1",
            params![id],
        )?;
        self.conn.execute(
            "UPDATE cloud_tasks SET session_id = NULL WHERE session_id = ?1",
            params![id],
        )?;
        // The events go with it: they are declared to.
        self.conn
            .execute("DELETE FROM sessions WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Puts closed session `id` back in the lists, and forgets who closed it.
    pub(crate) fn session_reopen(&self, id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET closed_at = NULL, closed_by = NULL WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    /// A task's closed sessions, the one closed last first.
    fn sessions_closed(&self, task_id: i64) -> Result<Vec<Session>> {
        let mut stmt = self.conn.prepare(&format!(
            "{SESSION_SELECT} WHERE task_id = ?1 AND closed_at IS NOT NULL \
             ORDER BY closed_at DESC, id DESC"
        ))?;
        let rows = stmt.query_map(params![task_id], session_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// How many closed sessions each task has, by task id. Tasks with none are left out.
    pub(crate) fn closed_counts(&self) -> Result<HashMap<i64, usize>> {
        let mut stmt = self.conn.prepare(
            "SELECT task_id, COUNT(*) FROM sessions WHERE closed_at IS NOT NULL GROUP BY task_id",
        )?;
        let count = |row: &Row<'_>| {
            let closed: i64 = row.get(1)?;
            Ok((row.get(0)?, usize::try_from(closed).unwrap_or(0)))
        };
        let rows = stmt.query_map([], count)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The newest record of an agent starting, in this session if there is one, else in any
    /// session on the same agent.
    pub(crate) fn latest_init(
        &self,
        session_id: Option<i64>,
        agent: &str,
    ) -> Result<Option<AgentEvent>> {
        // The event's type is the first thing in its JSON, which keeps this a prefix match.
        let sql = "SELECT e.event FROM session_events e JOIN sessions s ON s.id = e.session_id \
                   WHERE s.agent = ?2 AND e.event LIKE '{\"type\":\"init\"%' \
                   ORDER BY e.session_id = ?1 DESC, e.id DESC LIMIT 1";
        let text: Option<String> = self
            .conn
            .query_row(sql, params![session_id, agent], |row| row.get(0))
            .optional()?;
        Ok(text.map(|text| event_from_json(&text)))
    }

    /// The running total the session's newest turn with a cost reported, in US dollars; or,
    /// where no such turn follows the session's taking in a conversation started outside
    /// Swarmed, the total the conversation had then (`outside.rs`).
    pub(crate) fn latest_cost(&self, session_id: i64) -> Result<Option<f64>> {
        // The event's type is the first thing in its JSON, which keeps these prefix matches. A
        // turn's end has no `cost_before` and a take-in no `cost_usd`.
        let sql = "SELECT COALESCE(json_extract(event, '$.cost_usd'), \
                   json_extract(event, '$.cost_before')) FROM session_events \
                   WHERE session_id = ?1 AND (event LIKE '{\"type\":\"turn_done\"%' \
                   OR event LIKE '{\"type\":\"taken_in\"%') \
                   AND COALESCE(json_extract(event, '$.cost_usd'), \
                   json_extract(event, '$.cost_before')) IS NOT NULL ORDER BY id DESC LIMIT 1";
        let cost = self
            .conn
            .query_row(sql, params![session_id], |row| row.get(0))
            .optional()?;
        Ok(cost)
    }

    /// The session's newest event of one type, by the name it is stored under.
    pub(crate) fn latest_event(&self, session_id: i64, kind: &str) -> Result<Option<AgentEvent>> {
        // The event's type is the first thing in its JSON, which keeps this a prefix match.
        let prefix = format!("{{\"type\":\"{kind}\"%");
        let sql = "SELECT event FROM session_events WHERE session_id = ?1 AND event LIKE ?2 \
                   ORDER BY id DESC LIMIT 1";
        let text: Option<String> = self
            .conn
            .query_row(sql, params![session_id, prefix], |row| row.get(0))
            .optional()?;
        Ok(text.map(|text| event_from_json(&text)))
    }

    /// The session's newest app event of call `tool_use_id`, the agent's own or a
    /// sub-agent's, as stored: an app's call is its first field, wherever the app stands.
    pub(crate) fn app_of(&self, session_id: i64, tool_use_id: &str) -> Result<Option<AgentEvent>> {
        let id = serde_json::to_string(tool_use_id)?;
        // Looked for as written, case and all: LIKE would take another call's id for it.
        let pattern = format!("\"type\":\"app\",\"tool_use_id\":{id}");
        let sql = "SELECT event FROM session_events WHERE session_id = ?1 \
                   AND instr(event, ?2) > 0 ORDER BY id DESC LIMIT 1";
        let text: Option<String> = self
            .conn
            .query_row(sql, params![session_id, pattern], |row| row.get(0))
            .optional()?;
        Ok(text.map(|text| event_from_json(&text)))
    }

    fn events(&self, session_id: i64) -> Result<Vec<AgentEvent>> {
        let mut stmt = self
            .conn
            .prepare("SELECT event FROM session_events WHERE session_id = ?1 ORDER BY id")?;
        let rows = stmt.query_map(params![session_id], |row| row.get::<_, String>(0))?;
        let texts = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(texts.iter().map(|text| event_from_json(text)).collect())
    }

    /// Stores an event and nothing else: the session's row stays as it is. Says the id it
    /// was stored under.
    fn keep(&self, session_id: i64, event: &AgentEvent) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO session_events (session_id, event) VALUES (?1, ?2)",
            params![session_id, serde_json::to_string(event)?],
        )?;
        let id = self.conn.last_insert_rowid();
        // Published here: it is not to be published again as another process's.
        self.wrote(id);
        Ok(id)
    }

    /// What the session's agent has running in the background once `event` is stored, kept on
    /// its row, if the event is one that can change it: a report of something left running,
    /// or the end of the agent, which takes everything it left with it.
    pub(crate) fn background_after(
        &self,
        session_id: i64,
        event: &AgentEvent,
    ) -> Result<Option<BackgroundCount>> {
        if !matches!(
            event,
            AgentEvent::Background { .. } | AgentEvent::Exited { .. }
        ) {
            return Ok(None);
        }
        self.background_refresh(session_id).map(Some)
    }

    /// Stores an event and applies what it means for the session's row, and says what that
    /// changed there.
    pub(crate) fn record(
        &self,
        session_id: i64,
        event: &AgentEvent,
        status: Option<SessionStatus>,
        unread: Option<bool>,
    ) -> Result<Recorded> {
        let at = seconds_now();
        let id = self.keep(session_id, event)?;
        // Whoever writes to a session has seen where it stood.
        let unread = match event {
            AgentEvent::UserMessage { .. } => Some(false),
            _ => unread.filter(|unread| *unread),
        };
        let status_since = self.session_set_standing(session_id, status, unread)?;
        if snooze::wakes(event, status) {
            self.snooze_write(session_id, None)?;
        }
        match event {
            AgentEvent::Init {
                agent_session_id, ..
            } => self.conn.execute(
                "UPDATE sessions SET agent_session_id = ?2 WHERE id = ?1",
                params![session_id, agent_session_id],
            )?,
            // Writing starts something new: a mark was about what came before, and it goes on
            // now, here, not when a limit resets or on another account.
            AgentEvent::UserMessage { text, .. } => self.conn.execute(
                "UPDATE sessions SET mark_colour = NULL, mark_label = '', continue_at = NULL, \
                 switch_until = NULL, \
                 title = CASE WHEN title = '' THEN ?2 ELSE title END WHERE id = ?1",
                params![session_id, title_from(text)],
            )?,
            _ => 0,
        };
        self.waits_on_after(session_id, event)?;
        Ok(Recorded {
            id,
            at,
            status_since,
            background: self.background_after(session_id, event)?,
        })
    }

    /// Starts session `to` with a copy of `events`, said elsewhere, and marks where the copy
    /// ends with `closing`, which says where it came from: [`AgentEvent::Forked`] for a fork.
    /// It is stored at once or not at all, in a transaction of its own
    /// ([`Store::copy_events_into`]).
    pub(crate) fn session_copy_events(
        &self,
        to: i64,
        events: &[AgentEvent],
        closing: &AgentEvent,
    ) -> Result<()> {
        let copying = self.conn.unchecked_transaction()?;
        self.copy_events_into(to, events, closing)?;
        copying.commit()?;
        Ok(())
    }

    /// Starts session `to` with a copy of `events`, said elsewhere, and marks where the copy
    /// ends with `closing`, which says where it came from: [`AgentEvent::Forked`] for a fork,
    /// [`AgentEvent::TakenIn`] for a conversation taken in (`outside.rs`). A copy is nothing
    /// new to read, and leaves the session's title as it was. Within a transaction the caller
    /// holds, which makes it one write: a conversation taken in can hold thousands of events.
    pub(crate) fn copy_events_into(
        &self,
        to: i64,
        events: &[AgentEvent],
        closing: &AgentEvent,
    ) -> Result<()> {
        let title: String = self.conn.query_row(
            "SELECT title FROM sessions WHERE id = ?1",
            params![to],
            |row| row.get(0),
        )?;
        for event in events.iter().chain([closing]) {
            self.record(to, event, None, None)?;
        }
        self.session_set_standing(to, None, Some(false))?;
        self.conn.execute(
            "UPDATE sessions SET title = ?2 WHERE id = ?1",
            params![to, title],
        )?;
        Ok(())
    }

    /// Records that session `id` was started by the agent of session `parent`, in its
    /// worktree, and works for it.
    pub(crate) fn session_set_spawned_by(&self, id: i64, parent: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET spawned_by = ?2, started_by = ?2, spawned = 1 WHERE id = ?1",
            params![id, parent],
        )?;
        Ok(())
    }

    /// Records that the agent of session `starter` started session `id`, in a task of its
    /// own or from its shell, and that it works for that one.
    pub(crate) fn session_set_started_by(&self, id: i64, starter: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET spawned_by = ?2, started_by = ?2 WHERE id = ?1",
            params![id, starter],
        )?;
        Ok(())
    }

    /// The session whose agent started session `id`, however it did (`spawn_session`,
    /// `start_task`, a command in its shell); `None` for one the user started, or one started
    /// before this was kept that tells nothing of it. Whom it works for may differ since: the
    /// user can change that, and never this.
    pub(crate) fn session_started_by(&self, id: i64) -> Result<Option<i64>> {
        let starter = self
            .conn
            .query_row(
                "SELECT started_by FROM sessions WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(starter.flatten())
    }

    /// Records whom session `id` works for: `parent`, or with `None` nobody.
    pub(crate) fn session_set_parent(&self, id: i64, parent: Option<i64>) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET spawned_by = ?2 WHERE id = ?1",
            params![id, parent],
        )?;
        Ok(())
    }

    /// Records what session `id` is for: the role called `role`, or with `None` none.
    pub(crate) fn session_set_role(&self, id: i64, role: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET role = ?2 WHERE id = ?1",
            params![id, role],
        )?;
        Ok(())
    }

    /// The supervision session `id`'s role took the place of, if its role holds one and the
    /// user has not chosen another since: what taking the role off puts back.
    pub(crate) fn session_supervision_before_role(&self, id: i64) -> Result<Option<Supervision>> {
        let kept: Option<String> = self
            .conn
            .query_row(
                "SELECT supervision_before_role FROM sessions WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        Ok(kept.as_deref().and_then(Supervision::parse))
    }

    /// Keeps `supervision` as what session `id`'s role took the place of, or with `None`
    /// forgets it.
    pub(crate) fn session_set_supervision_before_role(
        &self,
        id: i64,
        supervision: Option<Supervision>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET supervision_before_role = ?2 WHERE id = ?1",
            params![id, supervision.map(Supervision::as_str)],
        )?;
        Ok(())
    }

    /// The open sessions that work for session `parent`, oldest first.
    pub(crate) fn session_children(&self, parent: i64) -> Result<Vec<Session>> {
        let sql = format!(
            "{SESSION_SELECT} WHERE spawned_by = ?1 AND id <> ?1 AND closed_at IS NULL ORDER BY id"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map(params![parent], session_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// How many open sessions work for session `parent`.
    pub(crate) fn sessions_spawned_by(&self, parent: i64) -> Result<usize> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM sessions WHERE spawned_by = ?1 AND closed_at IS NULL",
            params![parent],
            |row| row.get(0),
        )?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    /// Marks session `id` read, and says whether it was unread.
    pub(crate) fn session_mark_read(&self, id: i64) -> Result<bool> {
        Ok(self.session_set_standing(id, None, Some(false))?.is_some())
    }

    /// Puts `mark` on a session, or takes its mark off.
    pub(crate) fn session_set_mark(&self, id: i64, mark: Option<&Mark>) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET mark_colour = ?2, mark_label = ?3 WHERE id = ?1",
            params![
                id,
                mark.map(|mark| mark.colour.as_str()),
                mark.map_or("", |mark| mark.label.as_str())
            ],
        )?;
        Ok(())
    }
}

/// Whether `event` is the agent handing the conversation back: a turn that ended, or an agent
/// that stopped with an error. Until the user looks, the session is unread.
pub(crate) fn leaves_something_to_read(event: &AgentEvent) -> bool {
    match event {
        AgentEvent::TurnDone { .. } => true,
        AgentEvent::Exited { code, signal, .. } => {
            signal.is_some() || !matches!(code, None | Some(0))
        }
        _ => false,
    }
}

/// An event written by a newer version may not parse; it is shown as [`AgentEvent::Other`].
pub(crate) fn event_from_json(text: &str) -> AgentEvent {
    serde_json::from_str(text).unwrap_or_else(|_| AgentEvent::Other {
        raw: serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_string())),
    })
}

/// A session's first title: the start of what the user typed. What they pasted large, which a
/// front end sends wrapped in `<pasted_text_N>` tags, is not what the session is called after,
/// and a session it mentions, `[@42 Fix the login form]`, or a pull request or issue,
/// `[#142 Fix the login form]`, is read as the words of its title.
pub(crate) fn title_from(message: &str) -> String {
    let title = shortened(&tokens_as_words(&without_pastes(message)), TITLE_CHARS);
    if title.is_empty() && message.contains("<pasted_text_") {
        return "Pasted text".to_string();
    }
    title
}

/// `message` with each token of a mention, `[@42 Fix the login form]` for a session and
/// `[#142 Fix the login form]` for a pull request or issue, as the words of its title, or
/// `session 42` and `#142` where it shows none.
fn tokens_as_words(message: &str) -> String {
    let mut words = String::new();
    let mut rest = message;
    while let Some(at) = rest.find("[@").into_iter().chain(rest.find("[#")).min() {
        let (before, token) = rest.split_at(at);
        words.push_str(before);
        let (sign, token) = token.split_at(2);
        // Anything that is not a token is only text.
        let (said, after) = token_words(sign, token).unwrap_or_else(|| (sign.to_string(), token));
        words.push_str(&said);
        rest = after;
    }
    words.push_str(rest);
    words
}

/// What a mention's token stands for in words, for `token`, the text right after its `sign`
/// (`[@` or `[#`), and what follows the token; `None` if it is no token.
fn token_words<'a>(sign: &str, token: &'a str) -> Option<(String, &'a str)> {
    let digits = token.len() - token.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (id, after) = token.split_at(digits);
    let (shown, after) = after.split_once(']')?;
    let fits = !id.is_empty() && (shown.is_empty() || shown.starts_with(' '));
    if !fits || shown.contains('\n') {
        return None;
    }
    let shown = shown.trim();
    let said = match (shown.is_empty(), sign) {
        (false, _) => shown.to_string(),
        (true, "[#") => format!("#{id}"),
        (true, _) => format!("session {id}"),
    };
    Some((said, after))
}

/// `message` without the large pastes in it.
fn without_pastes(message: &str) -> String {
    let mut typed = String::new();
    let mut rest = message;
    while let Some((before, paste)) = rest.split_once("<pasted_text_") {
        typed.push_str(before);
        let after = paste.split_once('>').and_then(|(number, after)| {
            let (_, after) = after.split_once(&format!("</pasted_text_{number}>"))?;
            Some(after)
        });
        // An opening tag that is never closed is only text.
        let Some(after) = after else {
            typed.push_str("<pasted_text_");
            rest = paste;
            continue;
        };
        rest = after;
    }
    typed.push_str(rest);
    typed
}

pub(crate) fn is_busy_status(status: SessionStatus) -> bool {
    matches!(status, SessionStatus::Working | SessionStatus::Waiting)
}

/// An agent's answer to naming `message` as a title, or `None` if it is none: empty, markup
/// such as the `<invoke_skill_or_bash_placeholder>` a model without tools answers in place of
/// a tool call, a command, or a command's message repeated.
pub(crate) fn title_of(answer: &str, message: &str) -> Option<String> {
    let title = shortened(answer, TITLE_CHARS);
    let command = message.trim_start().strip_prefix('/');
    let repeated =
        command.is_some_and(|command| title.eq_ignore_ascii_case(&shortened(command, TITLE_CHARS)));
    let refused = title.is_empty() || title.starts_with(['<', '/']) || repeated;
    (!refused).then_some(title)
}

/// The first line of `text`, without surrounding space or quotes, at most `limit` characters.
fn shortened(text: &str, limit: usize) -> String {
    let line = text.trim().lines().next().unwrap_or_default();
    let line = line.trim().trim_matches(['"', '\'', '`']).trim();
    if line.chars().count() <= limit {
        return line.to_string();
    }
    let mut title: String = line.chars().take(limit - 1).collect();
    title.push('…');
    title
}

/// Stores a session's new title and tells every front end.
fn rename(store: &Mutex<Store>, live: &Live, id: i64, title: String) -> Result<()> {
    lock(store).session_rename(id, &title)?;
    live.note(store, id, AgentEvent::Renamed { title })
}

/// Waits for `naming`, the answer to naming the session's first message, and uses it, unless
/// it is no title or the session was renamed in the meantime.
async fn name_session(
    naming: Answering,
    store: Arc<Mutex<Store>>,
    live: Arc<Live>,
    (id, prompt): (i64, String),
) {
    let from_prompt = title_from(&prompt);
    let suggested = naming.await;
    let Some(title) = suggested.and_then(|answer| title_of(&answer, &prompt)) else {
        return;
    };
    let current = lock(&store).session_by_id(id).map(|session| session.title);
    if current.is_ok_and(|current| current == from_prompt) {
        rename(&store, &live, id, title).ok();
    }
}

impl Core {
    /// Creates a session in a task. Nothing runs until [`Core::session_start`].
    pub fn session_new(
        &self,
        project: &str,
        task: &str,
        options: &SessionOptions,
    ) -> Result<Session> {
        let (_, task) = self.task(project, task)?;
        if let Some(agent) = &options.agent {
            self.agents_now().backend(agent)?;
        }
        self.session_insert(task.id, options)
    }

    /// Makes a session in task `task_id` as `options` say, under the supervision its role
    /// holds on its agent if it holds one (`roles::holds`), keeping the one asked for to put
    /// back when the role is taken off. A role there is not is refused.
    ///
    /// A model or effort `options` leave to the agent is the role's default from the user's
    /// settings, where it has one and the agent offers its model on the session's account
    /// (`role_defaults`): whoever
    /// makes the session, a choice of theirs wins over the role's. The supervision a role
    /// that changes no files starts in is its default there too, plan mode or Auto, and wins
    /// over the one asked for, as the role's own does.
    ///
    /// Its account is the one `options` choose, or by default its task's, where that is for
    /// its agent (`accounts.rs`).
    pub(crate) fn session_insert(&self, task_id: i64, options: &SessionOptions) -> Result<Session> {
        let role = options.role.as_deref().map(roles::known).transpose()?;
        let agent = options.agent.as_deref().unwrap_or(DEFAULT_AGENT);
        let account = self.account_for_session(task_id, agent, &options.account)?;
        let defaults = self.role_defaults(role, agent, account.as_deref())?;
        let (supervision, before) = roles::starts_in(defaults.holds, options.supervision);
        let options = SessionOptions {
            supervision,
            model: options.model.clone().or(defaults.model),
            effort: options.effort.or(defaults.effort),
            account: AccountChoice::resolved(account),
            ..options.clone()
        };
        let store = self.store();
        let session = store.session_insert(task_id, &options)?;
        store.session_set_supervision_before_role(session.id, before)?;
        Ok(session)
    }

    /// Makes a session in `task` whose first message is `prompt`, before it is sent: called
    /// by the title in `options`, or after the start of the prompt until something names it
    /// better, as a session is after its first message.
    pub(crate) fn session_for_prompt(
        &self,
        task: &Task,
        options: &SessionOptions,
        prompt: &str,
    ) -> Result<Session> {
        let given = options
            .title
            .as_deref()
            .map(|title| shortened(title, MAX_TITLE_CHARS))
            .filter(|title| !title.is_empty());
        let named = given.is_some();
        let options = SessionOptions {
            title: Some(given.unwrap_or_else(|| title_from(prompt))),
            ..options.clone()
        };
        let session = self.session_insert(task.id, &options)?;
        if !named {
            self.name_later(session.id, prompt);
        }
        Ok(session)
    }

    /// A task's sessions, oldest first.
    pub fn sessions(&self, project: &str, task: &str) -> Result<Vec<Session>> {
        let (_, task) = self.task(project, task)?;
        self.store().sessions(task.id)
    }

    /// The session with this id.
    pub fn session(&self, id: i64) -> Result<Session> {
        self.store().session_by_id(id)
    }

    /// Everything a session has said and been told, oldest first.
    ///
    /// What other Swarmed processes stored is published first ([`Core::notice_others`]). A
    /// front end that adds what it hears to what it read uses [`Core::session_history`], which
    /// says where the read ends.
    pub fn session_events(&self, id: i64) -> Result<Vec<AgentEvent>> {
        Ok(self.session_history(id, false)?.events)
    }

    /// Everything a session has said and been told, oldest first, and the id of the last
    /// event the read covered ([`SessionHistory::upto`]).
    ///
    /// What other Swarmed processes stored is published first ([`Core::notice_others`]), and
    /// what is stored after the read is left out, and published later. The read can hold an
    /// event not heard yet: this process publishes its own events only after storing them,
    /// and a front end may hear one only after the answer. It holds every event of the session
    /// up to `upto`, so a front end that reads this and then adds only the events it hears with
    /// a higher id ([`SessionEvent::event_id`]) shows each once.
    ///
    /// With `waiting`, the answer is only what the session still waits on, and everything else of
    /// the history is left out: [`Core::session_waiting`].
    pub fn session_history(&self, id: i64, waiting: bool) -> Result<SessionHistory> {
        if waiting {
            return self.session_waiting(id);
        }
        self.store().session_by_id(id)?;
        self.events_noticed(id)
    }

    /// The commands and skills a message to this session can call by starting with `/`.
    ///
    /// They are known from the last time the session's agent started. A session that has not
    /// run yet, or `None`, gets what the newest session on the same agent reported, which may
    /// differ where projects bring their own commands. The skills are read from Claude Code's
    /// files of the session's account, or the main account's for `None`.
    pub fn slash_commands(&self, session: Option<i64>) -> Result<Vec<SlashCommand>> {
        let asked = session.map(|id| self.session(id)).transpose()?;
        let agent = asked.as_ref().map_or_else(
            || DEFAULT_AGENT.to_string(),
            |session| session.agent.clone(),
        );
        let claude = asked.as_ref().map_or_else(
            || self.paths.main_claude(),
            |session| self.claude_dirs_of(session),
        );
        let init = self.store().latest_init(session, &agent)?;
        let mut commands = match init {
            Some(AgentEvent::Init { slash_commands, .. }) => slash_commands,
            _ => vec![],
        };
        // The skills Swarmed hands over when called by name: the ones shared with this agent,
        // and for an agent that does not answer to its own (`Capabilities::answers_to_own_skills`),
        // its own skills as well.
        let worktree = match session {
            Some(id) => self.worktree_of_session(id),
            None => None,
        };
        let skills = self
            .paths
            .skills_by_name(&agent, worktree.as_deref(), &claude);
        let known: HashSet<String> = commands.iter().cloned().collect();
        let names = skills.into_iter().map(|skill| skill.name);
        commands.extend(names.filter(|name| !known.contains(name)));
        Ok(crate::commands::offered(&agent, commands))
    }

    /// Where session `id` works, if its task is still there.
    fn worktree_of_session(&self, id: i64) -> Option<PathBuf> {
        let session = self.session(id).ok()?;
        let task = self.store().task_by_id(session.task_id).ok()??;
        Some(task.worktree_path)
    }

    /// Every event of every running session, from now on.
    ///
    /// A receiver that falls more than [`EVENT_BUFFER`] events behind gets a `Lagged` error
    /// and should reload the affected history with [`Core::session_events`].
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<SessionEvent> {
        self.live.bus.subscribe()
    }

    /// The ids of the sessions whose agent is running.
    #[must_use]
    pub fn running_sessions(&self) -> Vec<i64> {
        let mut ids: Vec<i64> = self.live.commands().keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// Starts the agent for a session, continuing its conversation if it has one. Does
    /// nothing if it is already running. A closed session is refused: it has to be reopened
    /// first, so that no agent is at work where no list shows it. So is one whose agent another
    /// Swarmed on the same data runs ([`Error::RunsElsewhere`]): a second agent would take the
    /// conversation over from it. So is an interactive helper ([`Error::InteractiveHelper`]),
    /// whose Claude Code runs in its terminal (`helpers.rs`). And so is one that took in a
    /// conversation of Claude Code's while another Claude Code has it open
    /// ([`Error::OpenElsewhere`], `outside.rs`), or whether one has cannot be checked
    /// ([`Error::OpenUnchecked`]), and one in whose worktree a file sets up an MCP server under a
    /// name kept for Swarmed's own tools ([`Error::ServerNameKept`], `repo_servers.rs`).
    ///
    /// Every event is stored before it is published, so history survives a front end that
    /// stops listening. Must be called from within a tokio runtime.
    pub fn session_start(&self, id: i64, auth: Auth) -> Result<()> {
        let session = self.session(id)?;
        if self.store().session_is_closed(id)? {
            return Err(Error::SessionClosed(id));
        }
        // Its Claude Code runs in its terminal, or no longer runs at all (`helpers.rs`).
        if session.interactive {
            return Err(Error::InteractiveHelper(id));
        }
        // Most calls find the agent running, and then nothing needs working out.
        if self.live.is_running(id) {
            return Ok(());
        }
        // Asked before the agent's start is worked out, which takes a while; `launch` asks
        // again, and has the last word.
        if self.runs_elsewhere(id) {
            return Err(Error::RunsElsewhere(id));
        }
        let task = self
            .store()
            .task_by_id(session.task_id)?
            .ok_or(Error::SessionNotFound(id))?;
        let spool = self.paths.view_spool(id);
        let backend = self.agents_now().backend(&session.agent)?;
        // Worked out before the running sessions are locked: reading settings, other agents'
        // configuration and the keychain takes a while, and nobody else's message, answer or
        // stop is to wait for that.
        let agent = session.agent.clone();
        let on = (agent.clone(), session.account.clone());
        let Worked {
            spec,
            repolore,
            devices,
            server,
        } = self.worked_out(session, task, &spool, auth)?;
        let reread = self.reread_for(on, &backend, &spec.auth);
        let shared = Shared {
            store: Arc::clone(&self.store),
            live: Arc::clone(&self.live),
            terminals: Arc::clone(&self.terminals),
            paths: self.paths.clone(),
            spool,
            agent,
            backend,
            spec,
            repolore,
            devices,
            server,
            reread,
        };
        launch(shared, id, Launch::UnlessRunning)?;
        // The refresh a hook in Claude Code would start, for the built-in's index.
        if repolore == RepoloreUse::Builtin {
            self.repolore_refresh();
        }
        // Something works on its task again.
        self.bring_back_session(id)
    }

    /// Everything the agent of `session`, which works in `task`, is started with, and which
    /// repolore that gives it (`builtin_mcp.rs`), as [`Core::worked_out`] has them.
    pub(crate) fn spec_for(
        &self,
        session: Session,
        task: Task,
        spool: &Path,
        auth: Auth,
    ) -> Result<(SessionSpec, RepoloreUse)> {
        let worked = self.worked_out(session, task, spool, auth)?;
        Ok((worked.spec, worked.repolore))
    }

    /// Everything the agent of `session`, which works in `task`, is started with, which
    /// repolore that gives it (`builtin_mcp.rs`), and which of the task's devices it names. The
    /// sign-in `auth` asks for is the session's account's, where it has one (`accounts.rs`);
    /// one whose account was removed is refused.
    fn worked_out(&self, session: Session, task: Task, spool: &Path, auth: Auth) -> Result<Worked> {
        let auth = self.auth_of_session(&session, auth)?;
        // What is read of Claude Code's files: those of the Claude Code it starts, its
        // account's directory for an account's login, else `~/.claude` (`accounts.rs`).
        let claude = self.paths.claude_dirs_started(&auth);
        let settings = self.settings()?;
        let repo = self.repo_or_worktree(&task)?;
        // The same for everything that reads an agent's own files for this start.
        let at = Where {
            paths: &self.paths,
            repo: &repo,
            worktree: Some(&task.worktree_path),
            claude: &claude,
        };
        let can = self.agents_now().capabilities(&session.agent);
        let server = ServerName::of(&can, &self.paths)?;
        let mut mcp_servers = self.mcp_servers_for(&session.agent, at, &server)?;
        let mut own = self.own_mcp_servers()?;
        // Before any is left out by name, so that every other repolore is seen.
        let repolore = builtin_mcp::repolore_use(&session.agent, at, &mcp_servers, &mut own);
        // One set up here goes before another agent's of the same name.
        mcp_servers.retain(|shared| own.iter().all(|server| server.name != shared.name));
        mcp_servers.extend(own);
        // The user's own browser servers act on the task's browser, through the session's
        // address, which its agent and what it runs also find in a variable.
        let browser = self.browser_for_agent((&session, at), &task, &mut mcp_servers);
        // Its simulator servers use the task's simulator, once it is made.
        let devices = self.devices_for_agent((&session, at), (&task, &settings), &mut mcp_servers);
        mcp_servers.extend(self.own_tools(session.id, spool, &server));
        let endpoint = browser.as_ref().map(|browser| browser.endpoint.as_str());
        // The variables name the devices the servers and the guidance do: one reading of them.
        let ids = devices.as_ref().map(|devices| &devices.ids);
        let mut env = self.agent_env(&session, &task, endpoint, ids)?;
        // Its own git goes through the repository's hooks, as a commit of the user's does.
        let hooks = self.git_hooks_for((&session, &task), &env)?;
        if let Some(hooks) = &hooks {
            hooks.add_to(&mut env);
        }
        // What it is for and who works with it; the others only where it can reach them.
        let relations = self.store().relations(session.id)?;
        let reach = self.tool_server.is_some().then_some(&relations);
        let role = session.role.as_deref().and_then(roles::find);
        let terms = roles::Terms::by(&settings, role, &session.agent);
        let team = roles::section(role, terms, reach);
        // A copy of a conversation begun outside Swarmed is told so on every start.
        let taken_in = self.store().latest_event(session.id, "taken_in")?;
        // A group's task is a task here: no conversation is taken into its folder, which is
        // none Swarmed matches one to (`outside.rs`), and it takes no commit to start at.
        let chat = self.is_chat(&task);
        let copied = outside::copy_guidance(taken_in.as_ref(), &task.worktree_path, chat);
        let told = Guided {
            browser: browser.as_ref(),
            devices: devices.as_ref(),
            team: team.as_deref(),
            helper_of: session.parent.filter(|_| session.interactive),
            copied: copied.as_deref(),
            hooks: hooks.as_ref(),
            claude: &claude,
            server: &server,
        };
        let guidance = self.guidance(&settings, &session.agent, &task, told)?;
        let spec = SessionSpec {
            mcp_servers,
            skills: self.skills_had(&session.agent, &task.worktree_path, &claude),
            env,
            append_system_prompt: Some(guidance),
            cwd: task.worktree_path,
            model: session.model,
            supervision: session.supervision,
            effort: session.effort,
            fast: session.fast,
            compact_window: session.compact_window,
            auth,
            resume_at: rewind::resume_at(&self.session_events(session.id)?),
            resume: session.agent_session_id,
            // Showing a view changes nothing, so it is never worth a question. No other tool of
            // Swarmed's is on it: the session tools start and reach agents, and `show_browser`
            // navigates with the task's logins. A role uses its session tools unasked instead
            // (`roles::uses_unasked`).
            allowed_tools: vec![SHOW_HTML_FOR_CLAUDE.to_string()],
            private_dir: Some(self.private_dir(session.id)),
            artifacts: settings.claude_artifacts,
            cost_before: self.store().latest_cost(session.id)?,
            ..SessionSpec::default()
        };
        Ok(Worked {
            spec,
            repolore,
            devices: devices.map(|devices| devices.ids),
            server,
        })
    }

    /// The variables the agent of `session`, which works in `task`, is started with: the stored
    /// API keys (not for one that has only its own sign-in, as Claude Code has), what the task's
    /// environment sets, the repository's secrets on top of that (`secrets.rs`), then which
    /// session it is, `devices`, the ids of the task's devices already made
    /// (`devices/agents.rs`), and `browser`, the address of the task's browser. No secret takes
    /// the place of the session or the browser: a secret's name never starts with `SWARMED_`.
    /// The devices' take the place of any variable or secret of their names (`ANDROID_SERIAL` is
    /// `adb`'s own), so that nothing names another device.
    fn agent_env(
        &self,
        session: &Session,
        task: &Task,
        browser: Option<&str>,
        devices: Option<&DeviceIds>,
    ) -> Result<SecretEnv> {
        let can = self.agents_now().capabilities(&session.agent);
        let mut env = if can.own_sign_in {
            SecretEnv::default()
        } else {
            self.key_env()?
        };
        // What the task's environment sets for its hooks, the agent working in it gets too.
        env.0.extend(self.task_env(task)?);
        // A secret takes the place of a variable of its name, which is then not there at all.
        let secrets = self.project_secret_env(task)?;
        env.0
            .retain(|(name, _)| secrets.iter().all(|(secret, _)| secret != name));
        env.0.extend(secrets);
        // And which session it is, so that a session it starts from its shell with the command
        // line works for this one. A chat gets no `SWARMED_*` variables: it is no task. A
        // group's task is one, though it has no variables of a task's of its own.
        if !self.is_chat(task) {
            env.0
                .push((SESSION_ENV.to_string(), session.id.to_string()));
        }
        if let Some(ids) = devices {
            let devices = device_agents::env(ids);
            env.0
                .retain(|(name, _)| devices.iter().all(|(device, _)| device != name));
            env.0.extend(devices);
        }
        if let Some(browser) = browser {
            env.0
                .push((browser::BROWSER_ENV.to_string(), browser.to_string()));
        }
        Ok(env)
    }

    /// Starts session `id`'s agent again, if it runs here, with the variables, MCP servers and
    /// guidance a start works out now ([`Core::worked_out`]) in place of those it was started
    /// with: at once if it is between turns, else when its turn is over (`Restart::Renewed`).
    /// For the session that asked for a repository's secret once the user kept or removed it,
    /// and for a task's sessions once one of its devices is made, made again or moved, which
    /// the variables, the simulator servers and the guidance name (`devices/agents.rs`): a
    /// process takes them only when it starts.
    pub(crate) fn restart_with_new_environment(&self, id: i64) {
        // The sign-in it runs with, which says whose Claude Code files are read.
        let Some(auth) = self.live.auth_of(id) else {
            return;
        };
        let Ok(session) = self.session(id) else {
            return;
        };
        let status = session.status;
        let renewed = self.task_of(&session).and_then(|task| {
            let spool = self.paths.view_spool(id);
            self.worked_out(session, task, &spool, auth)
        });
        let restart = renewed.map_or(Restart::Afresh, |worked| {
            Restart::Renewed(Renewed::from(worked))
        });
        self.live
            .restart_when_idle(&self.store, id, status, restart);
    }

    /// The ids of the task's devices the agent of session `id` was started with, if it runs
    /// here in a task, which a chat is not.
    pub(crate) fn devices_started_with(&self, id: i64) -> Option<DeviceIds> {
        self.live.devices_started_with(id)
    }

    /// The ids of the task's devices the agent of session `id` names: those it was started
    /// with, or those it is to be started again with once its turn is over. `None` if it does
    /// not run here, runs in a chat, or is to start afresh, through everything a start works
    /// out.
    pub(crate) fn devices_known(&self, id: i64) -> Option<DeviceIds> {
        self.live.devices_known(id)
    }

    /// The folder for what the agent of session `id` is handed as a file, and for the scripts
    /// its git runs (`git_hooks.rs`).
    pub(crate) fn private_dir(&self, id: i64) -> PathBuf {
        let folder = self.paths.data_dir.join(PRIVATE_DIR);
        folder.join(id.to_string())
    }

    /// What every agent is told by Swarmed, on top of what it knows by itself: the user's own
    /// rules, if they wrote any; to keep to its task's branch and worktree, or in a chat that
    /// it has neither; the hooks its commits and pushes go through (`git_hooks.rs`); where a
    /// conversation it took in as a copy began (`outside.rs`); about
    /// the other sessions, when there is a tool server to reach them through; its role, and who
    /// of the others works with it; about the task's browser, when the session has an address
    /// of it; about the task's devices, for each platform the settings pick one for; about
    /// showing views, when the user has those switched on; and about interactive helpers,
    /// being one or able to start one (`helpers.rs`).
    fn guidance(
        &self,
        settings: &Settings,
        agent: &str,
        task: &Task,
        told: Guided<'_>,
    ) -> Result<String> {
        let Guided {
            browser,
            devices,
            team,
            helper_of,
            copied,
            hooks,
            claude,
            server,
        } = told;
        let rules = settings.rules.trim();
        let rules = (!rules.is_empty()).then(|| format!("{RULES_HEADING}\n{rules}"));
        let branch = self.where_it_works(task)?;
        let tools = self.tool_server.as_ref();
        let sessions = tools.map(|_| peers::instructions(server));
        // Handed over through the tool server, so only worth naming when there is one.
        let worktree = &task.worktree_path;
        let skills = tools.and_then(|_| self.skills_guidance(agent, worktree, claude, server));
        // Not only with session tools: it tells Claude Code to use its `Artifact` tools.
        let helpers = self.helpers_guidance(agent, helper_of, settings.claude_artifacts);
        let views = settings.html_views.then(|| views::instructions(server));
        let browser = browser.map(|browser| browser::instructions(browser, settings.browser_sites));
        let devices = devices.and_then(device_agents::instructions);
        let hooks = hooks.map(GitHooks::guidance);
        let parts = [
            rules.as_deref(),
            Some(branch.as_str()),
            hooks.as_deref(),
            copied,
            sessions.as_deref(),
            team,
            helpers.as_deref(),
            skills.as_deref(),
            browser.as_deref(),
            devices.as_deref(),
            views.as_deref(),
        ];
        let parts: Vec<&str> = parts.into_iter().flatten().collect();
        Ok(parts.join("\n\n"))
    }

    /// What an agent is told of where it works: a task's branch and worktree, a chat's
    /// folder with neither, or a group's task's folder with its members' worktrees and
    /// branches. A group's whose members cannot be read fails the start, rather than tell
    /// its agent of none.
    fn where_it_works(&self, task: &Task) -> Result<String> {
        if self.is_chat(task) {
            return Ok(chats::INSTRUCTIONS.to_string());
        }
        if self.is_group_task(task) {
            let members = self.group_task_members(task)?;
            return Ok(groups::instructions(&members));
        }
        Ok(publish::worktree_instructions(&task.branch))
    }

    /// Swarmed's own tool server, for every agent, when a front end said where it is, under the
    /// name `server`. It is told which session it serves, where to leave views, and where the core
    /// listens.
    fn own_tools(&self, session: i64, spool: &Path, server: &ServerName) -> Option<McpServer> {
        let executable = self.tool_server.as_ref()?;
        // An empty value overrides any socket inherited from an enclosing Swarmed session.
        let socket = lock(&self.session_tools)
            .as_ref()
            .map_or_else(String::new, |tools| {
                tools.socket.to_string_lossy().into_owned()
            });
        let env = [
            (VIEW_SPOOL_ENV, spool.to_string_lossy().into_owned()),
            (SESSION_ENV, session.to_string()),
            (SOCKET_ENV, socket),
        ];
        Some(McpServer {
            name: server.as_str().to_string(),
            transport: McpTransport::Stdio {
                command: executable.to_string_lossy().into_owned(),
                args: vec![TOOL_SERVER_ARG.to_string()],
                env: env
                    .into_iter()
                    .map(|(name, value)| (name.to_string(), value))
                    .collect(),
            },
        })
    }

    /// The MCP servers of the other agents that a session on `agent` lacks: see `mcp_pool`.
    /// Each agent's are read from its own configuration now, so one added there since is in;
    /// Claude Code's from its files in `at`, the session's account's for its own sessions. An
    /// agent that has Swarmed's own under a name of this installation's own, `server`, gets none
    /// of a name that is Swarmed's ([`ServerName::is_own`]); Claude Code gets them all.
    fn mcp_servers_for(
        &self,
        agent: &str,
        at: Where<'_>,
        server: &ServerName,
    ) -> Result<Vec<McpServer>> {
        if !self.agents_now().gets_shared_mcp_servers(agent)? {
            return Ok(vec![]);
        }
        let mut shared = mcp_pool::shared_mcp_servers(agent, at);
        if *server != ServerName::Plain {
            shared.retain(|other| !server.is_own(&other.name));
        }
        Ok(shared)
    }

    /// The repository `task` is in, for what an agent keeps by folder. A chat and a group have
    /// none: the folder they work in stands in for it.
    fn repo_or_worktree(&self, task: &Task) -> Result<PathBuf> {
        let project = self.store().project_by_id(task.project_id)?;
        let repo = project.and_then(|project| project.repo().ok().map(Path::to_path_buf));
        Ok(repo.unwrap_or_else(|| task.worktree_path.clone()))
    }

    /// Gives a session a title of the user's choosing.
    pub fn session_rename(&self, id: i64, title: &str) -> Result<Session> {
        self.session(id)?;
        let title = shortened(title, MAX_TITLE_CHARS);
        if title.is_empty() {
            return Err(Error::EmptyTitle);
        }
        rename(&self.store, &self.live, id, title)?;
        self.session(id)
    }

    /// Has the session named after its first message by its own agent (`naming.rs`), if the
    /// user wants that and something can do it. Until the name arrives the title is the start
    /// of the message.
    pub(crate) fn name_later(&self, id: i64, prompt: &str) {
        let Ok(session) = self.store().session_by_id(id) else {
            return;
        };
        // The session's agent and worktree, to find a skill the message calls by.
        let task = self.store().task_by_id(session.task_id).ok().flatten();
        let worktree = task.as_ref().map(|task| task.worktree_path.as_path());
        let claude = self.claude_dirs_of(&session);
        let asked = self.naming_prompt(prompt, (Some(&session.agent), worktree), &claude);
        let limit = crate::naming::SESSION_TIMEOUT;
        // On the session's account; one whose account is gone is not named on another.
        let Ok(account) = self.session_account_dir(&session) else {
            return;
        };
        let Some(naming) = self.naming(&session.agent, asked, limit, account) else {
            return;
        };
        let (store, live) = (Arc::clone(&self.store), Arc::clone(&self.live));
        let naming = name_session(naming, store, live, (id, prompt.to_string()));
        drop(tokio::spawn(naming));
    }

    /// Starts a turn with `text` in a running session. A message that is one of the agent's
    /// own commands which Swarmed shows or asks about itself starts no turn: that is done
    /// instead.
    pub fn session_send(&self, id: i64, text: &str) -> Result<()> {
        if self.command_taken(id, text, None)? {
            return Ok(());
        }
        self.send_as(id, text, Origin::default()).map(drop)
    }

    /// Starts session `id`'s agent if it is not running and starts a turn with `text`, as
    /// [`Core::send_as`] does, for a message that is sent now and has no queue to wait in. An agent
    /// that ended between the two, with nothing recorded yet, is started once more, and no
    /// further: one that ends at every start would be started for ever. Must be called from within
    /// a tokio runtime.
    pub(crate) fn send_starting(
        &self,
        (id, auth): (i64, Auth),
        text: &str,
        origin: &Origin,
    ) -> Result<Reached> {
        let start = || self.session_start(id, auth.clone());
        handover::started_and_sent(start, || self.send_as(id, text, origin.clone()))
    }

    /// Starts a turn with `text` in a running session, whatever `text` is, recorded as from
    /// whom `origin` says, and says whether its agent has it ([`send_text`]).
    pub(crate) fn send_as(&self, id: i64, text: &str, origin: Origin) -> Result<Reached> {
        self.live.sender(id)?;
        let unnamed = self.session(id)?.title.is_empty();
        let with = (&*self.terminals, &self.paths);
        let reached = send_text(&self.store, &self.live, with, id, text, origin)?;
        if unnamed {
            self.name_later(id, text);
        }
        Ok(reached)
    }

    /// Lets a pending permission request go ahead. Does nothing if it is no longer pending.
    pub fn session_allow(&self, id: i64, request_id: &str) -> Result<()> {
        let request_id = request_id.to_string();
        self.decide(id, AgentCommand::Allow { request_id }, DecidedBy::User)
            .map(drop)
    }

    /// Answers the questions a pending request puts to the user, each by its text: the
    /// agent's tool goes ahead with them. Does nothing if the request is no longer pending.
    pub fn session_answer(
        &self,
        id: i64,
        request_id: &str,
        answers: BTreeMap<String, String>,
    ) -> Result<()> {
        let request_id = request_id.to_string();
        let command = AgentCommand::Answer {
            request_id,
            answers,
        };
        self.decide(id, command, DecidedBy::User).map(drop)
    }

    /// Refuses a pending permission request; the agent is shown `reason`. Does nothing if it
    /// is no longer pending.
    pub fn session_deny(&self, id: i64, request_id: &str, reason: &str) -> Result<()> {
        let (request_id, reason) = (request_id.to_string(), reason.to_string());
        let command = AgentCommand::Deny { request_id, reason };
        self.decide(id, command, DecidedBy::User).map(drop)
    }

    /// Records the decision `command` is, so every front end sees it at once, then passes it
    /// to the agent: the user's, on the Mac or on a paired device, or that of the architect the
    /// session works for. Says whether it counted: not where the request no longer waits.
    pub(crate) fn decide(&self, id: i64, command: AgentCommand, by: DecidedBy<'_>) -> Result<bool> {
        let commands = self
            .live
            .sender(id)
            .map_err(|error| self.or_elsewhere(id, error))?;
        let (request_id, allowed) = match &command {
            AgentCommand::Allow { request_id } | AgentCommand::Answer { request_id, .. } => {
                (request_id.clone(), true)
            }
            AgentCommand::Deny { request_id, .. } => (request_id.clone(), false),
            _ => return Ok(false),
        };
        let deciding = lock(&self.live.deciding);
        if !self.live.is_open(id, &request_id) {
            return Ok(false);
        }
        let answered = AgentEvent::PermissionAnswered {
            request_id: request_id.clone(),
            allowed,
            by_session: by.in_place().map(|by| by.architect.id),
        };
        let plan_approved = allowed && self.is_plan_request(id, &request_id)?;
        // A role that changes no files keeps its session from that once its plan is approved
        // too: the agent is told how to hand it on, in an answer that keeps it planning, since
        // allowing the plan would end its plan mode with the go-ahead to start changing things.
        // A role that hands its plan on to sessions it starts and follows then leaves plan mode
        // for the supervision its role names, so that the user is not asked about each step;
        // a reviewer held in plan mode, by the user's role defaults or its agent, stays there.
        let kept = if plan_approved {
            self.approved_kept(id, by.in_place())?
        } else {
            None
        };
        let handover = self.live.handover(id);
        let held = lock(&handover);
        // The agent may have ended since, which closed the request: recorded after that, the
        // decision would show the session at work.
        if !self.live.is_open(id, &request_id) {
            return Ok(false);
        }
        self.live.note(&self.store, id, answered)?;
        drop(held);
        drop(deciding);
        let (command, handed_on) = match kept {
            Some((reason, then)) => (AgentCommand::Deny { request_id, reason }, then),
            None => (command, None),
        };
        let leaves = plan_approved && matches!(command, AgentCommand::Allow { .. });
        commands
            .send(command)
            .map_err(|_| Error::SessionNotRunning(id))?;
        if leaves {
            self.leave_plan_mode(id, by)?;
        }
        if let Some(wanted) = handed_on {
            let agent = self.session(id)?.agent;
            self.supervise(id, by.goes_on_in(&agent, wanted))?;
        }
        Ok(true)
    }

    /// Whether `request_id` is the session's agent presenting its plan.
    pub(crate) fn is_plan_request(&self, id: i64, request_id: &str) -> Result<bool> {
        // A plan is the only thing asked while it is open, so it is the latest request.
        let latest = self.store().latest_event(id, "permission_request")?;
        Ok(matches!(
            latest,
            Some(AgentEvent::PermissionRequest { request_id: asked, tool_name, .. })
                if asked == request_id && tool_name == PLAN_TOOL
        ))
    }

    /// Once its plan is approved the agent carries it out, supervised the way new sessions are.
    /// The agent is told, since by itself it would fall back to asking about everything. Where
    /// new sessions start in plan mode it asks, and so it does where they start in one in which it
    /// asks nothing, once a paired device approved the plan (`from_device.rs`).
    fn leave_plan_mode(&self, id: i64, by: DecidedBy<'_>) -> Result<()> {
        let session = self.session(id)?;
        if session.supervision != Supervision::Plan {
            return Ok(());
        }
        let default = self.settings()?.default_supervision;
        let wanted = match default {
            Supervision::Plan => Supervision::Ask,
            _ => default,
        };
        self.supervise(id, by.goes_on_in(&session.agent, wanted))
            .map(drop)
    }

    /// Puts session `id` under `supervision`, as the core does by itself (a plan approved, a
    /// role set or taken off), its other settings as they are. Unlike the user's own change,
    /// it leaves what the session's role took the place of as it is.
    pub(crate) fn supervise(&self, id: i64, supervision: Supervision) -> Result<Session> {
        let session = self.session(id)?;
        let settings = SessionSettings {
            supervision,
            ..SessionSettings::of(&session)
        };
        self.configure(id, &settings)
    }

    /// Puts a session that has not begun on another agent, with that agent's default model.
    ///
    /// Only before the first message reaches an agent: from then on the agent holds the
    /// conversation, and another would not know what was said. A fork has not begun either,
    /// since what it starts from is handed to its agent as text. A copy of Claude Code's
    /// conversation taken in has, until its first start forks it (`outside.rs`): only Claude
    /// Code can.
    ///
    /// A role whose supervision differs on the new agent holds the session again there
    /// (`roles::holds`): a reviewer's Auto counts only on an agent that judges each action in it,
    /// as Claude Code does, and is plan mode on any other. One that holds the same on both
    /// leaves it as it is, the user's own choice included. Its account is chosen again, as a new
    /// session's on that agent is by default (`accounts.rs`).
    pub fn session_set_agent(&self, id: i64, agent: &str) -> Result<Session> {
        let session = self.session(id)?;
        if session.agent == agent {
            return Ok(session);
        }
        self.agents_now().backend(agent)?;
        self.refuse_begun(&session)?;
        let account = self.account_for_session(session.task_id, agent, &AccountChoice::Default)?;
        let store = self.store();
        store.session_set_agent(id, agent)?;
        store.session_set_account(id, account.as_deref())?;
        drop(store);
        let role = session.role.as_deref().and_then(roles::find);
        if self.role_holds(role, &session.agent)? != self.role_holds(role, agent)? {
            self.role_supervision(&self.session(id)?, role)?;
        }
        self.session(id)
    }

    /// Refuses [`Error::SessionBegun`] once `session` has talked to its agent, which holds the
    /// conversation from then on: while it runs, once it has the agent's own id for it, and
    /// while it holds a copy of Claude Code's conversation that its first start is still to
    /// fork, which holds it as much as one that resumes it does (`outside.rs`).
    pub(crate) fn refuse_begun(&self, session: &Session) -> Result<()> {
        let running = self.live.sender(session.id).is_ok();
        let to_fork = self.store().awaits_fork(session.id)?;
        if running || session.agent_session_id.is_some() || to_fork {
            return Err(Error::SessionBegun(session.id));
        }
        Ok(())
    }

    /// Stops the current turn. The session stays running, and the first message waiting in
    /// its queue goes the moment the turn has ended, as after a turn that ended well.
    ///
    /// A session that counts as busy though no agent runs for it, which a Swarmed that ended
    /// in the middle of a turn leaves behind, is put right instead: its turn is recorded as
    /// stopped, and its queue left as it is. One whose agent another Swarmed runs is refused
    /// ([`Error::RunsElsewhere`]).
    pub fn session_interrupt(&self, id: i64) -> Result<()> {
        // Busy with no agent here is not left over when another Swarmed runs it: its turn is
        // under way there, and only that one can stop it.
        if !self.live.is_running(id) && self.runs_elsewhere(id) {
            return Err(Error::RunsElsewhere(id));
        }
        // The user is back: the session goes on when they say, not when a limit resets.
        continuation::cancel(&self.store, &self.live, id)?;
        // A site question open after the turn is no turn under way ([`Live::agent_busy`]).
        let busy = || self.live.agent_busy(&self.store, id);
        // Whether the turn is under way is asked before it is stopped, and under the lock its
        // end is dealt with under, so the end finds the session marked however soon it comes.
        let mut pressing = self.live.queues.pressing();
        let under_way = busy();
        let stopped = self.live.interrupt(id);
        if let (Ok(run), true) = (&stopped, under_way) {
            pressing.insert(id, *run);
        }
        drop(pressing);
        if stopped.is_ok() || !busy() {
            return stopped.map(drop);
        }
        let ended = AgentEvent::TurnDone {
            is_error: true,
            result: Some("the agent was no longer running".to_string()),
            cost_usd: None,
            duration_ms: None,
            tokens: None,
        };
        self.live.note(&self.store, id, ended)
    }

    /// Puts the sessions that count as busy back to idle: for a front end that has just
    /// started, when no agent runs yet and whatever says otherwise is left from a Swarmed that
    /// ended in the middle of a turn. Says how many there were. What their agents left in the
    /// background went with them, which is recorded as the end those agents never reported, and
    /// so are the actions run in the background that such a Swarmed did not end
    /// (`action_runs.rs`).
    ///
    /// A session whose agent runs, in another Swarmed or in this one, is as busy as it says
    /// and is passed over. An interactive helper whose Claude Code went with its Swarmed is
    /// recorded as ended (`helpers.rs`). Every front end is told to read the tree again: the
    /// statuses and background counts settled are only on the rows.
    pub fn sessions_settle(&self) -> Result<usize> {
        let mut running = self.sessions_run_elsewhere();
        running.extend(lock(&self.live.runs_held).keys());
        // Before the store is held: each end is recorded through it.
        self.helpers_settle(&running)?;
        self.action_runs_settle()?;
        self.sites_settle(&running)?;
        let settled = {
            let store = self.store();
            store.background_settle(&running)?;
            store.sessions_settle(&running)?
        };
        self.live.publish_apart(AgentEvent::TreeChanged);
        Ok(settled)
    }

    /// Stops a session's agent. Its history stays, and [`Core::session_start`] continues it.
    /// Does nothing if it is not running.
    ///
    /// The agent is asked to end by closing its input, and counts as stopped at once. One
    /// that has not gone a few seconds later is killed.
    pub fn session_stop(&self, id: i64) {
        // A turn stopped to send a waiting message ends with the agent: the message waits.
        self.live.queues.pressing().forget(id);
        self.live.stop(id);
    }

    /// Deletes what a session's agent was handed as files, which can hold the secrets of its
    /// MCP servers, the views it showed that nobody read, and the images pasted into it. Best
    /// effort: the session is going, or its task is, and nothing reads them again.
    fn forget_session_files(&self, id: i64) {
        std::fs::remove_dir_all(self.paths.view_spool(id)).ok();
        std::fs::remove_dir_all(self.private_dir(id)).ok();
        self.forget_images(id);
        self.forget_run_lock(id);
    }

    /// Stops the agents of every session of a task, closed ones still on their way out
    /// included, and the actions run in the background in them, and waits until they have
    /// gone: by themselves, or killed for taking too long. For when the task's worktree is
    /// about to go, so that nothing writes into it.
    pub(crate) async fn sessions_ended(&self, task_id: i64) -> Result<()> {
        let ids = self.store().session_ids(task_id)?;
        let mut endings = vec![];
        for &id in &ids {
            self.session_stop(id);
            // Nobody sees its side chat any more: a question still being answered is stopped.
            self.side_questions.stop(id);
            // An interactive helper goes without a word: its parent goes with the task.
            self.helper_forget(id);
            self.terminal_close(id);
            endings.extend(self.live.endings_of(id));
        }
        self.action_runs_ended(&ids).await;
        for ending in endings {
            ending.gone().await;
        }
        Ok(())
    }

    /// Stops session `id`'s agent and waits until every run of it has gone: by itself, or
    /// killed for taking too long.
    pub(crate) async fn session_ended(&self, id: i64) {
        self.session_stop(id);
        for ending in self.live.endings_of(id) {
            ending.gone().await;
        }
    }

    /// Deletes what the sessions of a removed task left behind: messages waiting to be sent,
    /// unread views and private files. Only once the task is gone: a removal that was refused
    /// leaves its sessions as they were.
    pub(crate) fn sessions_forgotten(&self, task_id: i64) -> Result<()> {
        // Read first: the store is let go before the loop, which records in it.
        let ids = self.store().session_ids(task_id)?;
        for id in ids {
            self.live.forget_waiting(id);
            self.forget_session_files(id);
            // Its sessions are in no list any more: none is to be started again for it.
            self.remote_control_closing(id)?;
            continuation::cancel(&self.store, &self.live, id)?;
        }
        Ok(())
    }

    /// Changes a session's model, supervision, effort, fast mode and compact window. A running
    /// agent is told at once: the model applies from its next turn, the supervision from its
    /// next action. An agent takes its effort, fast mode and compact window only when it
    /// starts, so a running one is stopped once its turn is over and continues the
    /// conversation, with the new ones, on the next message. A compact window under
    /// [`MIN_COMPACT_WINDOW`](crate::MIN_COMPACT_WINDOW) is refused
    /// ([`Error::CompactWindowTooSmall`]), with nothing changed.
    ///
    /// This is the user's choice, which wins over what the session's role holds: a role taken
    /// off later leaves the supervision chosen here as it is.
    pub fn session_configure(&self, id: i64, settings: &SessionSettings) -> Result<Session> {
        compacting::refuse_small(settings.compact_window)?;
        let before = self.session(id)?;
        if before.supervision != settings.supervision {
            self.store().session_set_supervision_before_role(id, None)?;
        }
        self.configure(id, settings)
    }

    /// Changes a session's settings as [`Core::session_configure`] does, but only if it is as
    /// `still` says; `None` if it is not, with nothing changed.
    ///
    /// That is looked at as the settings are written, in one statement: what was changed of the
    /// session meanwhile, here or by another process, counts, and is not put back.
    pub(crate) fn session_configure_still(
        &self,
        id: i64,
        settings: &SessionSettings,
        still: Still<'_>,
    ) -> Result<Option<Session>> {
        compacting::refuse_small(settings.compact_window)?;
        let before = self.session(id)?;
        if !self.store().session_configure(id, settings, Some(still))? {
            return Ok(None);
        }
        if before.supervision != settings.supervision {
            self.store().session_set_supervision_before_role(id, None)?;
        }
        self.configured(&before, settings).map(Some)
    }

    /// Changes a session's model alone, and tells its agent as [`Core::session_configure`] does.
    pub(crate) fn session_set_model(&self, id: i64, model: Option<&str>) -> Result<()> {
        let session = self.session(id)?;
        self.store().session_set_model(id, model)?;
        self.settings_told(id, &session.agent, session.status);
        Ok(())
    }

    /// Changes a session's effort alone, and tells its agent as [`Core::session_configure`] does.
    pub(crate) fn session_set_effort(&self, id: i64, effort: Option<Effort>) -> Result<()> {
        let session = self.session(id)?;
        self.store().session_set_effort(id, effort)?;
        self.settings_told(id, &session.agent, session.status);
        Ok(())
    }

    /// Changes a session's settings as [`Core::session_configure`] does, by whoever.
    fn configure(&self, id: i64, settings: &SessionSettings) -> Result<Session> {
        let before = self.session(id)?;
        self.store().session_configure(id, settings, None)?;
        self.configured(&before, settings)
    }

    /// Tells the agent and the front ends that a session's settings were changed to `settings`,
    /// where `before` is the session as it was, and gives it as it is now.
    fn configured(&self, before: &Session, settings: &SessionSettings) -> Result<Session> {
        let id = before.id;
        // Not running is fine: the session starts with the new settings.
        self.settings_told(id, &before.agent, before.status);
        if before.supervision != settings.supervision {
            let supervision = settings.supervision;
            let changed = AgentEvent::SupervisionChanged { supervision };
            self.live.note(&self.store, id, changed)?;
        }
        self.session(id)
    }

    /// Passes the settings session `id` on `agent` has stored now on to its agent if it runs
    /// here, as far as that does not know them: a model and a supervision at once, a model from
    /// its next turn, and an effort, fast mode or compact window by starting it again once its
    /// turn is over, since it takes those only when it starts. `status` is the session's. What
    /// it knows is what it was started with and told since, so a change another process
    /// stored, which only that process's row shows, counts as one too
    /// (`settings_from_elsewhere`).
    ///
    /// The row is read under the lock on the running sessions, where they are told: read
    /// before it, a change stored and told here meanwhile would be told back to what it was.
    /// The store is never held while that lock is taken, so taking the store under it waits
    /// on nothing that waits on it.
    pub(crate) fn settings_told(&self, id: i64, agent: &str, status: SessionStatus) {
        // A running agent knows the default it was started with, and the list it comes from
        // may have changed since.
        let default_model = self.agents_now().default_model(agent);
        let stored = || self.session(id).ok().map(|now| SessionSettings::of(&now));
        if self.live.tell_settings(id, stored, default_model) {
            self.live
                .restart_when_idle(&self.store, id, status, Restart::Settings);
        }
    }

    /// Notes that the user has looked at the session, so it no longer counts as unread.
    ///
    /// One that was unread is told as [`AgentEvent::TreeChanged`], so that every front end
    /// reads the lists again: a session read in one window or on a paired device is read in
    /// every other and in the Dock's count. Read again, it tells nothing.
    pub fn session_mark_read(&self, id: i64) -> Result<()> {
        self.session(id)?;
        let was_unread = self.store().session_mark_read(id)?;
        if was_unread {
            // No event of its own says so, as for a session reopened.
            self.live.publish_apart(AgentEvent::TreeChanged);
        }
        Ok(())
    }

    /// A task's closed sessions, the one closed last first.
    pub fn sessions_closed(&self, project: &str, task: &str) -> Result<Vec<Session>> {
        let (_, task) = self.task(project, task)?;
        self.store().sessions_closed(task.id)
    }

    /// Puts a closed session back in the lists, as it was, and has every front end read the
    /// tree again: its conversation was kept, and its agent starts again with the next
    /// message. Refused for an interactive helper ([`Error::InteractiveHelper`]), whose Claude
    /// Code nothing starts again (`helpers.rs`).
    pub fn session_reopen(&self, id: i64) -> Result<Session> {
        if self.session(id)?.interactive {
            return Err(Error::InteractiveHelper(id));
        }
        self.store().session_reopen(id)?;
        // It is listed again as it stands, unread perhaps, which no event of its own says.
        self.live.publish_apart(AgentEvent::TreeChanged);
        // A put away task comes back with its session.
        self.bring_back_session(id)?;
        self.session(id)
    }

    /// Stops a session's agent and takes the session out of every list. Its history is kept.
    /// With `with_workers`, the open sessions that work for it, however far down and in
    /// whichever task ([`Core::session_descendants`]), are closed with it, the deepest first;
    /// without, they stay open and keep working for it. Returns the sessions closed, `id` last.
    ///
    /// Refused, with nothing closed, while any of them is pinned ([`Error::SessionPinned`],
    /// `pinned.rs`), or while another Swarmed runs the agent of any of them
    /// ([`Error::RunsElsewhere`], which names it): that agent would work on where no list shows
    /// it, and a branch of the tree is never left half closed.
    ///
    /// The user's doing: kept as who closed each (`ClosedBy`).
    pub fn session_close(&self, id: i64, with_workers: bool) -> Result<Vec<i64>> {
        self.close_by(id, with_workers, ClosedBy::User)
    }

    /// Closes session `id` as [`Core::session_close`] does, kept as closed by `by`, and the
    /// sessions closed with it as closed along with it.
    pub(crate) fn close_by(&self, id: i64, with_workers: bool, by: ClosedBy) -> Result<Vec<i64>> {
        self.session(id)?;
        let workers = if with_workers {
            parents::deepest_first(&self.store().session_descendants(id)?)
        } else {
            Vec::new()
        };
        let closing: Vec<i64> = workers.iter().copied().chain([id]).collect();
        self.none_pinned(&closing)?;
        self.none_run_elsewhere(&closing)?;
        let with = ClosedBy::With { session: id };
        for worker in workers {
            self.close_one(worker, with)?;
        }
        self.close_one(id, by)?;
        Ok(closing)
    }

    /// Closes session `id`, whose agent no other Swarmed runs, kept as closed by `by`: as
    /// [`Core::session_close`] does, alone.
    pub(crate) fn close_one(&self, id: i64, by: ClosedBy) -> Result<()> {
        self.close_kept(id, Some(by))
    }

    /// Closes session `id` as [`Core::close_one`] does, kept as closed by `by`, or by nobody
    /// known: for one closed again as it was before (`peer_reopen`).
    pub(crate) fn close_kept(&self, id: i64, by: Option<ClosedBy>) -> Result<()> {
        self.remote_control_closing(id)?;
        continuation::cancel(&self.store, &self.live, id)?;
        self.session_stop(id);
        // Its side chat is no longer shown: a question still being answered is stopped.
        self.side_questions.stop(id);
        // Before its terminal goes, which ends an interactive helper: who closed it decides
        // whether the session it works for is told.
        self.helper_closing(id, by);
        self.terminal_close(id);
        self.action_runs_end(id);
        self.live.forget_waiting(id);
        self.store().session_close(id, by)?;
        self.live.note(&self.store, id, AgentEvent::Closed)
    }

    /// Deletes a session for good, open or closed: its agent is stopped, and its conversation
    /// and what Swarmed kept for it are gone. The task's files and branch are not touched, and
    /// neither is what the agent keeps of the conversation in its own folders. Refused while it
    /// is open and pinned ([`Error::SessionPinned`]), and while another Swarmed runs its agent
    /// ([`Error::RunsElsewhere`]), which only it can stop.
    pub fn session_delete(&self, id: i64) -> Result<()> {
        self.session(id)?;
        self.none_pinned(&[id])?;
        self.none_run_elsewhere(&[id])?;
        self.session_stop(id);
        self.side_questions.stop(id);
        // Its conversation is going, so the agent is not given time to finish anything: it
        // is killed, and whatever it still says meanwhile is dropped. That holds for an
        // earlier run that is still on its way out too.
        for ending in self.live.endings_of(id) {
            ending.discard();
            ending.kill();
        }
        // What its agent would still say is dropped, the end of Remote Control with it.
        self.live.remote_ends(id);
        // An interactive helper's end is nothing to record or tell: the session is going.
        self.helper_forget(id);
        self.terminal_close(id);
        self.action_runs_end(id);
        self.live.forget_waiting(id);
        // Views the agent showed and nobody has read yet. Gone already is as good as removed.
        match std::fs::remove_dir_all(self.paths.view_spool(id)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
        std::fs::remove_dir_all(self.private_dir(id)).ok();
        self.forget_images(id);
        self.forget_run_lock(id);
        self.browser_address_forget(id);
        // The schedules and watches into it go with it, by their key.
        let scheduled = self.store().schedules_into_session(id)?;
        let watched = self.store().watches_into_session(id)?;
        self.store().session_delete(id)?;
        if scheduled {
            self.schedules_changed();
        }
        if watched {
            self.watches_changed();
        }
        // Only told, not recorded: there is no session left to record it in.
        self.live.note(&self.store, id, AgentEvent::Deleted)
    }
}

/// Who closed a session, for the agent that may reopen it to read (`list_sessions`): nothing is
/// refused because of it. Kept with the session as JSON while it is closed, so its kinds are
/// only added, never renamed; one this version does not know is read as nobody. A Swarmed from
/// before it neither keeps it when it closes a session nor forgets it when it reopens one, so
/// with several versions on one data directory it can name who closed a session last time: it
/// is only ever said, which is why that is borne.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub(crate) enum ClosedBy {
    /// The user, in a window or from the command line.
    User,
    /// The agent of session `session`, with `close_session` (`peer_close`).
    Session { session: i64 },
    /// Closed along with session `session`, which it works for however far down, by whoever
    /// closed that one (`with_workers`).
    With { session: i64 },
    /// Task `task` was put away (`put_away.rs`): its own, or the task of a session it works
    /// for, when the user asked to close those too.
    PutAway { task: i64 },
}

/// Who a message is from when the user did not type it now, as it is recorded
/// ([`AgentEvent::UserMessage`]) and waits in a queue (`queue.rs`). The default is the user's
/// own, typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Origin {
    /// Swarmed sent it by itself, when the usage limit that stopped the session reset.
    pub(crate) at_reset: bool,
    /// Swarmed sent it when the user chose to go on after the agent stopped with an error
    /// (`go_on.rs`).
    pub(crate) after_error: bool,
    /// The session whose agent left it, if another session wrote it (`peers.rs`).
    pub(crate) from_session: Option<i64>,
    /// The schedule that sent it at its time, if one did (`schedules.rs`).
    pub(crate) scheduled: Option<Scheduled>,
    /// What a watch saw on GitHub that sent it, if one did (`watches.rs`).
    pub(crate) watched: Option<Watched>,
    /// What of its task's pull request Swarmed sent by itself, if it did (`pull_fixes.rs`).
    pub(crate) pull_fix: Option<PullFix>,
    /// What the agent is told in place of the text recorded, if that differs: a watch's
    /// prompt with what it saw filled in, or the news of a pull request sent by itself,
    /// GitHub's words marked as data either way, or a skill's call without the line that says
    /// which session's agent wrote it (`peers/tasks.rs`). Kept in memory only, and never shown:
    /// the message recorded is the prompt as written, or Swarmed's own line.
    pub(crate) filled: Option<String>,
    /// What the agent is told below it besides: what went along with the message when it was sent
    /// to an agent that ended before it took it in (`sessions/handover.rs`), such as what the user
    /// ran in the terminal, which is worked out only once. Kept in memory only, and never shown.
    pub(crate) along: Option<String>,
    /// The request of session `from_session` it puts to an architect to decide, if it does
    /// (`deciding.rs`). Kept in memory only, while it waits.
    pub(crate) asks: Option<String>,
}

impl Origin {
    /// Who a message kept for its task's setup through a restart is from, `text` being what
    /// was kept: a watch's prompt goes as written, its places unfilled, but its agent is still
    /// told which item it was for (`watches.rs`); any other is the user's own.
    pub(crate) fn kept_again(text: &str, watched: Option<Watched>) -> Self {
        let Some(watched) = watched else {
            return Self::default();
        };
        let filled = format!("{text}\n\n{}", crate::watches::sent_line(&watched));
        Self {
            watched: Some(watched),
            filled: Some(filled),
            ..Self::default()
        }
    }

    /// What the agent is told of the message recorded as `text`.
    pub(crate) fn told<'a>(&'a self, text: &'a str) -> &'a str {
        self.filled.as_deref().unwrap_or(text)
    }

    /// `said`, with what the agent is told below it besides.
    pub(crate) fn with_along(&self, said: String) -> String {
        match &self.along {
            Some(along) => format!("{said}\n\n{along}"),
            None => said,
        }
    }

    /// The message `text` as it is recorded.
    fn recorded(&self, text: &str) -> AgentEvent {
        AgentEvent::UserMessage {
            text: text.to_string(),
            remote: false,
            outside: false,
            at_reset: self.at_reset,
            after_error: self.after_error,
            from_session: self.from_session,
            scheduled: self.scheduled,
            watched: self.watched.clone(),
            pull_fix: self.pull_fix.clone(),
        }
    }

    /// What another session's agent left, or the user's own for `None`.
    pub(crate) fn from_session(from_session: Option<i64>) -> Self {
        Self {
            from_session,
            ..Self::default()
        }
    }
}

/// The move of the task's worktree to another branch since the agent of session `id` last knew
/// where it was, if there was one: by the user, from Swarmed or by hand, or by another session.
/// The agent knows where it is from now on, and so does the watch for moves.
fn moved_since(store: &Mutex<Store>, live: &Live, id: i64) -> Option<(Head, Head)> {
    let now = worktree_seen(store, live, id)?;
    let before = live.branch_known(id, &now)?;
    Some((before, now))
}

/// Takes note of where the task's worktree is as a command goes to the agent of session `id` alone,
/// which is told of no move with it. It counts as seen, so that the end of the command's turn takes
/// no earlier move for one of the agent's own. As what the agent knows it counts only where nothing
/// was known: a move is still to be told with the next message ([`moved_since`]).
fn worktree_noted(store: &Mutex<Store>, live: &Live, id: i64) {
    if let Some(now) = worktree_seen(store, live, id) {
        lock(&live.branches_known).entry(id).or_insert(now);
    }
}

/// Where the worktree of session `id`'s task is now, which the watch for moves knows from now on.
/// `None` for one with no worktree.
fn worktree_seen(store: &Mutex<Store>, live: &Live, id: i64) -> Option<Head> {
    if without_repository(store, id) {
        return None;
    }
    let worktree = {
        let store = lock(store);
        let session = store.session_by_id(id).ok()?;
        store.task_by_id(session.task_id).ok()??.worktree_path
    };
    let now = git::head_now(&worktree)?;
    live.branch_seen(&worktree, &now);
    Some(now)
}

/// What an agent is told along with the user's message when its worktree moved since its last
/// turn, so that it does not carry on as if it were where it left off.
fn moved_note(from: Option<&str>, to: Option<&str>) -> String {
    let on =
        |branch: Option<&str>| branch.map_or_else(|| "no branch".to_string(), |b| format!("`{b}`"));
    format!(
        "<worktree>\nThis task's worktree was moved since your last turn, by the user or by \
         something other than you: it was on {}, and is on {} now, with that branch's files. \
         Carry on there unless the user says otherwise.\n</worktree>",
        on(from),
        on(to)
    )
}

/// What the agent of session `id` is sent in place of `text`, if `text` calls a skill by name.
pub(crate) fn skill_called(
    store: &Mutex<Store>,
    paths: &Paths,
    id: i64,
    text: &str,
) -> Option<String> {
    if !text.starts_with('/') {
        return None;
    }
    let store = lock(store);
    let session = store.session_by_id(id).ok()?;
    let task = store.task_by_id(session.task_id).ok()??;
    let claude = claude_dirs_in(&store, paths, &session);
    drop(store);
    paths.skill_called(&session.agent, &task.worktree_path, text, &claude)
}

/// How `role`, the role of session `id` now, works there by the user's settings
/// (`roles::Terms`), for what its agent is told of the role. Worked out once the message is
/// recorded, so it never fails: settings that cannot be read leave the supervision the role's
/// own and every decision the user's, and a session that cannot be read counts as on the
/// default agent.
fn role_terms(
    store: &Mutex<Store>,
    paths: &Paths,
    id: i64,
    role: Option<&roles::Role>,
) -> roles::Terms {
    if role.is_none_or(|role| role.supervision.is_none()) {
        return roles::Terms::default();
    }
    let agent = lock(store)
        .session_by_id(id)
        .map_or_else(|_| DEFAULT_AGENT.to_string(), |session| session.agent);
    Settings::load(&paths.settings()).map_or_else(
        |_| roles::Terms {
            holds: roles::holds(role, None, &agent),
            decides: false,
        },
        |settings| roles::Terms::by(&settings, role, &agent),
    )
}

/// Passes on the settings that differ from what the session had. A model left open is passed
/// on as `default_model`, where Swarmed has one for the agent.
fn tell_agent(
    commands: &mpsc::UnboundedSender<AgentCommand>,
    before: &SessionSettings,
    settings: &SessionSettings,
    default_model: Option<String>,
) {
    if before.model != settings.model {
        let model = settings.model.clone().or(default_model);
        commands.send(AgentCommand::SetModel(model)).ok();
    }
    if before.supervision != settings.supervision {
        commands
            .send(AgentCommand::SetSupervision(settings.supervision))
            .ok();
    }
}

/// How many events a slow subscriber may fall behind before it starts losing them.
pub const EVENT_BUFFER: usize = 4096;

/// A session's history as read ([`Core::session_history`]), and how far the read went.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionHistory {
    /// Everything the session has said and been told, oldest first; or of that, only what it
    /// still waits on ([`Core::session_waiting`]).
    pub events: Vec<AgentEvent>,
    /// The highest event id the read covered: every event of the session stored under this id
    /// or a lower one is in `events`, or was left out as nothing that waits, and one published
    /// with a higher id is not.
    pub upto: i64,
}

/// One event of one session, as published to every subscriber.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionEvent {
    /// The session the event belongs to.
    pub session_id: i64,
    /// The id the event was stored under, if it was stored; `None` for one only shown. A front
    /// end that read the session's history ([`Core::session_history`]) holds every event of it
    /// up to [`SessionHistory::upto`] already, and adds only those above.
    pub event_id: Option<i64>,
    /// The session's status after this event, if the event changed it.
    pub status: Option<SessionStatus>,
    /// Whether the session is unread after this event, if the event changed that: an answer
    /// handed back makes it unread and a message of the user's makes it read. A turn that ends
    /// while sub-agents work on in the background hands nothing back yet, and changes nothing.
    pub unread: Option<bool>,
    /// What the session's agent has running in the background after this event, if the event
    /// could change that: a report of something left running, or the agent's end.
    pub background: Option<BackgroundCount>,
    /// When the session was last active after this event, in seconds since 1970, if the event
    /// was stored: then (`session_times.rs`). An event only shown leaves it.
    pub active_at: Option<i64>,
    /// When the session came to stand as it does after this event, in seconds since 1970, if
    /// the event says: its status or its unread flag changed then (`session_times.rs`). `None`
    /// leaves what front ends have.
    pub status_since: Option<i64>,
    /// What happened.
    pub event: AgentEvent,
    /// Whether another Swarmed process on the same data stored the event, and this one only
    /// passes it on ([`Core::notice_others`]). Front ends are not sent it.
    #[serde(skip)]
    pub elsewhere: bool,
}

/// One run of a session's agent, for as long as it counts as running.
#[derive(Debug)]
struct Run {
    /// Tells this run from the session's earlier and later ones.
    number: u64,
    commands: mpsc::UnboundedSender<AgentCommand>,
    /// Never sent on. It goes when the run is dropped from the running ones, which is what
    /// tells the task following the run that it was stopped.
    _stop: oneshot::Sender<()>,
    /// The settings its agent was started with or told of since, to tell a change apart from
    /// what it knows: one made here, or one another process stored (`Core::settings_told`).
    told: SessionSettings,
    /// Which repolore its agent was started with: one other than the built-in keeps the old
    /// server running (`builtin_mcp.rs`).
    repolore: RepoloreUse,
    /// The sign-in its agent was started with, for working out a start anew
    /// ([`Core::restart_with_new_environment`]). Its `Debug` never prints a key.
    auth: Auth,
    /// The ids of the task's devices its agent was started with; `None` in a chat. Another
    /// Swarmed or the command line may make or move a device: what differs from these is what
    /// it has not heard of (`devices/agents.rs`).
    devices: Option<DeviceIds>,
    /// Tells the task following the run that the session's last site question closed
    /// ([`sites_settled`]).
    sites_settled: mpsc::UnboundedSender<()>,
}

/// The running sessions' agents, by session.
type Commands = HashMap<i64, Run>;

/// A hold on the end of one run: for making it certain, and for waiting until it has come.
#[derive(Debug, Clone)]
struct Ending {
    /// The tasks that drive the agent and hold its process.
    tasks: Vec<AbortHandle>,
    /// Closed when the run's last event has been dealt with: stored, the run forgotten, and
    /// published.
    gone: watch::Receiver<()>,
    /// Set when the session was deleted: what the run still says has nowhere to go.
    discarded: Arc<AtomicBool>,
}

impl Ending {
    /// Kills the agent, if it still runs, and ends what is left of the tasks that drive it.
    /// Nothing more is heard from it.
    fn kill(&self) {
        for task in &self.tasks {
            task.abort();
        }
    }

    /// Has whatever the run still says dropped instead of stored and published.
    fn discard(&self) {
        self.discarded.store(true, Ordering::Relaxed);
    }

    /// Waits until the run is over. It is, a little after [`GRACE`] at the latest, once it
    /// was stopped; the limit here is for a run that was not.
    async fn gone(mut self) {
        // Nothing is ever sent, so this waits for the sender to go, which it does with the
        // task that follows the run.
        let over = self.gone.wait_for(|()| false);
        tokio::time::timeout(GRACE * 3, over).await.ok();
    }
}

/// How what a run says is to be taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    /// It is the session's agent: the one running, or the last that ran.
    Current,
    /// Another run of the session has started since. This one no longer says how the
    /// session stands.
    Replaced,
    /// The session was deleted.
    Discarded,
}

/// Whether `event` is only ever shown, and not part of what a session keeps: the pieces of a
/// reply, whose whole follows; the tokens a turn has used so far, a sub-agent's too, whose
/// totals its end records; how full the context is as each request goes out, which the next
/// report says again; a queue; what only tells front ends to read something again; and
/// where to show a session an agent started beside its own.
fn shown_only(event: &AgentEvent) -> bool {
    if let AgentEvent::Sub { event, .. } = event {
        return matches!(**event, AgentEvent::TurnTokens { .. });
    }
    matches!(
        event,
        AgentEvent::TextDelta { .. }
            | AgentEvent::TurnTokens { .. }
            | AgentEvent::ContextNow { .. }
            | AgentEvent::Compacting { .. }
            | AgentEvent::Queue { .. }
            | AgentEvent::ConfigChanged { .. }
            | AgentEvent::Deleted
            | AgentEvent::Reordered { .. }
            | AgentEvent::TreeChanged
            | AgentEvent::TaskRemoved { .. }
            | AgentEvent::SchedulePaused { .. }
            | AgentEvent::WatchPaused { .. }
            | AgentEvent::AccountUsage { .. }
            | AgentEvent::Setup { .. }
            | AgentEvent::PublishHook { .. }
            | AgentEvent::Cleanup { .. }
            | AgentEvent::ActionRun { .. }
            | AgentEvent::Beside { .. }
    )
}

/// What an agent answered to sending work to the background: whether it went, and why not if
/// the agent refused.
pub(crate) type Sent = (bool, Option<String>);

/// Someone waiting for an agent to answer whether work went to the background.
#[derive(Debug)]
struct Sending {
    /// The call whose work was to go; `None` for every call.
    call: Option<String>,
    answer: oneshot::Sender<Sent>,
}

/// A message told to an agent in the middle of its turn.
#[derive(Debug)]
pub(crate) struct Told {
    /// What the agent was sent, and says back when it takes the message in.
    pub(crate) sent: String,
    /// What the user typed, which is what is recorded.
    pub(crate) typed: String,
    /// Who it is from, as it is recorded once heard, or waits again if it never is.
    pub(crate) origin: Origin,
}

/// Why a session's agent is started again once its turn is over: it takes what changed only
/// when it starts.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Restart {
    /// Its effort, fast mode or compact window changed: a message waiting as the turn ends
    /// goes to an agent started again with the rest as it was.
    Settings,
    /// What a start works out changed: a repository's secret (`secrets.rs`), or one of the
    /// task's devices (`devices/agents.rs`). These are what a start worked out when the change
    /// came, which a message waiting as the turn ends goes to an agent started with. A secret
    /// changed in Settings or with `swarmed key` after that is not among them until the
    /// agent's next start.
    Renewed(Renewed),
    /// What a start works out changed, but could not be worked out: it is only stopped, and
    /// starts with the next message through everything a start works out (`spec_for`), never
    /// with the old.
    Afresh,
}

impl Restart {
    /// What a restart already asked for and `later` come to: a start worked out anew wins over
    /// new settings, which it takes too, and of two starts worked out anew the later one,
    /// which was read last.
    fn then(self, later: Self) -> Self {
        if later == Self::Settings { self } else { later }
    }
}

/// What an agent started again in place of the one running takes from a start worked out
/// anew ([`Core::worked_out`]), where they changed: its variables, its MCP servers and
/// Swarmed's guidance, which name the repository's secrets and the task's devices. Everything
/// else stays as it was started with. Its `Debug` prints the variables' names only, and the
/// servers' without what they hold.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Renewed {
    env: SecretEnv,
    mcp_servers: Vec<McpServer>,
    guidance: Option<String>,
    /// The ids of the task's devices these name; `None` in a chat.
    devices: Option<DeviceIds>,
    /// What Swarmed's own tool server is called among the servers.
    server: ServerName,
}

impl From<Worked> for Renewed {
    fn from(worked: Worked) -> Self {
        Self {
            env: worked.spec.env,
            mcp_servers: worked.spec.mcp_servers,
            guidance: worked.spec.append_system_prompt,
            devices: worked.devices,
            server: worked.server,
        }
    }
}

/// Everything a session's agent is started with, as a start works it out ([`Core::worked_out`]).
struct Worked {
    spec: SessionSpec,
    /// Which repolore `spec` gives it (`builtin_mcp.rs`).
    repolore: RepoloreUse,
    /// The ids of the task's devices `spec` names; `None` in a chat.
    devices: Option<DeviceIds>,
    /// What `spec` gives it Swarmed's own tool server as.
    server: ServerName,
}

/// The sessions whose agent is running, and the channel their events are published on.
#[derive(Debug)]
pub(crate) struct Live {
    commands: Mutex<Commands>,
    /// Every run whose end has not been dealt with yet, by its number, with its session: the
    /// running ones, and the ones that were stopped, or whose agent has gone, and are on their
    /// way out.
    endings: Mutex<HashMap<u64, (i64, Ending)>>,
    /// What each session waits on besides its turn: permission requests nobody has decided
    /// yet, and site questions nobody has answered.
    open_requests: Mutex<HashMap<i64, Open>>,
    /// Held while a permission request is decided: the user and the architect the session
    /// works for may both answer one, and only the first counts.
    deciding: Mutex<()>,
    /// Sessions whose agent is to be stopped when its turn ends, or that of a message on its way
    /// to it, to start again with what it has now, and why.
    restarts: Mutex<HashMap<i64, Restart>>,
    /// Sessions whose last turn ended without letting their queue go: it failed, and the user
    /// had not stopped it, or their agent ended by itself. What waits is the user's to send, also
    /// once a site question that outlasted the turn closes ([`sites_settled`]).
    left_to_user: Mutex<HashSet<i64>>,
    /// The messages waiting for each session's turn to end.
    pub(crate) queues: Queues,
    /// The messages on their way to the agents, and each session's lock on handing them over.
    handovers: handover::Handovers,
    /// The process of each session's agent, as of when it was last started.
    pub(crate) pids: Mutex<HashMap<i64, u32>>,
    /// The stack each task has running, by task: what its `start` command started.
    pub(crate) stacks: Mutex<HashMap<i64, std::process::Child>>,
    /// The actions this process runs in the background, by run, with what each printed: the
    /// running ones, and the ended ones whose output is still to be read (`action_runs.rs`).
    /// Never held while the store is taken.
    pub(crate) action_runs: Mutex<HashMap<i64, Arc<crate::action_runs::Held>>>,
    /// When the turn each session is in began: when the message that started it was sent.
    turns: Mutex<HashMap<i64, Instant>>,
    /// The branch each task's worktree was last seen on (`None`: no branch), by its folder:
    /// a move is what differs from it.
    branches_seen: Mutex<HashMap<PathBuf, Head>>,
    /// The branch each session's agent last knew its worktree to be on.
    branches_known: Mutex<HashMap<i64, Head>>,
    /// The sub-agents each session's agent has at work in the background, by their task ids.
    background_agents: Mutex<HashMap<i64, HashSet<String>>>,
    /// The sessions in a turn a message of the user's started, each with whether that turn
    /// has started a sub-agent in the background.
    answering: Mutex<HashMap<i64, bool>>,
    /// The messages told to each session's agent in the middle of a turn and not yet heard:
    /// each is recorded where the agent says it took it in.
    told: Mutex<HashMap<i64, VecDeque<Told>>>,
    /// The latest messages sent to each session's agent from here, as sent, which it says back
    /// as it takes them in: one it says back that is none of these, and was not told, was
    /// typed elsewhere.
    sent: Mutex<HashMap<i64, VecDeque<String>>>,
    /// The sessions whose agent has Remote Control on, or was asked to turn it on, in the run
    /// it is in now.
    remote: Mutex<HashSet<i64>>,
    /// Who waits for each session's agent to answer whether work went to the background,
    /// first asked first.
    sending: Mutex<HashMap<i64, Vec<Sending>>>,
    /// Who waits for each session's agent to answer a tool call an app asked for.
    pub(crate) apps: apps::AppCalls,
    /// The calls of Swarmed's session tools where it matters whose they are that each session's
    /// agent and its sub-agents have under way (`peers/own_calls.rs`).
    pub(crate) own_calls: peers::OwnCalls,
    /// The account's usage as any Claude Code session last heard it.
    pub(crate) usage: UsageHeard,
    /// Which accounts' Claude Code models this process read again by itself, and is reading
    /// (`claude_models.rs`).
    pub(crate) claude_models: crate::claude_models::Asked,
    /// The turns whose worktree was checkpointed before they began (`checkpoints.rs`).
    pub(crate) checkpoints: checkpoints::Checkpoints,
    /// The tasks a session of which is being taken back to an earlier message now, during
    /// which no message goes to an agent of theirs (`rewind.rs`).
    pub(crate) taking_back: Mutex<HashSet<i64>>,
    /// What was read of the repositories' pull requests and issues, which messages mention
    /// (`github_mentions.rs`).
    pub(crate) github: github_mentions::Known,
    /// The lock on each session whose agent runs in this process, held until the agent has
    /// gone and its end is stored, so that no other Swarmed starts it meanwhile
    /// (`elsewhere.rs`).
    pub(crate) runs_held: Mutex<HashMap<i64, File>>,
    /// Whether this process has a window, as the app does and `swarmed serve` does not: it shows
    /// notices, and says so in the locks it holds, so that another does not show the same ones;
    /// and it shows an interactive helper's terminal, so only it starts one (`helpers.rs`).
    pub(crate) window: AtomicBool,
    /// Whether this process follows what others write (`follow_others`), and so passes a
    /// change of settings another one stores on to the agents it runs: said in the locks it
    /// holds, so that the process that made the change can say what became of it.
    pub(crate) follows_others: AtomicBool,
    /// Whether this Swarmed is quitting ([`Core::leave`]): an agent that ends from then on goes
    /// with it ([`ended`]).
    pub(crate) leaving: AtomicBool,
    runs: AtomicU64,
    pub(crate) bus: broadcast::Sender<SessionEvent>,
}

impl Default for Live {
    fn default() -> Self {
        Self {
            commands: Mutex::default(),
            endings: Mutex::default(),
            open_requests: Mutex::default(),
            deciding: Mutex::default(),
            restarts: Mutex::default(),
            left_to_user: Mutex::default(),
            queues: Queues::default(),
            handovers: handover::Handovers::default(),
            pids: Mutex::default(),
            stacks: Mutex::default(),
            action_runs: Mutex::default(),
            turns: Mutex::default(),
            branches_seen: Mutex::default(),
            branches_known: Mutex::default(),
            background_agents: Mutex::default(),
            answering: Mutex::default(),
            told: Mutex::default(),
            sent: Mutex::default(),
            remote: Mutex::default(),
            sending: Mutex::default(),
            apps: apps::AppCalls::default(),
            own_calls: peers::OwnCalls::default(),
            usage: UsageHeard::default(),
            claude_models: crate::claude_models::Asked::default(),
            checkpoints: checkpoints::Checkpoints::default(),
            taking_back: Mutex::default(),
            github: github_mentions::Known::default(),
            runs_held: Mutex::default(),
            window: AtomicBool::new(false),
            follows_others: AtomicBool::new(false),
            leaving: AtomicBool::new(false),
            runs: AtomicU64::new(0),
            bus: broadcast::Sender::new(EVENT_BUFFER),
        }
    }
}

impl Live {
    /// Hands a message to the session's agent in the middle of its turn, to be recorded as
    /// the user typed it once the agent says it took it in.
    pub(crate) fn tell(&self, id: i64, message: Told) -> Result<()> {
        let handover = self.handover(id);
        let _held = lock(&handover);
        let sent = message.sent.clone();
        lock(&self.told).entry(id).or_default().push_back(message);
        let told = self.command(id, AgentCommand::UserMessage(sent));
        if told.is_err() {
            lock(&self.told).entry(id).or_default().pop_back();
        }
        told
    }

    /// The message told to the session's agent mid-turn that `text` is, if it is one, which it
    /// has now heard. The earliest such message is taken: one told before it that the agent
    /// has not said back stays, and must not keep the later ones from being recorded.
    fn heard(&self, id: i64, text: &str) -> Option<Told> {
        let mut told = lock(&self.told);
        let waiting = told.get_mut(&id)?;
        let at = waiting.iter().position(|message| message.sent == text)?;
        waiting.remove(at)
    }

    /// The messages told to the session's agent that it never said it heard: its run is over,
    /// or another takes its place.
    fn never_heard(&self, id: i64) -> Vec<Told> {
        let told = lock(&self.told).remove(&id).unwrap_or_default();
        told.into()
    }

    /// Notes a message sent to the session's agent from here, as it was sent. Only the latest
    /// few are kept: Claude Code says each back as it starts on it, which is soon, and some,
    /// such as commands, it never says back as they were sent.
    fn sent(&self, id: i64, message: &str) {
        let mut sent = lock(&self.sent);
        let kept = sent.entry(id).or_default();
        kept.push_back(message.to_string());
        while kept.len() > SENT_KEPT {
            kept.pop_front();
        }
    }

    /// Whether `text` is a message sent to the session's agent from here that it had not said
    /// back yet. It has now, and it is forgotten.
    fn was_sent(&self, id: i64, text: &str) -> bool {
        let mut sent = lock(&self.sent);
        let Some(kept) = sent.get_mut(&id) else {
            return false;
        };
        // Compared without the space around them, which Claude Code does not always keep.
        let at = kept
            .iter()
            .position(|message| message.trim() == text.trim());
        at.and_then(|at| kept.remove(at)).is_some()
    }

    /// Notes that someone waits for session `id`'s agent to answer whether the work of `call`,
    /// or of every call, went to the background, and is where the answer arrives.
    pub(crate) fn await_sent(&self, id: i64, call: Option<String>) -> oneshot::Receiver<Sent> {
        let (answer, answered) = oneshot::channel();
        let waiting = Sending { call, answer };
        lock(&self.sending).entry(id).or_default().push(waiting);
        answered
    }

    /// Hands the agent's answer about `call` to whoever asked about it first and still waits.
    /// One who gave up waiting is passed over.
    fn answer_sent(&self, id: i64, call: Option<&str>, answer: &Sent) {
        let mut sending = lock(&self.sending);
        let Some(waiting) = sending.get_mut(&id) else {
            return;
        };
        let mut given = false;
        while !given && let Some(at) = waiting.iter().position(|one| one.call.as_deref() == call) {
            given = waiting.remove(at).answer.send(answer.clone()).is_ok();
        }
        if waiting.is_empty() {
            sending.remove(&id);
        }
    }

    /// Forgets who waits for session `id`'s agent to answer about the background, unless it
    /// runs: an agent that is not running answers nobody, and they hear so at once.
    pub(crate) fn sending_ends_unless_running(&self, id: i64) {
        if !self.is_running(id) {
            lock(&self.sending).remove(&id);
        }
    }

    /// Notes that the session's agent has been asked to turn Remote Control on.
    pub(crate) fn remote_begins(&self, id: i64) {
        lock(&self.remote).insert(id);
    }

    /// Notes that the session's agent no longer has Remote Control on, and says whether it
    /// had.
    pub(crate) fn remote_ends(&self, id: i64) -> bool {
        lock(&self.remote).remove(&id)
    }

    /// Whether the session's agent has Remote Control on in the run it is in now.
    pub(crate) fn is_remote(&self, id: i64) -> bool {
        lock(&self.remote).contains(&id)
    }

    /// Notes that `worktree` is at `now`, and says where it was before if that was elsewhere.
    /// Nothing the first time: there is nothing to have moved from.
    pub(crate) fn branch_seen(&self, worktree: &Path, now: &Head) -> Option<Head> {
        let before = lock(&self.branches_seen).insert(worktree.to_path_buf(), now.clone())?;
        (before != *now).then_some(before)
    }

    /// Notes that the agent of session `id` knows its worktree to be at `now`, and says what it
    /// knew before if that was elsewhere. Nothing the first time.
    fn branch_known(&self, id: i64, now: &Head) -> Option<Head> {
        let before = lock(&self.branches_known).insert(id, now.clone())?;
        (before != *now).then_some(before)
    }

    fn commands(&self) -> MutexGuard<'_, Commands> {
        self.commands.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The sessions whose agent runs here on `repolore`, by id, oldest first.
    pub(crate) fn running_on(&self, repolore: RepoloreUse) -> Vec<i64> {
        let commands = self.commands();
        let held = commands.iter().filter(|(_, run)| run.repolore == repolore);
        let mut ids: Vec<i64> = held.map(|(id, _)| *id).collect();
        ids.sort_unstable();
        ids
    }

    pub(crate) fn sender(&self, id: i64) -> Result<mpsc::UnboundedSender<AgentCommand>> {
        self.commands()
            .get(&id)
            .map(|run| run.commands.clone())
            .ok_or(Error::SessionNotRunning(id))
    }

    pub(crate) fn is_running(&self, id: i64) -> bool {
        self.commands().contains_key(&id)
    }

    /// The sign-in session `id`'s agent was started with, if it runs here.
    fn auth_of(&self, id: i64) -> Option<Auth> {
        self.commands().get(&id).map(|run| run.auth.clone())
    }

    /// The ids of the task's devices session `id`'s agent was started with, if it runs here
    /// in a task.
    fn devices_started_with(&self, id: i64) -> Option<DeviceIds> {
        self.commands().get(&id)?.devices.clone()
    }

    /// The ids of the task's devices session `id`'s agent names: those it was started with, or
    /// those of a start worked out anew that waits for its turn's end. `None` if it does not
    /// run here, runs in a chat, or is to start afresh. The lock on the restarts is taken
    /// under the one on the running sessions, as [`Live::restart_later`] takes it.
    fn devices_known(&self, id: i64) -> Option<DeviceIds> {
        let commands = self.commands();
        let run = commands.get(&id)?;
        match lock(&self.restarts).get(&id) {
            Some(Restart::Renewed(renewed)) => renewed.devices.clone(),
            Some(Restart::Afresh) => None,
            Some(Restart::Settings) | None => run.devices.clone(),
        }
    }

    /// Tells session `id`'s agent, if it runs here, what of the settings `stored` reads it does
    /// not know yet (`tell_agent`), and keeps them as what it knows. All of it under the lock
    /// on the running sessions, the read included, so that two callers with the same change
    /// tell it once and none tells settings older than another has told. Whether it has to be
    /// started again for them: an agent takes a new effort, fast mode and compact window only
    /// when it starts. Nothing is told if `stored` reads none.
    fn tell_settings(
        &self,
        id: i64,
        stored: impl FnOnce() -> Option<SessionSettings>,
        default_model: Option<String>,
    ) -> bool {
        let mut commands = self.commands();
        let Some(run) = commands.get_mut(&id) else {
            return false;
        };
        let Some(settings) = stored() else {
            return false;
        };
        tell_agent(&run.commands, &run.told, &settings, default_model);
        let restart = run.told.effort != settings.effort
            || run.told.fast != settings.fast
            || run.told.compact_window != settings.compact_window;
        run.told = settings;
        restart
    }

    /// Stops the session's agent, if one runs. Dropping the run closes the agent's input,
    /// which asks it to end, and tells the task following the run to see that it does.
    fn stop(&self, id: i64) {
        // A restart that was still to come is settled by this.
        lock(&self.restarts).remove(&id);
        let stopped = self.commands().remove(&id);
        drop(stopped);
    }

    /// The session's runs whose end has not been dealt with yet: the one running, and any that
    /// were stopped, or whose agent has gone, and are on their way out.
    fn endings_of(&self, id: i64) -> Vec<Ending> {
        let endings = lock(&self.endings);
        let of_session = endings.values().filter(|(session, _)| *session == id);
        of_session.map(|(_, ending)| ending.clone()).collect()
    }

    /// How what run number `run` of session `id` says is to be taken.
    fn standing(&self, id: i64, run: u64, ending: &Ending) -> Standing {
        if ending.discarded.load(Ordering::Relaxed) {
            return Standing::Discarded;
        }
        let commands = self.commands();
        let replaced = commands.get(&id).is_some_and(|live| live.number != run);
        if replaced {
            Standing::Replaced
        } else {
            Standing::Current
        }
    }

    /// Keeps and passes on what a run says after another has taken its place, without
    /// letting it change how the session stands: no status, no open requests, nothing to
    /// read. That its turn or its process ended is dropped altogether, since front ends take
    /// either for the end of the session's own turn, which is the new agent's to report. So is
    /// a message it says back: what it was told and never heard waits in the queue again.
    fn note_late(&self, store: &Mutex<Store>, session_id: i64, event: AgentEvent) {
        if dropped_when_late(&event) {
            return;
        }
        // What it says it left running is kept as any report is: the count follows the
        // history, whichever run wrote it.
        let (event_id, background) = if shown_only(&event) {
            (None, None)
        } else {
            let store = lock(store);
            let kept = store.keep(session_id, &event).ok();
            (
                kept,
                store.background_after(session_id, &event).ok().flatten(),
            )
        };
        let active_at = event_id.map(|_| seconds_now());
        // What it heard of the account's usage is as true as what the run in its place hears.
        let usage = self.usage.hear(store, session_id, &event);
        // An error only means nobody is subscribed right now.
        self.bus
            .send(SessionEvent {
                session_id,
                event_id,
                status: None,
                unread: None,
                background,
                active_at,
                status_since: None,
                event,
                elsewhere: false,
            })
            .ok();
        self.publish_usage(usage);
    }

    pub(crate) fn command(&self, id: i64, command: AgentCommand) -> Result<()> {
        self.sender(id)?
            .send(command)
            .map_err(|_| Error::SessionNotRunning(id))
    }

    /// Asks session `id`'s agent to stop its turn, and says which run of it that is.
    pub(crate) fn interrupt(&self, id: i64) -> Result<u64> {
        let commands = self.commands();
        let run = commands.get(&id).ok_or(Error::SessionNotRunning(id))?;
        let asked = run.commands.send(AgentCommand::Interrupt);
        asked.map_err(|_| Error::SessionNotRunning(id))?;
        Ok(run.number)
    }

    pub(crate) fn is_open(&self, id: i64, request_id: &str) -> bool {
        let open = lock(&self.open_requests);
        open.get(&id).is_some_and(|open| open.requests(request_id))
    }

    /// The permission requests of session `id` that wait for a decision here.
    pub(crate) fn open_in(&self, id: i64) -> Vec<String> {
        let open = lock(&self.open_requests);
        let requests = open.get(&id).map(|open| open.requests.keys().cloned());
        requests.into_iter().flatten().collect()
    }

    /// Every permission request that waits for a decision here, each with its session and who
    /// has it.
    pub(crate) fn all_open(&self) -> Vec<(i64, String, Holder)> {
        let mut all = Vec::new();
        for (id, open) in lock(&self.open_requests).iter() {
            let requests = open.requests.iter();
            all.extend(requests.map(|(request, has)| (*id, request.clone(), *has)));
        }
        all
    }

    /// Whether something session `id` waits for is the user's to answer already.
    pub(crate) fn with_the_user(&self, id: i64) -> bool {
        let open = lock(&self.open_requests);
        open.get(&id).is_some_and(Open::with_the_user)
    }

    /// The session's status after `event`, once what it waits on reflects it ([`Open`]), and
    /// whether `event` closed its last site question. `row` is the status its row has before
    /// `event`, for a site question asked.
    fn status_after(
        &self,
        id: i64,
        event: &AgentEvent,
        row: Option<SessionStatus>,
    ) -> (Option<SessionStatus>, bool) {
        let mut open = lock(&self.open_requests);
        let waits = open.entry(id).or_default();
        let asked = waits.sites_open();
        let status = waits.after(event, || row.unwrap_or(SessionStatus::Idle));
        let settled = asked && !waits.sites_open();
        if waits.none() {
            open.remove(&id);
        }
        (status, settled)
    }

    /// The status session `id`'s agent has as far as its turn goes: `row`, the status its row
    /// has, or while a site question is open the one beneath it ([`Open`]). A site question
    /// waits on the user apart from the turn, and alone holds back no message.
    pub(crate) fn status_beneath_sites(&self, id: i64, row: SessionStatus) -> SessionStatus {
        let open = lock(&self.open_requests);
        open.get(&id).and_then(Open::beneath_sites).unwrap_or(row)
    }

    /// Whether session `id`'s agent is at work, or waits on the user within its turn, so that a
    /// message waits for that turn's end: as its row says, but for an open site question
    /// ([`Live::status_beneath_sites`]). The row is read first: the store is never held with
    /// the lock on what is open.
    pub(crate) fn agent_busy(&self, store: &Mutex<Store>, id: i64) -> bool {
        let row = lock(store).session_by_id(id).map(|session| session.status);
        row.is_ok_and(|row| is_busy_status(self.status_beneath_sites(id, row)))
    }

    /// Tells the run of session `id`'s agent, if it runs here, that its last site question
    /// closed, so that what the question held back goes ([`sites_settled`]). Only the process
    /// that runs the agent has the run.
    fn tell_sites_settled(&self, id: i64) {
        if let Some(run) = self.commands().get(&id) {
            // An error only means the run is on its way out, and its queue with it.
            run.sites_settled.send(()).ok();
        }
    }

    /// Tells every front end of something that belongs to no session, under session id 0.
    pub(crate) fn publish_apart(&self, event: AgentEvent) {
        let apart = SessionEvent {
            session_id: 0,
            event_id: None,
            status: None,
            unread: None,
            background: None,
            active_at: None,
            status_since: None,
            event,
            elsewhere: false,
        };
        // An error only means nobody is subscribed right now.
        self.bus.send(apart).ok();
    }

    /// Tells every front end the account's usage, if it changed.
    fn publish_usage(&self, usage: Option<AgentEvent>) {
        if let Some(usage) = usage {
            self.publish_apart(usage);
        }
    }

    /// Stores an event, unless it is one that is only ever shown, then publishes it, and
    /// after it the account's usage if the event changed that.
    pub(crate) fn note(
        &self,
        store: &Mutex<Store>,
        session_id: i64,
        event: AgentEvent,
    ) -> Result<()> {
        let (untold, settled, stored) = self.keep(store, session_id, event);
        self.tell_all(untold);
        // Once the row says it: the run reads it to see whether a turn is under way.
        if settled {
            self.tell_sites_settled(session_id);
        }
        stored
    }

    /// The first half of [`Live::note`]: stores an event, unless it is one that is only ever
    /// shown, and returns it to be published with [`Live::tell_all`], which it is to be even if
    /// storing it failed. Says too whether the event closed the session's last site question,
    /// and how storing it went.
    fn keep(
        &self,
        store: &Mutex<Store>,
        session_id: i64,
        event: AgentEvent,
    ) -> (Untold, bool, Result<()>) {
        let event = self.timed(session_id, event);
        // Read before the lock on what is open is taken, which is never held with the store's.
        let row = matches!(event, AgentEvent::SiteAsked { .. })
            .then(|| lock(store).session_by_id(session_id).ok())
            .flatten()
            .map(|session| session.status);
        let (status, settled) = self.status_after(session_id, &event, row);
        self.follow_background(session_id, &event);
        self.own_calls.follow(session_id, &event);
        let unread = self.unread_after(session_id, &event);
        let stored = if shown_only(&event) {
            Ok(None)
        } else {
            lock(store)
                .record(session_id, &event, status, unread)
                .map(Some)
        };
        let recorded = stored.as_ref().ok().copied().flatten();
        let usage = self.usage.hear(store, session_id, &event);
        let event = SessionEvent {
            session_id,
            event_id: recorded.map(|recorded| recorded.id),
            status,
            unread,
            background: recorded.and_then(|recorded| recorded.background),
            active_at: recorded.map(|recorded| recorded.at),
            status_since: recorded.and_then(|recorded| recorded.status_since),
            event,
            elsewhere: false,
        };
        (Untold { event, usage }, settled, stored.map(|_| ()))
    }

    /// The second half of [`Live::note`]: publishes an event, and after it the account's usage
    /// if the event changed that. It takes none of the locks here, so any may be held.
    fn tell_all(&self, untold: Untold) {
        // An error only means nobody is subscribed right now.
        self.bus.send(untold.event).ok();
        self.publish_usage(untold.usage);
    }

    /// Stores an event as [`Live::note`] does, to be published later: for what is to be stored
    /// before a run is forgotten and heard of after ([`ended`]). Not for one about a site
    /// question.
    pub(crate) fn note_untold(
        &self,
        store: &Mutex<Store>,
        session_id: i64,
        event: AgentEvent,
    ) -> Untold {
        self.keep(store, session_id, event).0
    }

    /// Publishes an event another Swarmed process stored, as [`Live::note`] would have here,
    /// and after it the account's usage if the event changed that.
    pub(crate) fn pass_on(&self, store: &Mutex<Store>, published: SessionEvent) {
        let usage = self
            .usage
            .hear(store, published.session_id, &published.event);
        // An error only means nobody is subscribed right now.
        self.bus.send(published).ok();
        self.publish_usage(usage);
    }

    /// Keeps which sub-agents each session's agent has at work in the background, from its
    /// reports of them: started and not yet ended. A command left running does not count, as
    /// a dev server may never end, and nothing outlives the agent.
    fn follow_background(&self, session_id: i64, event: &AgentEvent) {
        match event {
            AgentEvent::Background {
                task_id,
                kind,
                state,
                ..
            } => {
                // An end is reported without saying again what it was: any end takes it off.
                let running = *state == BackgroundState::Running;
                let starts = running && background::is_sub_agent(kind);
                self.note_background(session_id, task_id, starts);
            }
            AgentEvent::UserMessage { .. } => {
                lock(&self.answering).entry(session_id).or_insert(false);
            }
            AgentEvent::Exited { .. } => self.background_gone(session_id),
            _ => {}
        }
    }

    /// Notes that a sub-agent of a session's agent started in the background, or that
    /// something it left there ended.
    fn note_background(&self, session_id: i64, task_id: &str, starts: bool) {
        let mut working = lock(&self.background_agents);
        let ids = working.entry(session_id).or_default();
        if !starts {
            ids.remove(task_id);
            return;
        }
        ids.insert(task_id.to_string());
        if let Some(started) = lock(&self.answering).get_mut(&session_id) {
            *started = true;
        }
    }

    /// Forgets what a session's agent had at work in the background: a new run of it starts
    /// with nothing.
    fn background_gone(&self, session_id: i64) {
        lock(&self.background_agents).remove(&session_id);
        lock(&self.answering).remove(&session_id);
    }

    /// What `event` does to whether the session is unread. An answer handed back makes it
    /// unread, unless sub-agents the agent left working in the background are still at it: the
    /// session can take a message then, but its work is not done. That holds for the turn that
    /// started them and for turns of the agent's own; the answer to a later message of the
    /// user's is handed back whatever still works. A message of the user's makes it read.
    fn unread_after(&self, session_id: i64, event: &AgentEvent) -> Option<bool> {
        match event {
            AgentEvent::UserMessage { .. } => Some(false),
            _ if leaves_something_to_read(event) => {
                let waits = lock(&self.background_agents)
                    .get(&session_id)
                    .is_some_and(|ids| !ids.is_empty());
                // The turn is over: what it was is asked once.
                let answers = lock(&self.answering).remove(&session_id) == Some(false);
                (!waits || answers).then_some(true)
            }
            _ => None,
        }
    }

    /// Keeps the time of each turn: a message starts the clock, and the end of the turn is
    /// told how long it took. A turn that ends with its agent is forgotten.
    fn timed(&self, session_id: i64, event: AgentEvent) -> AgentEvent {
        let mut turns = lock(&self.turns);
        match event {
            AgentEvent::UserMessage { .. } => {
                turns.entry(session_id).or_insert_with(Instant::now);
                event
            }
            AgentEvent::TurnDone {
                is_error,
                result,
                cost_usd,
                duration_ms,
                tokens,
            } => {
                let took = turns
                    .remove(&session_id)
                    .map(|began| u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX));
                AgentEvent::TurnDone {
                    is_error,
                    result,
                    cost_usd,
                    duration_ms: duration_ms.or(took),
                    tokens,
                }
            }
            AgentEvent::Exited { .. } => {
                turns.remove(&session_id);
                event
            }
            _ => event,
        }
    }

    /// Stops the session's agent so it starts again with what it has now, for `why`: at once
    /// if it is between turns, else when its turn is over. `status` is the session's as whoever
    /// asks read it. An open site question alone does not count as a turn
    /// ([`Live::status_beneath_sites`]). Does nothing if it is not running.
    fn restart_when_idle(
        &self,
        store: &Mutex<Store>,
        id: i64,
        status: SessionStatus,
        why: Restart,
    ) {
        let handover = self.handover(id);
        let _held = lock(&handover);
        if is_busy_status(self.status_beneath_sites(id, status)) {
            self.restart_later(id, why);
        } else {
            self.stop_to_restart(store, id, why);
        }
    }

    /// Stops the session's agent for it to start again, for `why`, and says whether it did: not
    /// where a turn has begun since whoever asks looked, or a message is on its way to the agent,
    /// which would go with it. The restart is kept for that turn's end then. Under the lock on
    /// the session's handovers.
    fn stop_to_restart(&self, store: &Mutex<Store>, id: i64, why: Restart) -> bool {
        // Before the running sessions are locked: the store is never held under that lock.
        if self.engaged(store, id) {
            self.restart_later(id, why);
            return false;
        }
        self.stop(id);
        true
    }

    /// Keeps a restart of the session's agent, for `why`, for when its turn is over, if it runs.
    fn restart_later(&self, id: i64, why: Restart) {
        let commands = self.commands();
        if !commands.contains_key(&id) {
            return;
        }
        let mut restarts = lock(&self.restarts);
        let restart = match restarts.remove(&id) {
            Some(earlier) => earlier.then(why),
            None => why,
        };
        restarts.insert(id, restart);
    }

    /// Forgets a run whose agent has gone. The session no longer counts as running, unless
    /// it was started again in the meantime. A restart kept for its turn's end goes with it:
    /// that turn never ends, and an agent started later is started with what holds then. Once
    /// for each run: the lock another run of the session holds would go with a second time.
    fn forget(&self, id: i64, run: u64) {
        self.forget_then(id, run, || {});
    }

    /// Forgets a run as [`Live::forget`] does, then has `tell` publish its end, before the
    /// session can be started again here: so whoever hears of the end finds no run, and hears
    /// of it before anything a later run says. `tell` takes no lock on the running sessions.
    fn forget_then(&self, id: i64, run: u64, tell: impl FnOnce()) {
        let mut commands = self.commands();
        if commands.get(&id).is_some_and(|live| live.number == run) {
            commands.remove(&id);
        }
        // All of it under the same lock as a start takes the run's lock under, so that a start
        // meanwhile never finds that taken and then loses it, nor anything else of its own.
        if !commands.contains_key(&id) {
            elsewhere::let_go_run(&mut lock(&self.runs_held), id);
            // An agent that has gone answers nobody, and they hear so at once.
            lock(&self.sending).remove(&id);
            // Variables kept in it are let go of too, rather than held for no agent.
            lock(&self.restarts).remove(&id);
            self.apps.end(id);
        }
        tell();
    }
}

/// An event that is stored, unless it is one that is only ever shown, and is still to be
/// published ([`Live::tell_all`]).
#[derive(Debug)]
#[must_use = "whoever follows the session hears of it only once it is published"]
pub(crate) struct Untold {
    event: SessionEvent,
    /// The account's usage, if the event changed that.
    usage: Option<AgentEvent>,
}

/// Records and publishes the views the session's tool server was given since last time.
fn show_views(store: &Mutex<Store>, live: &Live, id: i64, spool: &Path) {
    for view in take_views(spool) {
        live.note(store, id, view).ok();
    }
}

/// Records a move of the task's worktree to another branch, seen when a tool answered or the
/// turn ended: once per move, in the session whose agent was at work, which knows of it from
/// then on. The branch is remembered for the task even if nobody looks at its panel meanwhile.
/// Where worktrees were seen is kept in memory (`Live`): after a restart the first look only
/// takes stock. Only the task's own worktree is read, so a checkout elsewhere is never a move.
fn notice_moved(shared: &Shared, id: i64) {
    if without_repository(&shared.store, id) {
        return;
    }
    let worktree = &shared.spec.cwd;
    let Some(now) = git::head_now(worktree) else {
        return;
    };
    let Some(before) = shared.live.branch_seen(worktree, &now) else {
        return;
    };
    shared.live.branch_known(id, &now);
    if let Some(branch) = &now.0 {
        remember_branch(&shared.store, id, branch);
    }
    let event = AgentEvent::WorktreeMoved {
        from: before.0,
        to: now.0,
        between_turns: false,
    };
    shared.live.note(&shared.store, id, event).ok();
}

/// Whether session `id` is a chat's or a group's task's, whose folder is no worktree. Neither
/// has a branch to move from, even once its agent made a repository of its folder: there is no
/// task's branch to switch back to. A group's members' worktrees are their own tasks'.
fn without_repository(store: &Mutex<Store>, id: i64) -> bool {
    let store = lock(store);
    let task = store.session_by_id(id).ok().map(|session| session.task_id);
    let task = task.and_then(|task| store.task_by_id(task).ok().flatten());
    let project = task.and_then(|task| store.project_by_id(task.project_id).ok().flatten());
    project.is_some_and(|project| !project.has_repository())
}

/// Remembers `branch` among the branches of session `id`'s task, unless it is the task's own.
fn remember_branch(store: &Mutex<Store>, id: i64, branch: &str) {
    let store = lock(store);
    let task = store.session_by_id(id).ok().map(|session| session.task_id);
    let task = task.and_then(|task| store.task_by_id(task).ok().flatten());
    if let Some(task) = task.filter(|task| task.branch != branch) {
        store.task_branch_seen(task.id, branch).ok();
    }
}

/// What the task following one agent's events needs of the core.
#[derive(Clone)]
struct Shared {
    store: Arc<Mutex<Store>>,
    live: Arc<Live>,
    terminals: Arc<Terminals>,
    /// Where skills are found, for a waiting message that calls one.
    paths: Paths,
    /// Where the session's tool server leaves the views it is given.
    spool: PathBuf,
    /// The id of the agent the session runs on.
    agent: String,
    /// What runs the session's agent, and what it was started with: for starting it again
    /// from here, when new settings are due and a message is waiting for them.
    backend: Arc<dyn AgentBackend>,
    spec: SessionSpec,
    /// Which repolore `spec` gives the agent.
    repolore: RepoloreUse,
    /// The ids of the task's devices `spec` names; `None` in a chat.
    devices: Option<DeviceIds>,
    /// What `spec` gives the agent Swarmed's own tool server as, which its calls of Swarmed's tools
    /// are known by.
    server: ServerName,
    /// What has the models of the session's account read again when its agent reports a new
    /// Claude Code: only for a session on Claude Code on a subscription sign-in
    /// (`claude_models.rs`).
    reread: Option<crate::claude_models::Reread>,
}

impl Shared {
    /// What sending from the session's queue needs.
    fn outbox(&self) -> queue::Outbox {
        queue::Outbox {
            store: Arc::clone(&self.store),
            live: Arc::clone(&self.live),
            terminals: Arc::clone(&self.terminals),
            paths: self.paths.clone(),
        }
    }
}

/// Whether an agent is started only for a session that has none running, or in place of the
/// one it has, between its turns, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Launch {
    UnlessRunning,
    Replacing(Restart),
}

/// What a start came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Launched {
    /// The session's agent runs.
    Runs,
    /// The agent that was to be replaced is in a turn again, whose end replaces it, or was
    /// stopped.
    Not,
}

/// Starts the agent `shared` describes for session `id`, and a task that follows it to its
/// end. Must be called from within a tokio runtime.
fn launch(mut shared: Shared, id: i64, how: Launch) -> Result<Launched> {
    let live = Arc::clone(&shared.live);
    // Refused beside a server of the repository's whose name is kept for Swarmed's own tools. Here,
    // so that restarts are covered, and before any lock is taken, as for what follows.
    repo_servers::refuse_kept_names(&shared.agent, &shared.spec.cwd)?;
    // A conversation the session took in (`outside.rs`): a copy's first start forks it, and a
    // start of one moved in is refused while another Claude Code, such as one in a terminal,
    // holds it. Here, so that restarts are covered too. Before the running sessions are
    // locked: the store is never held under that lock, and nobody else's message is to wait
    // for `ps`.
    outside::taken_in_start(&shared.store, &live, &shared.paths, id, &mut shared.spec)?;
    // No message is on its way to the agent this may take the place of, and none is handed over
    // until this one is there.
    let handover = live.handover(id);
    let _held = lock(&handover);
    let replaces = how != Launch::UnlessRunning;
    if let Launch::Replacing(why) = how
        && live.engaged(&shared.store, id)
    {
        live.restart_later(id, why);
        return Ok(Launched::Not);
    }
    // Held from the check to the insert, so two callers cannot start the same session twice.
    // Only the start itself happens under it: what it needs was worked out before.
    let mut running = live.commands();
    if running.contains_key(&id) != replaces {
        return Ok(if replaces {
            Launched::Not
        } else {
            Launched::Runs
        });
    }
    // Taken under the lock on the running sessions, which is where `forget` lets go of it.
    // Refused while another Swarmed runs the session's agent: two agents on one conversation
    // would each go on from where they think it stands.
    // Refused too while the agent's program is being replaced (`agent_upkeep.rs`).
    elsewhere::claim_run(&live, &shared.paths, id, &shared.agent)?;
    if !replaces {
        // Whatever an earlier run left behind belongs to a conversation that has moved on.
        std::fs::remove_dir_all(&shared.spool).ok();
    }
    let handle = match shared.backend.start(shared.spec.clone()) {
        Ok(handle) => handle,
        Err(error) => {
            if !running.contains_key(&id) {
                elsewhere::let_go_run(&mut lock(&live.runs_held), id);
            }
            return Err(error);
        }
    };
    live.background_gone(id);
    // A new process has heard nothing yet and has nothing turned on.
    lock(&live.sent).remove(&id);
    live.remote_ends(id);
    live.own_calls.started(id, shared.server.as_str());
    // Nor does it answer a tool call an app asked of a run this takes the place of, whose end
    // forgets nobody while this one runs: who waits hears now, not when the wait is over.
    live.apps.end(id);
    // What a run this takes the place of was told and never heard: its own end is dropped.
    let unheard = live.never_heard(id);
    let number = live.runs.fetch_add(1, Ordering::Relaxed);
    let (stop, stopped) = oneshot::channel();
    let (gone, ended) = watch::channel(());
    let ending = Ending {
        tasks: handle.tasks,
        gone: ended,
        discarded: Arc::default(),
    };
    // A run this takes the place of is dropped here, which stops it.
    let told = SessionSettings {
        model: shared.spec.model.clone(),
        supervision: shared.spec.supervision,
        effort: shared.spec.effort,
        fast: shared.spec.fast,
        compact_window: shared.spec.compact_window,
    };
    let (sites_settled, settled) = mpsc::unbounded_channel();
    let run = Run {
        number,
        commands: handle.commands,
        _stop: stop,
        told,
        repolore: shared.repolore,
        auth: shared.spec.auth.clone(),
        devices: shared.devices.clone(),
        sites_settled,
    };
    running.insert(id, run);
    drop(running);
    queue::wait_again(&shared.store, &live, id, &unheard, None);
    lock(&live.endings).insert(number, (id, ending.clone()));
    if let Some(pid) = handle.pid {
        lock(&live.pids).insert(id, pid);
    }
    remote::resume(&shared.store, &live, id);
    let reaper = Reaper {
        stopped,
        kill_at: None,
        ending,
        settled,
        _gone: gone,
    };
    drop(tokio::spawn(record_and_publish(
        handle.events,
        shared,
        (id, number),
        reaper,
    )));
    Ok(Launched::Runs)
}

/// Starts the session's agent again for `why`, in place of the one running, with the settings the
/// session has now, and what `why` holds in place of what it was started with, if it does.
/// Everything else it is started with stays as it was.
fn relaunch(shared: &Shared, id: i64, why: Restart) -> Result<Launched> {
    let session = lock(&shared.store).session_by_id(id)?;
    let mut next = shared.clone();
    if let Restart::Renewed(renewed) = why.clone() {
        next.spec.env = renewed.env;
        next.spec.mcp_servers = renewed.mcp_servers;
        next.spec.append_system_prompt = renewed.guidance;
        next.devices = renewed.devices;
        next.server = renewed.server;
    }
    next.spec.model = session.model;
    next.spec.supervision = session.supervision;
    next.spec.effort = session.effort;
    next.spec.fast = session.fast;
    next.spec.compact_window = session.compact_window;
    next.spec.resume = session.agent_session_id;
    next.spec.resume_at = rewind::resume_at(&lock(&shared.store).events(id)?);
    launch(next, id, Launch::Replacing(why))
}

/// Follows one run to its end, which is the [`AgentEvent::Exited`] of its agent: hands out its
/// events, and sees that an agent that was stopped goes, by killing it if it has not gone by
/// itself after [`GRACE`].
struct Reaper {
    /// Resolves when the run is dropped from the running ones: stopped, or replaced.
    stopped: oneshot::Receiver<()>,
    /// When the agent is killed, once it was stopped.
    kill_at: Option<tokio::time::Instant>,
    ending: Ending,
    /// Hears that the session's last site question closed ([`Run::sites_settled`]).
    settled: mpsc::UnboundedReceiver<()>,
    /// Dropped with this, which tells whoever waits for the run's end that it has come.
    _gone: watch::Sender<()>,
}

/// What the task following a run hears.
#[allow(
    clippy::large_enum_variant,
    reason = "handed on once per event and never kept: boxing would allocate for every event"
)]
enum Heard {
    /// An event of the run's agent.
    Event(AgentEvent),
    /// The session's last site question closed.
    SitesSettled,
}

impl Reaper {
    /// What the run hears next, or `None` when its agent was killed, or has gone without a word.
    async fn next(&mut self, events: &mut mpsc::UnboundedReceiver<AgentEvent>) -> Option<Heard> {
        loop {
            let kill_at = self.kill_at;
            let deadline = kill_at.unwrap_or_else(tokio::time::Instant::now);
            tokio::select! {
                event = events.recv() => return event.map(Heard::Event),
                Some(()) = self.settled.recv() => return Some(Heard::SitesSettled),
                _ = &mut self.stopped, if kill_at.is_none() => {
                    self.kill_at = Some(tokio::time::Instant::now() + GRACE);
                }
                () = tokio::time::sleep_until(deadline), if kill_at.is_some() => {
                    self.ending.kill();
                    return None;
                }
            }
        }
    }
}

/// Stores and publishes a run's events until its agent has gone: up to its first
/// [`AgentEvent::Exited`], whatever still holds the channel they come through. A backend's task
/// that writes to the agent may hold it for as long as commands can come, which is until the run
/// is forgotten here: waiting for the channel to close would be waiting for each other.
///
/// Takes only the event half of the agent's handle: holding a command sender here would keep
/// the agent's input open, and [`Core::session_stop`] could never end it.
async fn record_and_publish(
    mut events: mpsc::UnboundedReceiver<AgentEvent>,
    shared: Shared,
    (id, run): (i64, u64),
    mut reaper: Reaper,
) {
    let exited = loop {
        match reaper.next(&mut events).await {
            Some(Heard::Event(event @ AgentEvent::Exited { .. })) => break event,
            Some(Heard::Event(event)) => take(&shared, (id, run), &reaper.ending, event),
            Some(Heard::SitesSettled) => settled_in(&shared, (id, run), &reaper.ending),
            // Killed, or gone without a word: that it has ended is said for it.
            None => {
                break AgentEvent::Exited {
                    code: None,
                    stderr: String::new(),
                    signal: None,
                };
            }
        }
    };
    reaper.ending.kill();
    over(&shared, (id, run), &reaper.ending, exited);
    // Last, as `reaper` goes after it: whoever waits for the run's end finds all of the above
    // done.
    lock(&shared.live.endings).remove(&run);
}

/// Deals with the end of run number `run` of session `id`, by how that run stands. Looked at under
/// the lock on the session's handovers, which is held until all is done: a start in between would
/// have the end of one run taken for that of the next, with its messages.
fn over(shared: &Shared, (id, run): (i64, u64), ending: &Ending, exited: AgentEvent) {
    let (store, live) = (&shared.store, &shared.live);
    let handover = live.handover(id);
    let _held = lock(&handover);
    let untaken = live.over_by_itself(id, run);
    match live.standing(id, run, ending) {
        Standing::Current => ended(shared, (id, run), untaken, exited),
        Standing::Replaced => {
            live.note_late(store, id, exited);
            live.forget(id, run);
            // Its end is dropped, and with it that of a turn it was stopped in.
            live.end_leftover_turn(store, id);
        }
        Standing::Discarded => live.forget(id, run),
    }
}

/// Deals with the end of run number `run`, the session's own: `exited` is stored, then the run is
/// forgotten, and only then is it published. So whoever hears of the end finds no run, and what
/// they send next starts another agent; and no other Swarmed gets the lock on the run before the
/// end is stored, which would then stand after what its own agent says.
///
/// What else the end means for the session is done before the run is forgotten too: once it is,
/// another may have started, of which none of this is true.
///
/// `untaken` is what the agent was sent and did not take in, if it ended by itself. That waits in
/// the queue again, first, and is the user's to send: nothing starts an agent for it, which might
/// end on it again and again.
///
/// A signal that ended the agent is an error only where Swarmed had not begun to end it, and is
/// taken out otherwise. An agent that was stopped may go by one before its time is up, and whatever
/// ends Swarmed as it quits may end its agents with it. `untaken` says whether it was stopped,
/// looked at under the lock on the session's handovers: a stop that came first makes the end
/// Swarmed's.
fn ended(
    shared: &Shared,
    (id, run): (i64, u64),
    untaken: Option<Vec<Told>>,
    mut exited: AgentEvent,
) {
    let (store, live) = (&shared.store, &shared.live);
    let died = untaken.is_some().then_some(run);
    if (died.is_none() || live.leaving.load(Ordering::Relaxed))
        && let AgentEvent::Exited { signal, .. } = &mut exited
    {
        *signal = None;
    }
    if died.is_some() {
        lock(&live.left_to_user).insert(id);
    }
    // What it was told and never heard waits in the queue again, so that nothing the user wrote
    // goes missing or is shown as said to an agent that did not get it.
    let mut waits = untaken.unwrap_or_default();
    waits.extend(live.never_heard(id));
    queue::wait_again(store, live, id, &waits, died);
    lock(&live.sent).remove(&id);
    // A full disk must not keep the session from being started again: the run is forgotten and
    // its end published even if storing it failed.
    let exited = live.note_untold(store, id, exited);
    live.checkpoints.forget(id);
    let paused = remote::paused(store, live, id);
    // The first turn of a session a switch made decides whether its source still goes on at its
    // reset (`switching.rs`).
    switching::after_turn(store, live, id, false);
    live.forget_then(id, run, || {
        live.tell_all(exited);
        if let Some(paused) = paused {
            live.tell_all(paused);
        }
    });
}

/// Whether an event of a run that another has taken the place of changes nothing and is
/// dropped: its end, and what it says back. What it reports of Remote Control too, which is
/// about a connection that went with it: kept, it would stand as the session's latest word
/// on the one the run in its place has. And the tokens its turn used so far, its sub-agents'
/// too: with that turn's end dropped, nothing would take them off the screen; and how full its
/// context was, which would stand over the figure of the conversation in its place.
fn dropped_when_late(event: &AgentEvent) -> bool {
    if let AgentEvent::Sub { event, .. } = event {
        return matches!(**event, AgentEvent::TurnTokens { .. });
    }
    matches!(
        event,
        AgentEvent::TurnDone { .. }
            | AgentEvent::Exited { .. }
            | AgentEvent::Heard { .. }
            | AgentEvent::RemoteControl { .. }
            | AgentEvent::TurnTokens { .. }
            | AgentEvent::ContextNow { .. }
    )
}

/// Deals with one event of run number `run` of session `id`, by how that run stands now. An
/// answer to sending work to the background goes to whoever asked, whichever run gave it, and
/// nowhere else: the move itself is reported apart, and so does the answer to a tool call an
/// app asked for. The memory folder a `/memory` screen named is kept as the repository's and
/// goes no further (`memories.rs`), and the models an agent listed as it opened go only to what
/// keeps the agents up to date (`agent_upkeep/reading.rs`). The images a tool returned, and an app
/// read for a call, are kept in the session's folder before the event is stored ([`returned::kept`],
/// [`apps::kept`]), unless the session is gone.
fn take(shared: &Shared, (id, run): (i64, u64), ending: &Ending, event: AgentEvent) {
    shared.live.settles((run, &shared.agent), &event);
    if let AgentEvent::SentToBackground {
        tool_use_id,
        moved,
        refused,
    } = event
    {
        let answer = (moved, refused);
        shared.live.answer_sent(id, tool_use_id.as_deref(), &answer);
        return;
    }
    if let AgentEvent::MemoryFolder { path } = event {
        memories::learned(&lock(&shared.store), id, &path);
        return;
    }
    if let AgentEvent::ModelsListed { models } = event {
        listed(&shared.store, &shared.paths, &shared.agent, &models);
        return;
    }
    if let AgentEvent::AppCalled {
        call,
        result,
        error,
    } = event
    {
        shared.live.apps.answer(id, call, (result, error));
        return;
    }
    let kept = |event| apps::kept(&shared.paths, id, returned::kept(&shared.paths, id, event));
    match shared.live.standing(id, run, ending) {
        Standing::Current => {
            // A request answered here is dropped on purpose: the user was never asked, so
            // there is nothing of it to store, publish or give notice of.
            if !allow_unasked(shared, id, &event) {
                on_event(shared, (id, run), kept(event));
            }
        }
        Standing::Replaced => shared.live.note_late(&shared.store, id, kept(event)),
        // Nothing is left to store it in, and front ends have been told the session is gone.
        Standing::Discarded => {}
    }
}

/// Allows what `event` asks at once, instead of putting it to the user, if it asks to use one
/// of Swarmed's session tools in a session whose role makes them its work
/// ([`roles::uses_unasked`]): all of them out of plan mode, as for a reviewer in Auto from its
/// start, and in it all but the two that start a session and a message that reopens one. Only a
/// call that the agent's backend names for sure counts ([`McpCall`](crate::agent::McpCall)).
/// Says whether it did: the agent was then sent its answer, and nothing of the request is
/// stored; the call and its result are.
fn allow_unasked(shared: &Shared, id: i64, event: &AgentEvent) -> bool {
    let AgentEvent::PermissionRequest {
        request_id,
        mcp_call,
        ..
    } = event
    else {
        return false;
    };
    let Ok(session) = lock(&shared.store).session_by_id(id) else {
        return false;
    };
    let role = session.role.as_deref().and_then(roles::find);
    let given = shared.server.as_str();
    if !roles::uses_unasked(role, session.supervision, given, mcp_call.as_ref()) {
        return false;
    }
    let request_id = request_id.clone();
    let sent = shared
        .live
        .sender(id)
        .map(|commands| commands.send(AgentCommand::Allow { request_id }).is_ok());
    sent.unwrap_or(false)
}

/// What an event of the agent's is once messages told to it mid-turn are accounted for: a
/// message it says it took in is recorded as the user's, there, as they typed it; any other it
/// says back is dropped, since it was recorded when it was sent. What it never heard is seen to
/// at its end ([`ended`]).
fn heard_as(shared: &Shared, id: i64, event: AgentEvent) -> Option<AgentEvent> {
    let live = &shared.live;
    match event {
        AgentEvent::Heard { text } => {
            if let Some(told) = live.heard(id, &text) {
                return Some(AgentEvent::UserMessage {
                    text: told.typed,
                    remote: false,
                    outside: false,
                    at_reset: false,
                    after_error: false,
                    from_session: told.origin.from_session,
                    scheduled: told.origin.scheduled,
                    watched: told.origin.watched,
                    pull_fix: told.origin.pull_fix,
                });
            }
            // Sent from here, and recorded then. What is neither came through Remote Control,
            // typed on claude.ai or in the Claude app: the user's words, which nothing else
            // records.
            let afar = !live.was_sent(id, &text)
                && live.is_remote(id)
                && !remote::is_command_record(&text);
            afar.then_some(AgentEvent::UserMessage {
                text,
                remote: true,
                outside: false,
                at_reset: false,
                after_error: false,
                from_session: None,
                scheduled: None,
                watched: None,
                pull_fix: None,
            })
        }
        _ => Some(event),
    }
}

/// Stores and publishes an event of the session's agent, and does what follows from it. Its end
/// is dealt with apart ([`ended`]).
fn on_event(shared: &Shared, (id, run): (i64, u64), event: AgentEvent) {
    let (store, live) = (&shared.store, &shared.live);
    let event = heard_as(shared, id, event);
    let Some(event) = event.and_then(|event| remote::reported(store, live, id, event)) else {
        return;
    };
    let turn_over = matches!(event, AgentEvent::TurnDone { .. });
    let refused = continuation::refused_until_reset(&event);
    // A turn that ended well makes room for the next message the user left waiting, and so
    // does one the user stopped (marked by `session_interrupt`). One that failed does not:
    // what comes next is then theirs to decide.
    let finished = matches!(
        event,
        AgentEvent::TurnDone {
            is_error: false,
            ..
        }
    );
    // A tool has answered or the turn is over: time to show what the agent handed to
    // Swarmed's own tool meanwhile, however it came to call it.
    let settled = matches!(
        &event,
        AgentEvent::ToolResult { .. } | AgentEvent::TurnDone { .. }
    ) || matches!(&event, AgentEvent::Sub { event, .. } if matches!(**event, AgentEvent::ToolResult { .. }));
    // Kept before the end is told: a message sent the moment it is begins a turn of its own.
    if turn_over {
        checkpoints::after_turn((store, live, &shared.paths), id);
    }
    // A new Claude Code may offer other models: its account's are read again, by the way.
    crate::claude_models::heard(shared.reread.as_ref(), &event, store, live);
    // A full disk must not cut the user off from a running agent: the event is published
    // even if storing it failed.
    live.note(store, id, event).ok();
    if let Some(reset) = refused {
        // The continuation first: a switch made the moment it is marked drops it, so that the
        // work is never done twice (`switching.rs`).
        continuation::after_refusal(store, live, &shared.paths, id, reset);
        switching::after_refusal(store, &shared.paths, id, reset);
    }
    if settled {
        show_views(store, live, id, &shared.spool);
        notice_moved(shared, id);
    }
    if turn_over {
        // The first turn of a session a switch made decides whether its source still goes on
        // at its reset (`switching.rs`).
        switching::after_turn(store, live, id, finished);
        end_turn(shared, (id, run), finished);
    }
}

/// What follows the end of a turn. The first waiting message goes if the turn ended well or
/// the user stopped it ([`Core::session_interrupt`], [`Core::session_send_now`]), unless a
/// message went to the agent since; an agent whose settings changed during the turn is
/// started again first, or once the turn of a message that went since has ended. A site
/// question still open holds back neither ([`Live::agent_busy`]).
fn end_turn(shared: &Shared, (id, run): (i64, u64), finished: bool) {
    let (store, live) = (&shared.store, &shared.live);
    // Held until the message has gone: one sent from the queue at once right as the turn
    // ended is then either sent here or already with the agent, never both.
    let mut pressing = live.queues.pressing();
    let pressed = pressing.take(id, run);
    let busy = live.engaged(store, id);
    let lets_go = finished || pressed;
    let mut left = lock(&live.left_to_user);
    if lets_go {
        left.remove(&id);
    } else {
        left.insert(id);
    }
    drop(left);
    let sends = lets_go && !busy;
    // Restarting now would end the turn of a message that went since.
    let restarts = (!busy).then(|| lock(&live.restarts).remove(&id)).flatten();
    let free = restarts.is_none_or(|why| restart(shared, id, sends, why));
    if sends && free {
        queue::send_next_by_itself(&shared.outbox(), id).ok();
    }
}

/// [`sites_settled`], unless run number `run` of session `id` is no longer the session's own.
fn settled_in(shared: &Shared, (id, run): (i64, u64), ending: &Ending) {
    if shared.live.standing(id, run, ending) == Standing::Current {
        sites_settled(shared, id);
    }
}

/// What follows the last site question of a session closing, in the process that runs its
/// agent, however it closed: what the question alone held back goes, as at a turn's end. A
/// message the user queued while the session showed it waiting on them is sent, and an agent
/// whose settings changed meanwhile is started again first. Not while a turn is under way,
/// whose own end sees to both; and as after a turn's end, nothing is sent after a turn that
/// failed ([`Live::left_to_user`]), though an owed restart is done.
fn sites_settled(shared: &Shared, id: i64) {
    let live = &shared.live;
    // Held as at a turn's end: what is sent from the queue goes once.
    let _pressing = live.queues.pressing();
    if live.engaged(&shared.store, id) {
        return;
    }
    let sends = !lock(&live.left_to_user).contains(&id);
    let restarts = lock(&live.restarts).remove(&id);
    let free = restarts.is_none_or(|why| restart(shared, id, sends, why));
    if sends && free {
        queue::send_next_by_itself(&shared.outbox(), id).ok();
    }
}

/// Stops the agent of a session whose settings or variables changed during the turn that is
/// now over, so that it starts again with them. With nothing to send, it starts with the next
/// message, through everything a start works out. A message waiting in the queue that is sent
/// as this turn ends is to be answered with what the user wants now: the agent is started
/// again here, before the message goes, with the variables, servers and guidance `why` holds
/// if it holds any. An agent whose start could not be worked out anew is only stopped, and
/// the message waits.
///
/// Says whether the next message may go: not to an agent that is in a turn again, which is
/// started again once that is over.
fn restart(shared: &Shared, id: i64, sends: bool, why: Restart) -> bool {
    let waiting = sends && shared.live.queues.is_waiting(id);
    if waiting
        && why != Restart::Afresh
        && let Ok(launched) = relaunch(shared, id, why.clone())
    {
        return launched == Launched::Runs;
    }
    let handover = shared.live.handover(id);
    let _held = lock(&handover);
    shared.live.stop_to_restart(&shared.store, id, why)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{AgentHandle, RemoteState};

    #[test]
    fn a_replaced_run_has_no_say_on_remote_control_but_its_words_are_kept() {
        let failed = AgentEvent::RemoteControl {
            state: RemoteState::Failed,
            url: None,
            remote_id: None,
            detail: Some("the bridge closed".into()),
        };
        assert!(dropped_when_late(&failed));
        assert!(dropped_when_late(&AgentEvent::Heard { text: "hi".into() }));
        assert!(!dropped_when_late(&AgentEvent::Text { text: "hi".into() }));
    }

    #[test]
    fn the_tokens_a_turn_has_used_so_far_are_only_shown_a_sub_agents_too() {
        let so_far = AgentEvent::TurnTokens {
            tokens: crate::agent::Tokens {
                input: 1_200,
                output: 80,
            },
            phase: crate::agent::TokenPhase::Response,
        };
        let of_sub = |event: AgentEvent| AgentEvent::Sub {
            parent: "toolu_agent".into(),
            event: Box::new(event),
        };
        assert!(shown_only(&so_far));
        assert!(shown_only(&of_sub(so_far.clone())));
        // What a sub-agent says is kept, as ever.
        let words = of_sub(AgentEvent::Text { text: "hi".into() });
        assert!(!shown_only(&words));
        // A run another took the place of says nothing of its turn's tokens.
        assert!(dropped_when_late(&so_far));
        assert!(dropped_when_late(&of_sub(so_far)));
        assert!(!dropped_when_late(&words));
    }

    #[test]
    fn how_full_the_context_is_while_a_turn_runs_is_only_shown_and_never_late() {
        let now = AgentEvent::ContextNow { used: 53_203 };
        assert!(shown_only(&now));
        assert!(dropped_when_late(&now));
        assert_eq!(SessionStatus::after(&now, false), None);
        // The report it stands in for until the next is kept, as ever.
        let report = AgentEvent::ContextUsage {
            used: 53_203,
            max: 400_000,
            categories: vec![],
            compact_at: None,
            auto_compact: None,
        };
        assert!(!shown_only(&report));
        assert!(!dropped_when_late(&report));
    }

    /// A start worked out anew whose variables are `env`.
    fn renewed(env: SecretEnv) -> Restart {
        Restart::Renewed(Renewed {
            env,
            mcp_servers: vec![],
            guidance: Some("# The task's devices".into()),
            devices: Some(DeviceIds::default()),
            server: ServerName::Plain,
        })
    }

    #[test]
    fn a_restart_kept_for_a_turn_s_end_goes_with_an_agent_that_went_before_it() {
        let live = Live::default();
        let env = SecretEnv(vec![("KEY".into(), "made up".into())]);
        lock(&live.restarts).insert(7, renewed(env));
        lock(&live.restarts).insert(8, Restart::Settings);
        live.forget(7, 1);
        let kept: Vec<i64> = lock(&live.restarts).keys().copied().collect();
        assert_eq!(kept, [8]);
    }

    /// An agent that says what the test has it say. A task of its keeps the channel of its events
    /// open until it is aborted, as one that waits for commands does.
    #[derive(Debug, Default)]
    struct Prompted {
        says: Mutex<Option<mpsc::UnboundedSender<AgentEvent>>>,
        /// Closed once that task has ended.
        held: Mutex<Option<oneshot::Receiver<()>>>,
    }

    impl AgentBackend for Prompted {
        fn start(&self, _spec: SessionSpec) -> Result<AgentHandle> {
            let (says, events) = mpsc::unbounded_channel();
            let (commands, heard) = mpsc::unbounded_channel();
            let (holds, held) = oneshot::channel();
            *lock(&self.says) = Some(says.clone());
            *lock(&self.held) = Some(held);
            let holding = tokio::spawn(hold((says, heard, holds)));
            Ok(AgentHandle {
                events,
                commands,
                pid: None,
                tasks: vec![holding.abort_handle()],
            })
        }
    }

    /// Keeps `held` and never ends by itself.
    async fn hold<T>(held: T) {
        std::future::pending::<()>().await;
        drop(held);
    }

    /// Woken by the next event published, in the thread that publishes it: looks there and then
    /// whether session `id` still counts as running, which whoever hears the event could find.
    struct LooksAtOnce {
        live: Arc<Live>,
        id: i64,
        found: Mutex<Option<bool>>,
    }

    impl std::task::Wake for LooksAtOnce {
        fn wake(self: Arc<Self>) {
            // Where the lock is taken, whoever asks waits for it, until the run is forgotten.
            let running = self.live.commands.try_lock();
            let found = running.is_ok_and(|running| running.contains_key(&self.id));
            lock(&self.found).get_or_insert(found);
        }
    }

    /// The next event published, which `publishes` brings about, once `looks` has been woken by
    /// it.
    async fn heard_by(
        looks: &Arc<LooksAtOnce>,
        bus: &mut broadcast::Receiver<SessionEvent>,
        publishes: impl FnOnce(),
    ) -> SessionEvent {
        let waker = std::task::Waker::from(Arc::clone(looks));
        let mut next = std::pin::pin!(bus.recv());
        let mut asked = std::task::Context::from_waker(&waker);
        assert!(next.as_mut().poll(&mut asked).is_pending());
        publishes();
        // Not asked again before that: whoever asks last is the one that is woken.
        while lock(&looks.found).is_none() {
            tokio::task::yield_now().await;
        }
        next.await.expect("published")
    }

    /// A core on `backend` in `dir`, and a session of a task there.
    fn core_with_session(dir: &Path, backend: Arc<Prompted>) -> (Core, i64) {
        let paths = crate::own_config::tests::paths_in(dir);
        let core = Core::with_backend(paths, backend).expect("opens");
        let task = {
            let store = core.store();
            let project = store.project_insert("p", dir).expect("inserts");
            let task = crate::store::NewTask {
                project_id: project.id,
                name: "t",
                branch: "b",
                base_ref: "main",
                worktree_path: dir,
                slot: 1,
                environment: None,
                branch_made: true,
                issue: None,
                tracker_issue: None,
                fetched_head: None,
                account: None,
                group_task: None,
            };
            store.task_insert(&task).expect("inserts").id
        };
        let session = core.session_insert(task, &SessionOptions::default());
        (core, session.expect("inserts").id)
    }

    #[tokio::test]
    async fn an_agents_end_is_heard_once_its_run_is_forgotten_whatever_holds_its_channel() {
        let dir = tempfile::tempdir().expect("temp dir");
        let agent = Arc::new(Prompted::default());
        let (core, id) = core_with_session(dir.path(), Arc::clone(&agent));
        core.session_start(id, Auth::default()).expect("starts");
        let says = lock(&agent.says).take().expect("started");
        let looks = Arc::new(LooksAtOnce {
            live: Arc::clone(&core.live),
            id,
            found: Mutex::default(),
        });
        let mut bus = core.subscribe();
        let exited = AgentEvent::Exited {
            code: Some(143),
            stderr: String::new(),
            signal: None,
        };
        let heard = heard_by(&looks, &mut bus, || says.send(exited).expect("followed"));
        let heard = tokio::time::timeout(Duration::from_secs(5), heard).await;
        let heard = heard.expect("published");
        assert!(matches!(heard.event, AgentEvent::Exited { .. }));
        assert_eq!(*lock(&looks.found), Some(false));
        assert!(!core.live.is_running(id));

        // What was left of the agent's tasks goes with it.
        let held = lock(&agent.held).take().expect("started");
        let gone = tokio::time::timeout(Duration::from_secs(5), held).await;
        assert!(gone.expect("aborted").is_err());
    }

    #[test]
    fn a_start_worked_out_anew_wins_over_new_settings_and_the_later_over_the_earlier() {
        let env = |value: &str| SecretEnv(vec![("KEY".into(), value.into())]);
        let first = renewed(env("one"));
        let second = renewed(env("two"));
        assert_eq!(Restart::Settings.then(Restart::Settings), Restart::Settings);
        assert_eq!(Restart::Settings.then(first.clone()), first);
        assert_eq!(first.clone().then(Restart::Settings), first);
        assert_eq!(first.clone().then(second.clone()), second);
        assert_eq!(first.clone().then(Restart::Afresh), Restart::Afresh);
        assert_eq!(Restart::Afresh.then(Restart::Settings), Restart::Afresh);
        assert_eq!(Restart::Afresh.then(first.clone()), first);
        // A restart kept for later says which variables, never what they hold.
        assert!(!format!("{second:?}").contains("two"));
    }

    #[test]
    fn a_message_said_back_is_known_as_sent_once_whatever_space_is_around_it() {
        let live = Live::default();
        live.sent(7, "hello\n");
        assert!(!live.was_sent(7, "something typed elsewhere"));
        assert!(!live.was_sent(8, "hello"));
        assert!(live.was_sent(7, "hello"));
        // Said back, it is forgotten: the same words again were typed elsewhere.
        assert!(!live.was_sent(7, "hello"));
    }

    /// A run started with `devices`, and what its agent is told.
    fn run_with(devices: Option<DeviceIds>) -> (Run, mpsc::UnboundedReceiver<AgentCommand>) {
        let (commands, agent) = mpsc::unbounded_channel();
        let (stop, _stopped) = oneshot::channel();
        let run = Run {
            number: 1,
            commands,
            _stop: stop,
            told: SessionSettings::default(),
            repolore: RepoloreUse::None,
            auth: Auth::Subscription,
            devices,
            sites_settled: mpsc::unbounded_channel().0,
        };
        (run, agent)
    }

    #[test]
    fn an_agent_names_the_devices_it_started_with_or_those_it_is_to_start_again_with() {
        let live = Live::default();
        let ids = |ios: &str| DeviceIds {
            ios: Some(ios.into()),
            android: None,
        };
        assert_eq!(live.devices_known(7), None, "not running here");
        live.commands().insert(7, run_with(Some(ids("old"))).0);
        live.commands().insert(8, run_with(None).0);
        assert_eq!(live.devices_known(7), Some(ids("old")));
        assert_eq!(live.devices_known(8), None, "a chat names none");

        lock(&live.restarts).insert(7, Restart::Settings);
        assert_eq!(live.devices_known(7), Some(ids("old")));
        let anew = Renewed {
            env: SecretEnv::default(),
            mcp_servers: vec![],
            guidance: None,
            devices: Some(ids("new")),
            server: ServerName::Plain,
        };
        lock(&live.restarts).insert(7, Restart::Renewed(anew));
        assert_eq!(live.devices_known(7), Some(ids("new")));
        // What it was started with stays until it is started again.
        assert_eq!(live.devices_started_with(7), Some(ids("old")));
        lock(&live.restarts).insert(7, Restart::Afresh);
        assert_eq!(
            live.devices_known(7),
            None,
            "it starts with what holds then"
        );
    }

    #[test]
    fn a_message_heard_is_recorded_as_typed_whatever_was_told_before_it() {
        let live = Live::default();
        let (run, _agent) = run_with(None);
        live.commands().insert(7, run);
        let told = |sent: &str, typed: &str, from_session: Option<i64>| Told {
            sent: sent.to_string(),
            typed: typed.to_string(),
            origin: Origin::from_session(from_session),
        };
        live.tell(7, told("never said back", "/lost", Some(3)))
            .expect("tells");
        live.tell(7, told("what the skill says", "/skill", None))
            .expect("tells");
        live.tell(7, told("from a planner", "from a planner", Some(3)))
            .expect("tells");
        let heard = |text: &str| {
            live.heard(7, text)
                .map(|told| (told.typed, told.origin.from_session))
        };
        // One the agent never says back does not keep the next from being recorded.
        assert_eq!(heard("something else"), None);
        assert_eq!(
            heard("what the skill says"),
            Some(("/skill".to_string(), None))
        );
        assert_eq!(heard("what the skill says"), None);
        // Who left it is kept with it.
        let planner = Some(("from a planner".to_string(), Some(3)));
        assert_eq!(heard("from a planner"), planner);
        let never: Vec<(String, Option<i64>)> = live
            .never_heard(7)
            .into_iter()
            .map(|told| (told.typed, told.origin.from_session))
            .collect();
        assert_eq!(never, [("/lost".to_string(), Some(3))]);
        assert!(live.never_heard(7).is_empty());
    }

    #[test]
    fn a_title_is_taken_from_what_was_typed_and_not_from_what_was_pasted() {
        let paste = "<pasted_text_1>\nBuild ok\nTests ok\n</pasted_text_1>";
        assert_eq!(
            title_from(&format!("{paste}\nsummarise this report")),
            "summarise this report"
        );
        assert_eq!(
            title_from(&format!("look at {paste} please")),
            "look at  please"
        );
        assert_eq!(title_from(paste), "Pasted text");
        // A tag that is only mentioned is text like any other.
        assert_eq!(
            title_from("what is <pasted_text_1> for?"),
            "what is <pasted_text_1> for?"
        );
    }

    #[test]
    fn a_session_mentioned_is_read_as_its_title_in_a_title() {
        assert_eq!(
            title_from("carry on from [@42 Fix the login form] and more"),
            "carry on from Fix the login form and more"
        );
        assert_eq!(title_from("ask [@7] about it"), "ask session 7 about it");
        // A pull request or an issue the same way.
        assert_eq!(
            title_from("review [#142 Fix the login form] and [#12]"),
            "review Fix the login form and #12"
        );
        assert_eq!(title_from("a heading # [#x] [#"), "a heading # [#x] [#");
        // What only looks like one stays as it was typed.
        assert_eq!(title_from("a [@x] and [@3no]"), "a [@x] and [@3no]");
    }

    #[test]
    fn title_is_the_first_line_shortened() {
        assert_eq!(title_from("  fix the login\nmore detail"), "fix the login");
        let long = "x".repeat(200);
        let title = title_from(&long);
        assert_eq!(title.chars().count(), TITLE_CHARS);
        assert!(title.ends_with('…'));
    }

    #[test]
    fn a_suggested_title_loses_its_quotes_and_extra_lines() {
        assert_eq!(
            shortened("  \"Fix the login loop\"\n\nSure!", 60),
            "Fix the login loop"
        );
        assert_eq!(shortened("   ", 60), "");
    }

    #[test]
    fn what_a_sub_agent_does_leaves_the_status_as_it_is() {
        let said = AgentEvent::Sub {
            parent: "tool-1".to_string(),
            event: Box::new(AgentEvent::Text {
                text: "looking".to_string(),
            }),
        };
        assert_eq!(SessionStatus::after(&said, false), None);
    }

    #[test]
    fn exit_code_decides_between_idle_and_errored() {
        let ends = [
            (Some(0), None, SessionStatus::Idle),
            (None, None, SessionStatus::Idle),
            (Some(1), None, SessionStatus::Errored),
            (None, Some(9), SessionStatus::Errored),
        ];
        for (code, signal, stands) in ends {
            let exited = AgentEvent::Exited {
                code,
                stderr: String::new(),
                signal,
            };
            let after = SessionStatus::after(&exited, false);
            assert_eq!(after, Some(stands), "{exited:?}");
            let unread = leaves_something_to_read(&exited);
            assert_eq!(unread, stands == SessionStatus::Errored, "{exited:?}");
        }
    }

    #[test]
    fn a_session_waits_until_every_request_is_decided() {
        let live = Live::default();
        let request = |id: &str| AgentEvent::PermissionRequest {
            request_id: id.into(),
            tool_name: "Bash".into(),
            input: Value::Null,
            description: None,
            mcp_call: None,
        };
        let answered = |id: &str| AgentEvent::PermissionAnswered {
            request_id: id.into(),
            allowed: true,
            by_session: None,
        };
        let result = AgentEvent::ToolResult {
            tool_use_id: "t1".into(),
            content: String::new(),
            is_error: false,
            images: Vec::new(),
            returned: Vec::new(),
        };
        let statuses: Vec<_> = [
            request("a"),
            request("b"),
            answered("a"),
            result,
            answered("b"),
        ]
        .iter()
        .map(|event| live.status_after(1, event, None).0)
        .collect();
        let (waiting, working) = (Some(SessionStatus::Waiting), Some(SessionStatus::Working));
        assert_eq!(statuses, [waiting, waiting, waiting, waiting, working]);
        assert!(!live.is_open(1, "b"));
    }

    #[test]
    fn a_site_question_alone_never_makes_the_agent_busy_and_its_last_answer_is_told() {
        use SessionStatus::{Idle, Waiting, Working};
        let live = Live::default();
        let busy = |row| is_busy_status(live.status_beneath_sites(1, row));
        // Asked during a turn: the turn is what is busy.
        let asked = live.status_after(1, &site_asked("s"), Some(Working));
        assert_eq!(asked, (Some(Waiting), false));
        assert!(busy(Waiting));
        // The turn over, the row still waits on the user; the agent does not.
        assert_eq!(
            live.status_after(1, &turn_done(), None),
            (Some(Waiting), false)
        );
        assert!(!busy(Waiting));
        assert_eq!(
            live.status_after(1, &site_asked("t"), None),
            (Some(Waiting), false)
        );
        assert_eq!(
            live.status_after(1, &site_answered("s"), None),
            (Some(Waiting), false)
        );
        // Only the last one closing says so, and one that was not open says nothing.
        let last = live.status_after(1, &site_answered("t"), None);
        assert_eq!(last, (Some(Idle), true));
        assert_eq!(
            live.status_after(1, &site_answered("t"), None),
            (None, false)
        );
        // With none open, the row says it.
        assert!(busy(Waiting));
        assert!(!busy(Idle));
    }

    /// The statuses a session whose row says `row` goes through as `events` happen, and
    /// whether anything is still kept of what it waits on after them.
    fn statuses(row: SessionStatus, events: &[AgentEvent]) -> (Vec<Option<SessionStatus>>, bool) {
        let live = Live::default();
        let statuses = events
            .iter()
            .map(|event| live.status_after(1, event, Some(row)).0)
            .collect();
        (statuses, lock(&live.open_requests).is_empty())
    }

    /// Each case's name, the status the session's row says before its events, and what each
    /// event leads to, checked with nothing kept once the last is answered.
    type Cases = Vec<(
        &'static str,
        SessionStatus,
        Vec<(AgentEvent, Option<SessionStatus>)>,
    )>;

    fn check(cases: Cases) {
        for (case, row, steps) in cases {
            let (events, expected): (Vec<_>, Vec<_>) = steps.into_iter().unzip();
            let (went, nothing_kept) = statuses(row, &events);
            assert_eq!(went, expected, "{case}");
            assert!(nothing_kept, "{case}: nothing kept once answered");
        }
    }

    fn site_asked(id: &str) -> AgentEvent {
        AgentEvent::SiteAsked {
            request_id: id.into(),
            host: "example.com".into(),
            url: "https://example.com/".into(),
            tab: "T1".into(),
            local: false,
        }
    }

    fn site_answered(id: &str) -> AgentEvent {
        AgentEvent::SiteAnswered {
            request_id: id.into(),
            answer: crate::agent::SiteAnswer::Once,
        }
    }

    fn typed() -> AgentEvent {
        let typed = event_from_json(r#"{"type":"user_message","text":"go"}"#);
        assert!(matches!(typed, AgentEvent::UserMessage { .. }));
        typed
    }

    fn turn_done() -> AgentEvent {
        AgentEvent::TurnDone {
            is_error: false,
            result: None,
            cost_usd: None,
            duration_ms: None,
            tokens: None,
        }
    }

    #[test]
    fn an_open_site_question_keeps_the_session_waiting_until_answered_whatever_its_turn_does() {
        use SessionStatus::{Idle, Waiting, Working};
        let (asked, answered) = (site_asked, site_answered);
        let text = AgentEvent::Text { text: "on".into() };
        check(vec![
            (
                "asked and answered during a turn",
                Idle,
                vec![
                    (typed(), Some(Working)),
                    (asked("s"), Some(Waiting)),
                    (text, Some(Waiting)),
                    (answered("s"), Some(Working)),
                    (turn_done(), Some(Idle)),
                ],
            ),
            (
                "asked during a turn, answered after it ended",
                Working,
                vec![
                    (asked("s"), Some(Waiting)),
                    (turn_done(), Some(Waiting)),
                    (answered("s"), Some(Idle)),
                ],
            ),
            (
                "asked while idle",
                Idle,
                vec![(asked("s"), Some(Waiting)), (answered("s"), Some(Idle))],
            ),
            (
                "two asked, the next message sent meanwhile",
                Idle,
                vec![
                    (asked("s"), Some(Waiting)),
                    (asked("t"), Some(Waiting)),
                    (typed(), Some(Waiting)),
                    (answered("t"), Some(Waiting)),
                    (answered("t"), None),
                    (answered("s"), Some(Working)),
                ],
            ),
        ]);
    }

    #[test]
    fn a_site_question_is_closed_apart_from_a_permission_request_and_a_failure_stays() {
        use SessionStatus::{Errored, Waiting, Working};
        let (asked, answered) = (site_asked, site_answered);
        let request = AgentEvent::PermissionRequest {
            request_id: "p".into(),
            tool_name: "Bash".into(),
            input: Value::Null,
            description: None,
            mcp_call: None,
        };
        let decided = AgentEvent::PermissionAnswered {
            request_id: "p".into(),
            allowed: true,
            by_session: None,
        };
        let failed = AgentEvent::Exited {
            code: Some(1),
            stderr: String::new(),
            signal: None,
        };
        check(vec![
            (
                "a permission request open beside it, decided first",
                Working,
                vec![
                    (request.clone(), Some(Waiting)),
                    (asked("s"), Some(Waiting)),
                    (decided.clone(), Some(Waiting)),
                    (answered("s"), Some(Working)),
                ],
            ),
            (
                "a permission request open beside it, answered last",
                Working,
                vec![
                    (asked("s"), Some(Waiting)),
                    (request, Some(Waiting)),
                    (answered("s"), Some(Waiting)),
                    (decided, Some(Working)),
                ],
            ),
            (
                "the agent failed while it was asked",
                Working,
                vec![
                    (asked("s"), Some(Waiting)),
                    (failed, Some(Errored)),
                    (answered("s"), Some(Errored)),
                ],
            ),
            (
                "asked while errored",
                Errored,
                vec![(asked("s"), Some(Errored)), (answered("s"), Some(Errored))],
            ),
        ]);
    }

    #[test]
    fn unreadable_stored_events_are_kept_as_other() {
        assert!(matches!(
            event_from_json(r#"{"type":"from_the_future"}"#),
            AgentEvent::Other { .. }
        ));
        assert!(matches!(
            event_from_json("not json"),
            AgentEvent::Other { .. }
        ));
    }
}
