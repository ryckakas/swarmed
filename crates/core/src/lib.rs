//! The headless core of Swarmed.
//!
//! Every front end (the CLI, the desktop app) drives this crate and nothing else. It has no
//! UI dependency.
//!
//! Its API makes no promise of stability. It is published so that the `swarmed` command can be
//! installed from crates.io, and each `swarmed` requires the `swarmed-core` of its own version
//! exactly. Any release may change the API, whatever its version number: code of your own on
//! this crate should require one version exactly (`swarmed-core = "=X.Y.Z"`).

mod account_usage;
mod accounts;
mod action_runs;
mod actions;
pub mod agent;
mod agent_models;
mod agent_setup;
mod agent_upkeep;
mod agents;
mod analytics;
mod apps;
mod asking;
mod attach;
mod background;
mod browser;
mod builtin_mcp;
mod changes;
mod chats;
mod check_summaries;
mod checkpoints;
mod claude_models;
mod cleanup;
mod clone;
mod cloud;
mod commands;
mod compacting;
mod config;
mod configure;
mod continuation;
mod costs;
mod deciding;
mod devices;
mod dictation;
mod effort;
mod elsewhere;
mod environments;
mod error;
mod export;
mod files;
mod find;
mod following;
mod fork;
mod from_device;
mod front_matter;
mod git;
mod git_hooks;
mod github_mentions;
mod go_on;
mod groups;
mod guides;
mod handoff;
mod helpers;
mod highlights;
pub mod hooks;
mod inbox;
mod installers;
mod issues;
mod keep_awake;
mod key_file;
mod layouts;
mod leftovers;
mod lenient;
mod links;
mod marks;
pub mod mcp;
mod mcp_codex;
mod mcp_cursor;
mod mcp_grok;
mod mcp_opencode;
mod mcp_own;
mod mcp_plugins;
mod mcp_pool;
mod memories;
mod mentions;
mod merging;
mod muting;
mod naming;
mod notes;
mod notices;
mod open;
mod order;
mod outside;
mod overview;
mod own_config;
mod pairing;
mod parents;
mod pasted;
mod paths;
mod peers;
mod phone_app;
mod phone_pairing;
mod phone_push;
mod phone_relays;
mod phone_settings;
pub mod phone_words;
mod pinned;
mod plain_text;
mod prefix;
mod presence;
mod publish;
mod publish_hooks;
mod pull_fixes;
mod pulls;
mod put_away;
mod queue;
mod reach;
mod remote;
mod remote_access;
mod repolore;
mod returned;
mod reviewers;
mod reviews;
mod rewind;
mod roles;
mod schedules;
mod search;
pub mod secrets;
mod session_times;
mod sessions;
mod settings;
mod setups;
mod shellenv;
mod side;
mod skills;
mod snapshots;
mod snooze;
mod stacks;
mod start_options;
mod starting;
mod statusline;
mod store;
mod stylesheet;
mod switching;
mod tasks;
mod templates;
mod termconfig;
mod terminal;
mod toolserver;
mod trackers;
mod usage;
mod usage_copy;
mod vars;
mod versions;
mod views;
mod watches;
mod whole_file;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard};

pub use account_usage::{
    AccountUsage, Billed, ExtraPays, ExtraUsageHeard, UsageOfAccount, UsageShown, UsageSide,
    UsageWindow,
};
pub use accounts::{Account, AccountChoice, MAIN_ACCOUNT};
pub use action_runs::ActionRun;
pub use actions::Action;
use agent::{AgentBackend, ClaudeNamer, Namer};
pub use agent_setup::{AgentSetup, openrouter_models};
pub use agent_upkeep::{
    AgentUpkeep, UpdateMethod, UpkeepHeld, UpkeepLook, UpkeepOutcome, UpkeepWhy,
    follow_agent_upkeep,
};
use agents::Agents;
pub use agents::{AgentInfo, CLAUDE, Capabilities, DEFAULT_AGENT, ModelInfo, ModelList};
pub use analytics::TurnStats;
pub use attach::{ATTACHED_FILES, Attached, with_files};
pub use background::{BackgroundCount, BackgroundOutput, BackgroundTask};
pub use browser::sites::{BrowserSite, SiteChoice};
pub use browser::{
    BrowserEvent, BrowserGo, BrowserSetup, BrowserState, BrowserTab, ConsoleLevel, ConsoleLine,
    ELEMENTS_PICKED, ElementBox, ElementStyle, FRAMES_A_SECOND, KeyInput, KeyKind, MAX_HTML_CHARS,
    MAX_TEXT_CHARS, Modifiers, MouseInput, MouseKind, PageDialog, PickedElement, Viewport,
    follow_browsers, with_elements,
};
pub use builtin_mcp::{
    BuiltinMcpView, BuiltinRegistration, BuiltinState, CheckKind, DoctorCheck, ExistingSetup,
    HeldSession, OldServer, REPOLORE,
};
pub use shellenv::learn_shell_path;

pub use apps::{AppCsp, AppPolicy, AppShown, MAX_APP_MB, app_policy};
pub use changes::{ChangeKind, FileChange, FileDiff};
pub use chats::CHATS;
pub use checkpoints::{
    AuthorRun, AuthorTurn, KEPT_TURNS, LineAuthor, LineAuthors, MAX_UNTRACKED_BYTES, SkippedFile,
    Turn, TurnChanges, TurnRef, annotated,
};
pub use cleanup::{Cleaned, Cleanup, CleanupItem, CleanupKind, CleanupRun, NotCleaned};
pub use cloud::{CloudOrigin, CloudProvider, CloudTask, MAX_DELEGATED};
pub use commands::{CommandKind, SlashCommand};
pub use compacting::{
    COMPACT_WINDOWS, CompactSent, MIN_COMPACT_WINDOW, compact_text, compact_window_named,
};
pub use config::{Hooks, ProjectConfig};
pub use continuation::{CONTINUE_MESSAGE, follow_resets};
pub use costs::{CostCoverage, Costs, Coverage, DayCost, TaskCost};
pub use devices::{
    AndroidChoices, DEVICE_LIMITS, DEVICES_AT_ONCE, DeviceChoice, DeviceChoices, DeviceMark,
    DevicePlatform, DeviceState, IosChoices, follow_devices,
};
pub use devices::{DeviceEvent, DeviceKey, DeviceTouch, DeviceWheel};
pub use dictation::{
    DICTATION_PROGRAM, DictationEvent, DictationPermission, DictationSink, child as dictation_child,
};
pub use elsewhere::{SettingsReach, follow_others};
pub use environments::{Environment, EnvironmentChoice};
pub use error::{Error, Result};
pub use export::{ExportFormat, ExportParts};
pub use files::{FileEntry, FileListing, TaskFile};
pub use find::{Found, FoundKind};
pub use following::{
    FIRST_BACKOFF, MAX_BACKOFF, OPEN, PullChange, QUIET, QUIET_AFTER, RUNNING, follow_pulls,
    pull_wait,
};
pub use from_device::{FromDevice, supervision_from_device};
pub use github_mentions::{
    FRESH_EVERY, GITHUB_LISTED, GitHubItem, GitHubItems, GitHubKind, GitHubState,
    MENTIONED_ON_GITHUB, with_github,
};
pub use groups::{Group, LinkOutcome, MemberTask, SiblingLink};
pub use guides::{
    Guide, GuidePlace, GuideStop, GuideWriter, LineRange, MechanicalGroup, MechanicalKind,
};
pub use handoff::MAX_HANDED;
pub use hooks::OutputSink;
pub use inbox::{Inbox, InboxItem, InboxKind, InboxLine, InboxSection, Motion, changes_inbox};
pub use issues::{
    ISSUES_LISTED, Issue, IssueComment, IssueDetail, IssueFilter, IssueList, IssueRef, IssueSource,
    IssueState, IssueWho, MAX_ISSUES_LISTED, Tracker, TrackerIssue,
};
pub use layouts::{
    Colour, Colours, CustomLayout, LayoutBase, LevelColours, SidebarLevel, SidebarLevels,
    StatusColours, StatusLine, TextSizes, layout_schema,
};
pub use links::{
    Link, LinkOpened, LinkTarget, MAX_LINK_BYTES, MAX_LINK_TEXT_CHARS, ParsedLink, parse_link,
};
pub use marks::{MAX_MARK_LABEL_CHARS, Mark, MarkColour};
pub use mcp_own::{McpServerInput, McpServerView};
pub use memories::{Memories, Memory};
pub use mentions::{MENTIONED_SESSIONS, MENTIONED_SESSIONS_SAID, Mention, with_mentions};
pub use merging::{MergeMethod, MergeOutcome, MergeReport, MergeRules, MergeWhen};
pub use naming::TaskNaming;
pub use notices::{Loudness, Notice, NoticeKind, Tone, notify_sounds};
pub use open::open_link;
pub use outside::{Changes, Goes, Older, OutsideSession, OutsideSessions};
pub use overview::{ProjectOverview, TaskOverview};
pub use pairing::{
    CODE_LENGTH, CODE_LETTERS, CODE_LIFETIME, DEVICES_CHANGED, DeviceKind, MAX_NAME_CHARS,
    MAX_TRIES, PairedDevice, PairingStart, SEEN_EVERY, TOKEN_BYTES,
};
pub use parents::{Descendant, nested_sessions};
pub use pasted::MAX_IMAGE_MB;
pub use paths::{ChromeCaches, Paths};
pub use peers::{Delivery, MAX_DEPTH, MAX_SPAWNED, PeerSpawn, PeerTask, Reachable, WORKER_LIMITS};
pub use phone_app::{
    CONNECTED_FOR, KEY_BYTES, PhoneAppMark, PhoneAppSaid, PhoneCaller, PhoneConnection,
    PhoneHostKey, PhoneWay,
};
pub use phone_pairing::{PhonePairing, PhonePairingStage, PhonePairingTimes, PhoneUnserved};
pub use phone_push::{
    PHONE_PUSH_ANSWER_WITHIN, PhonePush, PhonePushAnswer, PhonePushMessage, PhonePushNext,
    PhonePushTime,
};
pub use phone_relays::PHONE_RELAYS;
pub use phone_settings::{
    PhonePairingSeen, PhonePairingShown, PhonePairingSink, PhoneRelay, PhoneStatus,
};
pub use prefix::{EXAMPLE_TASK, branch_example};
pub use publish::{Published, PullDraft, Unpublished};
pub use publish_hooks::{HookMark, HookRun, HookState, HookStop, PublishHook};
pub use pull_fixes::{FIX_LIMITS, FIXES_PER_HOUR, PullFix, PullFixes, times};
pub use pulls::{Check, CheckOutcome, Pull, PullState};
pub use put_away::{DoneWhy, TaskDone, follow_put_away};
pub use queue::QueuedMessage;
pub use remote_access::{
    ASK_EVERY, REMOTE_PORT, RemoteServing, RemoteStatus, TAILSCALE_APP, TAILSCALE_TIMEOUT,
    TailscaleState, in_tailnet, remote_bind_addresses, remote_views_port, tailscale_address,
};
pub use returned::{MAX_PER_RESULT, MAX_RETURNED_MB, Returned};
pub use reviewers::{Reviewer, ReviewerList};
pub use reviews::{
    CheckCounts, ConversationItem, DiffSide, FileViewed, LineComment, PullCommit, PullListKind,
    PullUnderReview, REVIEWS_LISTED, ReviewFile, ReviewList, ReviewListEntry, ReviewSent,
    ReviewThread, ReviewToSend, ReviewWork, ThreadComment, Verdict,
};
pub use rewind::{RewindCheck, RewindDone};
pub use roles::{ROLES, Role};
pub use schedules::{
    NewSchedule, PausedKind, RunKind, Schedule, ScheduleRule, ScheduleTarget, Scheduled,
    SessionSetup, TargetParts, TaskSetup, Weekday, follow_schedules,
};
pub use search::SearchHit;
pub use secrets::ApiKeyInfo;
use secrets::{MemorySecrets, SecretStore};
use sessions::Live;
pub use sessions::{
    EVENT_BUFFER, Session, SessionEvent, SessionHistory, SessionOptions, SessionSettings,
    SessionStatus,
};
pub use settings::{
    AndroidDisplay, BrowserDisplay, BrowserSites, Layout, LimitWarnings, LocalNetwork, MathShown,
    NotifyLevel, Palette, RoleDefault, Settings, Style, Theme, ToolCalls, UpdateMode,
};
pub use setups::{SettingUp, SetupEnd, SetupLog, SetupProgress, SetupStep, SetupStop};
pub use side::{SideAnswer, SideTurn};
pub use skills::Skill;
pub use snapshots::Snapshot;
pub use stacks::StackState;
pub use start_options::{Running, Start, TaskChoice};
pub use starting::{FirstSession, SetupGoing, TaskStarted};
pub use statusline::StatusItem;
use store::Store;
pub use store::{Project, SetupStatus, Task};
pub use stylesheet::{MAX_STYLESHEET_BYTES, Stylesheet};
pub use tasks::{BranchChoices, NewTaskOptions, RemoveOptions};
pub use templates::Template;
pub use termconfig::{Cursor, TerminalColour, TerminalColours, TerminalConfig, terminal_schema};
use terminal::Terminals;
pub use terminal::{TerminalOpened, TerminalOutput};
pub use toolserver::{
    SERVER_NAME, SESSION_ENV, SHOW_BROWSER, SHOW_HTML, TOOL_SERVER_ARG, serve_tools,
};
pub use trackers::{
    JiraSite, SignInStart, TrackerAnswer, TrackerCalls, TrackerFailed, TrackerSignIn,
};
pub use usage::{ProcessUsage, SessionUsage, Usage, WorktreeUsage};
pub use usage_copy::UsageAsk;
pub use versions::{FileVersion, VersionSide};
use views::ViewStore;
pub use views::{
    DocumentPolicy, NO_CONNECTIONS, PageFound, VIEW_CHECK, VIEW_POLICY, ViewAnswer, ViewRule,
};
pub use watches::{
    LOOK_EVERY, MAX_PER_HOUR, NewWatch, PER_HOUR, Watch, WatchFor, WatchRun, Watched, WatchedKind,
    follow_watches,
};

/// The entry point: one value per data directory, shared by everything a front end does.
#[derive(Debug)]
pub struct Core {
    paths: Paths,
    store: Arc<Mutex<Store>>,
    /// The agents sessions can run on. Behind a lock, since setting one up changes them.
    agents: RwLock<Agents>,
    /// Where programs such as agents and their installers are looked for.
    tool_dirs: agent_setup::ToolDirs,
    live: Arc<Live>,
    /// What asks Claude Code which models it offers an account, if anything does.
    namer: Option<Arc<dyn Namer>>,
    /// Whether new tasks and sessions are named by their agents, where the user's settings allow
    /// it. Naming starts something outside this process that nobody asked for by hand, so it is
    /// off until `open` says so, as the keychain and the trackers are. It is for titles alone: what
    /// the user asks for, such as a commit message, is written whatever this says.
    names_sessions: bool,
    /// Where API keys are kept.
    secrets: Box<dyn SecretStore>,
    /// The sessions' terminals.
    terminals: Arc<Terminals>,
    /// The Claude Code the sessions opened in a terminal, on a screen it has only there, and
    /// the interactive helpers' (`helpers.rs`).
    claude_terminals: Arc<Terminals>,
    /// The interactive helpers this process runs, and how each one's work stands.
    helpers: helpers::Helpers,
    /// The changes to Swarmed's configuration that agents asked for and the user has not
    /// answered yet.
    proposals: configure::Proposals,
    /// HTML the agents wrote, waiting to be shown.
    views: ViewStore,
    /// The apps MCP servers attached to tool calls that are being shown (`apps.rs`).
    apps: apps::AppStore,
    /// The executable that serves Swarmed's own tools to agents, if a front end named one.
    tool_server: Option<PathBuf>,
    session_tools: Mutex<Option<peers::Served>>,
    /// Where the git of the agents this process runs asks for the repositories' hooks
    /// (`git_hooks.rs`).
    git_hooks: Mutex<Option<peers::Served>>,
    /// Whether this process goes on after a turn it runs has ended, as the window does.
    stays: bool,
    /// The lock that says this was the first Swarmed to arrive on its data, once it has it.
    house: Mutex<Option<std::fs::File>>,
    /// The lock that says to others on the same data that this Swarmed has a window, once it has it
    /// (`presence.rs`).
    window_held: Mutex<Option<std::fs::File>>,
    /// The names of tasks being created, by project id, from when each name is chosen until
    /// its task is written down, so that tasks created at once never pick the same name.
    names_claimed: Mutex<std::collections::HashSet<(i64, String)>>,
    /// The tasks' `setup` hooks this process runs now, so that one can be stopped on purpose.
    setups: Arc<setups::Setups>,
    /// The tasks' `commit` and `push` hooks this process runs, and each task's last one
    /// (`publish_hooks.rs`).
    publish_hooks: Arc<publish_hooks::PublishHooks>,
    /// What this core knows of other Swarmed processes on the same data.
    elsewhere: elsewhere::Elsewhere,
    /// How the pull requests of tasks are followed (`following.rs`).
    following: following::Following,
    /// What GitHub said each repository allows for merging (`merging.rs`).
    merging: merging::Merging,
    /// The tasks' browsers this process is connected to (`browser.rs`).
    browsers: Arc<browser::Browsers>,
    /// The tasks' devices this process started, and their starts under way (`devices.rs`).
    devices: devices::Devices,
    /// Whether this run leaves the user's stylesheet out, whatever the settings say
    /// (`stylesheet.rs`).
    stylesheet_left_out: std::sync::atomic::AtomicBool,
    /// The built-in repolore's page, while this Swarmed runs it (`builtin_mcp.rs`).
    repolore_page: Mutex<builtin_mcp::PageSlot>,
    /// The clean-up this process runs, or the last one it ran (`cleanup.rs`).
    cleaning: Mutex<Option<CleanupRun>>,
    /// The side questions this process waits on an answer to (`side.rs`).
    side_questions: side::SideQuestions,
    /// What the window dictates with, and the run going (`dictation.rs`).
    dictation: dictation::Dictation,
    /// Swarmed's sign-ins to issue trackers, and how they are called (`trackers.rs`).
    trackers: trackers::Trackers,
    /// Whether the remote access server listens, and why it could not, as it last said
    /// (`remote_access.rs`).
    remote_server: remote_access::RemoteServer,
    /// The look after the agents' programs and models under way, if any (`agent_upkeep.rs`).
    upkeep: agent_upkeep::Upkeep,
    /// What keeps this Mac awake, while anything does (`keep_awake.rs`).
    keep_awake: keep_awake::KeepAwake,
    /// How it stands with the notices for each phone while its app is closed or locked
    /// (`phone_push.rs`).
    phone_push: phone_push::Phones,
    /// What says whether somebody uses this Mac, for the same (`phone_push/at_mac.rs`).
    at_mac: phone_push::AtMac,
    /// How long the parts of pairing a phone app last (`phone_pairing.rs`).
    phone_pairing_times: PhonePairingTimes,
    /// The pairing of a phone app that a window has open (`phone_settings.rs`).
    phone_pairing_watched: Mutex<Option<phone_settings::Watched>>,
    /// How many of them windows have started so far (`phone_settings.rs`).
    phone_pairing_starts: std::sync::atomic::AtomicU64,
}

/// The store is only ever locked for one short query, never across an `.await`. A panic while
/// it was held cannot leave SQLite half-written, so a poisoned lock is still usable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Core {
    /// Opens the data directory, creating the database on first use. Sessions run on the
    /// installed Claude Code CLI, or on an ACP agent listed in `agents.toml`.
    pub fn open(paths: Paths) -> Result<Self> {
        let agents = Agents::load(&paths.agents_config(), &paths.opencode_config_dir)?;
        let mut core = Self::with_agents(paths, agents)?;
        core.set_namer(Arc::new(ClaudeNamer::default()));
        core.set_names_sessions();
        core.secrets = secrets::platform_store();
        core.trackers = trackers::Trackers::new(secrets::keychain(), &core.paths.data_dir);
        Ok(core)
    }

    /// Like [`Core::open`], with `backend` standing in for Claude Code and no other agents.
    pub fn with_backend(paths: Paths, backend: Arc<dyn AgentBackend>) -> Result<Self> {
        Self::with_agents(paths, Agents::only_claude(backend))
    }

    fn with_agents(paths: Paths, agents: Agents) -> Result<Self> {
        let store = Store::open(&paths.db_file())?;
        // No keychain until `open` says there is one: signed out of every tracker.
        let trackers = trackers::Trackers::new(None, &paths.data_dir);
        Ok(Self {
            paths,
            store: Arc::new(Mutex::new(store)),
            agents: RwLock::new(agents),
            tool_dirs: agent_setup::ToolDirs::default(),
            live: Arc::default(),
            namer: None,
            names_sessions: false,
            // Nothing outside this process until `open` says where keys really live.
            secrets: Box::new(MemorySecrets::default()),
            terminals: Arc::default(),
            claude_terminals: Arc::default(),
            helpers: helpers::Helpers::default(),
            proposals: configure::Proposals::default(),
            views: ViewStore::default(),
            apps: apps::AppStore::default(),
            tool_server: None,
            session_tools: Mutex::default(),
            git_hooks: Mutex::default(),
            stays: false,
            house: Mutex::new(None),
            window_held: Mutex::new(None),
            names_claimed: Mutex::default(),
            setups: Arc::default(),
            publish_hooks: Arc::default(),
            elsewhere: elsewhere::Elsewhere::default(),
            following: following::Following::default(),
            merging: merging::Merging::default(),
            browsers: Arc::default(),
            devices: devices::Devices::default(),
            stylesheet_left_out: std::sync::atomic::AtomicBool::new(false),
            repolore_page: Mutex::default(),
            cleaning: Mutex::default(),
            side_questions: side::SideQuestions::default(),
            dictation: dictation::Dictation::default(),
            trackers,
            remote_server: remote_access::RemoteServer::default(),
            upkeep: agent_upkeep::Upkeep::default(),
            keep_awake: keep_awake::KeepAwake::default(),
            phone_push: phone_push::Phones::default(),
            at_mac: phone_push::AtMac::default(),
            phone_pairing_times: PhonePairingTimes::default(),
            phone_pairing_watched: Mutex::default(),
            phone_pairing_starts: std::sync::atomic::AtomicU64::new(0),
        })
    }

    /// Gives every agent Swarmed's own tools, served by `executable` when it is started with
    /// [`TOOL_SERVER_ARG`]. A front end passes its own executable, which answers to that
    /// argument by calling [`serve_tools`].
    pub fn set_tool_server(&mut self, executable: PathBuf) {
        self.tool_server = Some(executable);
    }

    /// Says that this process goes on after a turn it runs has ended, as the app and
    /// `swarmed serve` do and another command does not. Only then may a session start a task
    /// (`start_task`): its setup and its agent run in the process that answers the call, and
    /// would end with a command. Only then does it take the house once that is free
    /// (`presence.rs`), and ask the user about a site an agent's browser goes to
    /// (`browser/hold.rs`), the app in its window and `swarmed serve` in its paired browsers.
    pub fn set_stays(&mut self) {
        self.stays = true;
    }

    /// Looks for agents and their installers in `dirs` only, instead of on the `PATH`.
    pub fn set_tool_dirs(&mut self, dirs: Vec<PathBuf>) {
        self.tool_dirs = agent_setup::ToolDirs::Chosen(dirs);
    }

    /// The agents as they are now. A panic while the lock was held cannot leave them half
    /// changed, so a poisoned lock is still usable.
    fn agents_now(&self) -> RwLockReadGuard<'_, Agents> {
        self.agents.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn agents_mut(&mut self) -> &mut Agents {
        self.agents
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Has `namer` asked which models Claude Code offers an account (`claude_models.rs`).
    pub fn set_namer(&mut self, namer: Arc<dyn Namer>) {
        self.namer = Some(namer);
    }

    /// Lets new tasks and sessions be named by the agents they run on, where the user's settings
    /// allow it (`naming.rs`).
    pub fn set_names_sessions(&mut self) {
        self.names_sessions = true;
    }

    /// Adds an agent that runs on `backend`, replacing one with the same id.
    pub fn add_agent(&mut self, info: AgentInfo, backend: Arc<dyn AgentBackend>) {
        self.agents_mut().insert(info, backend);
    }

    /// The agents a session can be started on, the default one first. An agent that is
    /// configured but whose program is not on this machine is left out until it is installed.
    /// Claude Code's models are those kept for each account (`claude_models.rs`).
    #[must_use]
    pub fn agents(&self) -> Vec<AgentInfo> {
        let mut agents = self.agents_now().available(&self.tool_dirs);
        if let Some(claude) = agents.iter_mut().find(|agent| agent.id == CLAUDE) {
            self.with_claude_models(claude);
        }
        agents
    }

    /// The locations this core reads and writes.
    #[must_use]
    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    fn store(&self) -> MutexGuard<'_, Store> {
        lock(&self.store)
    }

    /// Registers the git repository containing `path` and writes a starter config for it.
    /// Without `name`, the repository's directory name is used.
    pub async fn project_add(&self, path: &Path, name: Option<&str>) -> Result<Project> {
        let repo = git::repo_root(path).await?;
        let name = name.map_or_else(|| paths::name_from_path(&repo), str::to_string);
        paths::validate_project_name(&name)?;
        if self.store().project_by_name(&name)?.is_some() {
            return Err(Error::ProjectExists(name));
        }
        ProjectConfig::write_template_if_missing(&self.paths.project_config(&name))?;
        self.store().project_insert(&name, &repo)
    }

    /// All registered projects, by name.
    pub fn projects(&self) -> Result<Vec<Project>> {
        self.store().projects()
    }

    /// The project called `name`.
    pub fn project(&self, name: &str) -> Result<Project> {
        self.store()
            .project_by_name(name)?
            .ok_or_else(|| Error::ProjectNotFound(name.to_string()))
    }

    /// The project's local config, or the defaults if it has no config file.
    pub fn project_config(&self, project: &str) -> Result<ProjectConfig> {
        ProjectConfig::load(&self.paths.project_config(project))
    }
}
