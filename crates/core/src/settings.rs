//! Settings that apply to every project on this machine.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::agent::{Effort, Supervision};
use crate::agents::DEFAULT_AGENT;
use crate::browser::MAX_IDLE_MINUTES;
use crate::devices::{DEVICE_LIMITS, DEVICES_AT_ONCE};
use crate::error::{Error, Result};
use crate::lenient::{self, Problems};
use crate::notices::NoticeKind;
use crate::peers::{MAX_SPAWNED, WORKER_LIMITS};
use crate::phone_relays::{self, LeftOut};
use crate::pull_fixes::{FIX_LIMITS, FIXES_PER_HOUR};
use crate::put_away::MAX_DAYS;
use crate::remote_access::REMOTE_PORT;
use crate::statusline::StatusItem;
use crate::whole_file;

/// The user's own preferences, one TOML file in the data directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
// Unknown keys are read past and named (`lenient`), never refused: see `Settings::read`.
#[serde(default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a yes or no of the user's own, apart from the others, as the file has it"
)]
pub struct Settings {
    /// The command that opens a folder in the user's code editor, such as `code` or `zed`.
    pub editor: String,
    /// The terminal application a task's worktree is opened in from the task panel, by its
    /// name: `Terminal`, `iTerm`, `Ghostty`.
    pub terminal_app: String,
    /// Whether a new session is given a short title by a model once its first message is sent.
    /// Without it, the title stays the start of that message.
    pub auto_title: bool,
    /// The model each agent thinks of names on, for tasks and sessions that run on it, by the
    /// agent's id (`naming.rs`). An agent without an entry names on its default model.
    ///
    /// Not reachable through `configure`, nor the command line: it decides what naming costs.
    /// Left out of what is written while there are none.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub naming_models: BTreeMap<String, String>,
    /// The model each agent answers side questions on (`/btw`, `side.rs`), by the agent's id.
    /// An agent without an entry answers on the session's own model.
    ///
    /// Not reachable through `configure`, nor the command line: it decides what side questions
    /// cost. Left out of what is written while there are none.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub side_models: BTreeMap<String, String>,
    /// The agent that writes guided readings of pull requests, by its id (`guides.rs`).
    ///
    /// Not reachable through `configure`, nor the command line: it decides what guides cost.
    pub guide_agent: String,
    /// The model guides are written on, by the name `guide_agent` offers it under; empty for
    /// the agent's own default. Not reachable through `configure`, as `guide_agent`.
    pub guide_model: String,
    /// Whether the app is dark, light, or whatever the system is.
    pub theme: Theme,
    /// Which set of colours the app is drawn in, in dark and in light alike.
    pub palette: Palette,
    /// Which icons and words the app uses, whatever its colours.
    pub style: Style,
    /// How large and how far apart the app draws things, whatever its colours.
    pub layout: Layout,
    /// The size of the app's text, in percent of what its layout starts from.
    pub text_scale: u16,
    /// Whether the window applies the user's own stylesheet, `style.css`, after its own: the
    /// text they last saved or accepted (`stylesheet.rs`). Not reachable through `configure`.
    pub user_stylesheet: bool,
    /// How much a new session's agent may do without asking, unless chosen otherwise.
    pub default_supervision: Supervision,
    /// How many open sessions may work for one session, within [`WORKER_LIMITS`].
    ///
    /// Beyond it its agent starts no more, beside it or in a task. One out of range in the
    /// file is read as the default, [`MAX_SPAWNED`], and said. Not reachable through
    /// `configure`: an agent must not raise its own ceiling.
    pub max_workers: usize,
    /// The model and effort a session made with a role starts on, by the role's name, where
    /// nothing else was chosen for it, and the supervision a role that changes no files starts
    /// it in (`RoleDefault`).
    ///
    /// Whoever makes the session, the user or an agent: a model or effort chosen for it wins,
    /// and one the session's agent does not offer is passed over. Read entry by entry, so one
    /// that cannot be read costs only itself; one for a role this version does not know is
    /// kept and not applied, and so is a supervision a role cannot be set to start in. Not
    /// reachable through `configure`, nor the command line: it decides what agents cost and
    /// what they do unasked. Left out of what is written while there are none.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub role_defaults: BTreeMap<String, RoleDefault>,
    /// Whether an architect decides in the user's place what the sessions that work for it
    /// ask (`deciding.rs`): it approves their plans, allows their steps, answers their
    /// questions, and lands their work. On unless turned off. Not reachable through
    /// `configure`, nor the command line: it decides what agents do unasked.
    pub architect_decides: bool,
    /// Whether the system shows a notification when a session needs the user, finishes or
    /// fails while they look elsewhere. Off, none is shown, whatever `notify` says, as an older
    /// Swarmed on the same data reads it.
    pub notifications: bool,
    /// How each kind of notice tells the user, by the kind's key (`NoticeKind::key`): with a
    /// sound, quietly or not at all. A kind left out is told with a sound, so nothing changes
    /// until the user chooses.
    ///
    /// Read entry by entry: one that cannot be read costs only itself and is written back as it
    /// was, and one for a kind this version does not know is kept, and not applied. A level is
    /// kept as chosen, `sound` included, so that a value this version cannot read is never
    /// taken for one the user cleared. Left out of what is written while there are none.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub notify: BTreeMap<String, NotifyLevel>,
    /// The sound of a notice told with a sound: `default` (or blank) for the system's default,
    /// `none` for no sound, or a sound's name, such as `Glass` (`notify_sounds`). One that is
    /// not on this Mac plays the default.
    pub notify_sound: String,
    /// Whether the message boxes offer voice input: a microphone button and a key held to talk,
    /// which put what the user says into the box as text (`dictation.rs`). Recognised on the
    /// Mac only. Not reachable through `configure`: no agent turns the microphone on.
    pub voice_input: bool,
    /// The language voice input listens for, as a BCP-47 id such as `en-US`, or empty for the
    /// system's. One with no model on the Mac is refused, never sent to a server. Not reachable
    /// through `configure`, as `voice_input`.
    pub voice_language: String,
    /// Whether agents are told they may answer with small HTML views, and those are shown.
    pub html_views: bool,
    /// Whether Claude Code sessions are started with Claude Code's `Artifact` tools on, which
    /// read, comment on and publish claude.ai artifacts by their link (`agent/claude.rs`). A
    /// `CLAUDE_CODE_ARTIFACT` in the environment Swarmed was started from wins over it. Not
    /// reachable through `configure`: it widens what an agent may do.
    pub claude_artifacts: bool,
    /// How the agents' tool calls show in a conversation.
    pub tool_calls: ToolCalls,
    /// Whether the Changes tab marks each line the whole task's diff adds with who wrote it: a
    /// turn of one of its sessions, or outside any turn (`checkpoints/authors.rs`). Off unless
    /// chosen: the marks take room beside every diff. Not reachable through `configure`, as the
    /// branch prefix: it is switched where it is used, in the Changes tab.
    pub line_authors: bool,
    /// Whether a conversation draws a line where each turn that showed something ends. A turn
    /// that failed or was stopped keeps its line either way.
    pub turn_end_lines: bool,
    /// Whether the Swarmed that keeps house shows an icon in the menu bar, with the Dock's
    /// count beside it, whose menu lists what waits for the user and what runs, session titles
    /// included, for anyone who sees the screen (`inbox.rs`). On macOS. Off unless chosen; done
    /// at once through `configure`, since it only shows elsewhere what the window shows.
    pub menu_bar_icon: bool,
    /// Which formulas in what agents write are drawn as math.
    pub math: MathShown,
    /// Which levels of the account's usage the notice at the top of the window says.
    pub limit_warnings: LimitWarnings,
    /// Whether a Claude Code session that a usage limit stopped goes on by itself when the
    /// limit resets, without being asked to each time: a message is sent to it then.
    pub continue_after_limit: bool,
    /// Whether a Claude Code session that a usage limit stopped goes on at once in a new
    /// session on another account of its agent's, one not known to be at a limit
    /// (`switching.rs`): a fork of it, which is sent a message as a continuation is, the first
    /// left as it is and the rest of the work paid by another subscription. With
    /// `continue_after_limit` too, switching comes first. Not reachable through `configure`,
    /// not even as a proposal: it starts agents by itself, on whichever subscription is free.
    pub switch_account_after_limit: bool,
    /// Whether the Swarmed that keeps house sends what happens on a task's pull request into
    /// the task's session by itself (`pull_fixes.rs`): failed checks with their logs and
    /// summaries, a conflict with the base, and reviews and comments from people with write
    /// access and from GitHub Apps, GitHub's text marked as data. Off unless chosen. Not
    /// reachable through `configure`, not even as a proposal: it sends messages by itself.
    pub fix_pull_requests: bool,
    /// How many times in an hour that may send into one task, within [`FIX_LIMITS`]; past it,
    /// sending pauses for the task until the user resumes it. With `push_pull_request_fixes` on,
    /// how many times in a row without a message of the user's too, however slow; that pause
    /// ends with such a message as well. One out of range in the file is read as the default,
    /// [`FIXES_PER_HOUR`], and said. Not reachable through `configure`: it caps what sending by
    /// itself can make agents spend.
    pub fix_pull_requests_per_hour: u32,
    /// Whether an agent asked to fix what holds a task's pull request back is asked to commit
    /// the fix and push it to the pull request's branch too, in what is sent by itself
    /// (`fix_pull_requests`) and in what the user sends (`Core::task_pull_failure`); off, both
    /// ask it to push nothing. Only for an open pull request known not to be from a fork
    /// (`pull_fixes::push_asked`). It gives no permission: whether `git push` is asked about
    /// stays with the session's supervision. Off unless chosen. Not reachable through
    /// `configure`, not even as a proposal: it has agents publish.
    pub push_pull_request_fixes: bool,
    /// The built-in pieces of the status line under the message box, in order.
    pub status_items: Vec<StatusItem>,
    /// A command whose first line of output replaces the built-in pieces. Empty for none.
    pub status_command: String,
    /// Rules of the user's own that every agent is given with its instructions, whatever the
    /// agent or model: plain text, such as "keep answers short". Empty for none.
    pub rules: String,
    /// How Swarmed gets its new versions.
    pub updates: UpdateMode,
    /// Whether Swarmed updates the agents' own programs it can update, and reads again which models
    /// they offer, by itself, once a day (`agent_upkeep.rs`). On unless turned off.
    ///
    /// Not reachable through `configure`: it runs programs.
    pub agent_updates: bool,
    /// What a new task's branch starts with, joined to the task's name by one `/`, in every
    /// repository whose `branch_pattern` is the default. Kept without slashes at its ends; empty
    /// for the user's login.
    pub branch_prefix: String,
    /// Whether a task whose pull request merged is put away by itself, `put_away_merged_days`
    /// after the merge, unless work goes on in it then (`put_away.rs`).
    pub put_away_merged: bool,
    /// How many days after its pull request merged a task is put away, from 0 to 365.
    pub put_away_merged_days: u32,
    /// Whether a task none of whose sessions recorded anything for `put_away_idle_days` is put
    /// away by itself. A terminal or a running stack does not count.
    pub put_away_idle: bool,
    /// How many days without anything in its sessions put a task away, from 1 to 365.
    pub put_away_idle_days: u32,
    /// Whether putting a task away also closes its sessions. Without it they stay open, with
    /// their agents stopped.
    pub put_away_closes_sessions: bool,
    /// How many days after it was put away a task is removed, as a forced Remove… does; 0
    /// never, up to 365 (`put_away.rs`).
    pub put_away_remove_days: u32,
    /// The program a task's browser runs, such as Chrome Canary's. Empty to use the first of
    /// Google Chrome, Chromium, Microsoft Edge and Brave that is installed.
    pub browser_program: String,
    /// How many minutes a task's browser may sit unused before it is stopped, up to a day; 0
    /// to leave it running until its task is put away or Swarmed quits.
    pub browser_idle_minutes: u32,
    /// Where a task's browser is shown: drawn in the pane, or as a Chrome window of its own.
    pub browser_display: BrowserDisplay,
    /// Whether agents open any site in a task's browser, or are held at a site on no list
    /// until the user answers (`browser/sites.rs`). Not reachable through `configure`, not
    /// even as a proposal: an agent must not widen where it may go.
    pub browser_sites: BrowserSites,
    /// Whether a site on the local network that is on no list is asked about, as any other
    /// is, or allowed, while `browser_sites` asks. Not reachable through `configure`, not even
    /// as a proposal, as `browser_sites`.
    pub browser_local_network: LocalNetwork,
    /// The kind of iOS Simulator a task's own is made as, by its device type's identifier, such
    /// as `com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro`; empty for no iOS device
    /// (`devices.rs`). A task's simulator stays what it was made as. Proposed through
    /// `configure`, never made at once (`configure/devices.rs`): it decides what boots on the
    /// user's machine, and what every agent of a task is given.
    pub ios_device_type: String,
    /// The iOS runtime a task's simulator is made on, by its identifier; empty for the newest
    /// one installed. Proposed through `configure`, as `ios_device_type`.
    pub ios_runtime: String,
    /// The Android virtual device a task's own is copied from, by the name the emulator lists
    /// it under (`emulator -list-avds`); empty for no Android device. Proposed through
    /// `configure`, as `ios_device_type`.
    pub android_avd: String,
    /// The folder of the Android SDK whose emulator and `adb` run the tasks' devices; empty to
    /// find it: `ANDROID_HOME` or `ANDROID_SDK_ROOT` of the environment Swarmed was started
    /// with (an app opened from the Finder has none of the shell's variables), then where
    /// Android Studio puts it. Not reachable through `configure`: it names programs Swarmed
    /// runs, as `browser_program`.
    pub android_sdk: String,
    /// Whether a task's emulator starts from the snapshot it saved as it last closed (quick
    /// boot), or boots afresh each time (`devices/android.rs`). Off, the default: a start
    /// takes 11 to 15 seconds, what the task installed and wrote survives even a crash or a
    /// killed emulator, and a task's device takes about 1.4 GB of disk. On: a start takes 3 to
    /// 4 seconds, each task's device keeps a snapshot of about 4 GB more (about 5.3 GB in
    /// all), and after a crash or a kill everything written since it last closed cleanly is
    /// lost, since loading the snapshot puts its disk back as it was then. A start with it off
    /// deletes the snapshot the task's device saved while it was on, so that it is never
    /// loaded later over what was written since. Not reachable through `configure`: it trades
    /// the user's disk, and what a crash loses.
    pub android_quick_boot: bool,
    /// Where a task's Android emulator is shown: drawn in the Device pane, run without a
    /// window of its own (the default), or in the emulator's own window, as before the pane.
    /// A change applies at the emulator's next start, which is then a cold boot even with
    /// `android_quick_boot` on: a snapshot saved without a window failed to load with one.
    /// Either way agents reach the device through `adb` and `ANDROID_SERIAL`; only the pane's
    /// emulator has a gRPC, which asks for a token (`devices/android.rs`). Not reachable through
    /// `configure`: it decides where the user watches, and costs a cold boot.
    pub android_display: AndroidDisplay,
    /// How many tasks' devices may run at once, within [`DEVICE_LIMITS`]: a booted device takes
    /// gigabytes of memory. Past it a device is not started, and the user is told why. One out
    /// of range in the file is read as the default, [`DEVICES_AT_ONCE`], and said. Not
    /// reachable through `configure`: an agent must not raise its own ceiling.
    pub max_devices: usize,
    /// How many minutes a task's device may sit unused before it is stopped, up to a day; 0 to
    /// leave it running until its task is put away or Swarmed quits. Not reachable through
    /// `configure`: an agent must not keep devices of gigabytes running longer.
    pub device_idle_minutes: u32,
    /// The hour, 0 to 23, a snooze until tomorrow morning or next Monday wakes a session at
    /// (`snooze.rs`). Not reachable through `configure`.
    pub snooze_morning_hour: u8,
    /// The hour, 0 to 23, a snooze until this evening wakes a session at. Not reachable
    /// through `configure`.
    pub snooze_evening_hour: u8,
    /// Whether the Swarmed that keeps house keeps the Mac from going to sleep by itself for as long
    /// as it runs, on battery too (`keep_awake.rs`). On macOS. Off unless chosen: it uses power day
    /// and night. Not reachable through `configure`: an agent must not empty the user's battery.
    pub keep_awake: bool,
    /// Whether it does so only while something works, and for an hour after (`keep_awake.rs`). A
    /// key of its own, since `keep_awake` is a yes or no to every Swarmed that reads the file. With
    /// both on, `keep_awake` is the one that counts. Off unless chosen, and not reachable through
    /// `configure` either.
    pub keep_awake_while_working: bool,
    /// Whether a browser on another device can reach Swarmed, once paired (#714,
    /// `remote_access.rs`): on loopback and the Mac's Tailscale address, served by the Swarmed
    /// that keeps house. A paired device reads every conversation and answers permission
    /// requests. Off by default. Not reachable through `configure`, not even as a proposal: it
    /// widens what can reach the machine.
    pub remote_access: bool,
    /// The port remote access listens on, [`REMOTE_PORT`] unless the user chose another. One
    /// of 0 in the file is read as the default, and said. Not reachable through `configure`,
    /// as `remote_access` is not.
    pub remote_port: u16,
    /// Whether paired browsers also reach what is a shell or a screen of this machine (#714),
    /// while `remote_access` is on too: the session's terminal, Claude Code opened in a
    /// terminal, Claude Code's screens, interactive helpers' terminals, the task's browser and
    /// the task's Android emulator in the Device pane. A paired device then types into a shell
    /// as the user, and a stolen token is that shell. Off by default. Only the user turns it on,
    /// in Settings → Remote access or with `remote_shell = true` in `settings.toml`; `swarmed
    /// serve` has no flag for it. Not reachable through `configure`, not even as a proposal, as
    /// `remote_access` is not.
    pub remote_shell: bool,
    /// Whether the phone app can reach Swarmed, once paired, while `remote_access` is on too
    /// (`phone_app.rs`): through a relay on the internet or directly, for which Swarmed connects
    /// out and listens on every interface. Off by default. Not reachable through `configure`,
    /// not even as a proposal, as `remote_access` is not.
    ///
    /// Left out of what is written while it is off: the app is not released, so the file names
    /// it only for whoever turned it on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub remote_phone: bool,
    /// Whether a Mac on its power adapter is kept from going to sleep by itself while a phone app
    /// is paired and may reach it (`keep_awake.rs`): it counts only while `remote_access` and
    /// `remote_phone` are on too. Off by default. Not reachable through `configure`, not even as a
    /// proposal, as they are not.
    ///
    /// Left out of what is written while it is off, as `remote_phone` is.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub remote_keep_awake: bool,
    /// Whether a paired phone is told by Google's push service that sessions wait, also while its
    /// app is closed or locked (`phone_push.rs`): it counts only while `remote_access` and
    /// `remote_phone` are on too. Off by default. Turned off again, what the phones registered is
    /// kept, and nothing is sent. Not reachable through `configure`, not even as a proposal, as they
    /// are not.
    ///
    /// Left out of what is written while it is off, as `remote_phone` is.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub remote_push: bool,
    /// Whether a phone is told so also while the user is at this Mac, where the notices wait
    /// otherwise until they have left: it counts only while `remote_push` and what that needs are
    /// on. Off by default. Not reachable through `configure`, not even as a proposal, as
    /// `remote_push` is not.
    ///
    /// Left out of what is written while it is off, as `remote_phone` is.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub remote_push_always: bool,
    /// The addresses of the relays the phone app finds this Mac at, in place of the default ones
    /// (`phone_relays.rs`). Empty means those. Kept as the user wrote them, also those that cannot
    /// be used, which are said and left out by [`Core::phone_relays`](crate::Core::phone_relays).
    /// Changed in the file alone. Not reachable through `configure`, not even as a proposal: it
    /// says where phones look for this Mac.
    ///
    /// Read entry by entry, and left out of what is written while there are none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub remote_relays: Vec<String>,
}

/// The last hour of a day, as the snooze hours take it.
const LAST_HOUR: u8 = 23;

/// The longest the user's rules may be, in bytes: they travel with every session's
/// instructions.
pub(crate) const MAX_RULES_BYTES: usize = 20_000;

/// The colours the app is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Dark or light, following the system.
    #[default]
    System,
    /// Always dark.
    Dark,
    /// Always light.
    Light,
}

/// A set of colours for the app's surfaces, text and links. Each has a dark and a light form;
/// the colours that carry meaning are the same in all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Palette {
    /// Blue-grey, the one Swarmed started with.
    Dusk,
    /// Grey without a tint.
    Graphite,
    /// Green-grey.
    Forest,
    /// Purple-grey.
    Plum,
    /// Warm brown-grey.
    Ember,
    /// Violet under magenta, like the inside of a hive. What a new installation starts in.
    #[default]
    Swarm,
}

/// The icons and words the app uses for sessions and what they are doing. Apart from the
/// palette, so either goes with any colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// Dots and the plain words: idle, working, unread.
    Plain,
    /// Sessions as eggs and larvae, named after a swarm: dormant, mutating, hatched.
    Swarm,
    /// The swarm's icons and words, and its names for the tree as well: a colony for a
    /// repository, burrowed for closed. What a new installation starts in.
    #[default]
    Colony,
}

/// How large and how far apart the app draws things. Apart from the palette and the style,
/// so it goes with any of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    /// Dense, with small text: the most sessions in view. What Swarmed started with.
    #[default]
    Classic,
    /// For easier reading: larger text, taller rows, larger buttons and stronger contrast.
    Senior,
    /// The user's own, as their layout file describes it.
    Custom,
}

/// How the agents' tool calls show in a conversation. Permission requests, questions, plans and
/// views show whatever this says: they need the user or show them something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCalls {
    /// Each call on a line of its own.
    All,
    /// Calls that follow each other folded into one line, which counts them and names the
    /// last one used.
    #[default]
    Folded,
    /// None, with a larger sign that the agent works for as long as it does.
    Hidden,
}

/// Which formulas in what agents write are drawn as math.
///
/// The window draws them with `KaTeX`. Code is never read for them, and the user's own messages
/// are not Markdown, so they show as typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MathShown {
    /// None: formulas show as they were written.
    Off,
    /// `$$…$$`, `\(…\)`, `\[…\]` and fenced `math` blocks. A single `$` stays a dollar sign,
    /// so replies about prices and shell variables (`$5 and $10`, `$HOME`) stay text.
    #[default]
    Standard,
    /// Those, and `$…$` where it reads as math: no space after the first `$` or before the
    /// second, and no digit after it.
    WithSingleDollars,
}

/// Which levels of the account's usage the notice at the top of the window says.
///
/// The levels are 50%, 75% and 90% of a window used, a limit reached with extra usage paying
/// for the work, and a limit reached with nothing paying, so that requests are refused. The
/// conversation says only a turn a limit refused, and the usage coins show the same whatever
/// this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitWarnings {
    /// Every level, from 50% of a window used.
    #[default]
    Frequent,
    /// From 90% of a window used: 90%, billed and stopped.
    Rare,
    /// Only a limit that stops requests.
    None,
}

/// How one kind of notice tells the user (`notices.rs`). Whatever it is, `notifications` off
/// tells none, and a muted repository's notices are not told (`muting.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotifyLevel {
    /// A notification with the chosen sound (`Settings::notify_sound`).
    #[default]
    Sound,
    /// A notification in the notification centre, with no sound and no lit screen: the
    /// system's passive level.
    Quiet,
    /// None.
    Off,
}

/// Where a task's browser is shown. Either way it is the same Chrome, on the task's profile,
/// and agents' browser tools act in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserDisplay {
    /// Chrome runs without a window, and the Browser pane draws pictures of its page.
    #[default]
    Pane,
    /// Chrome runs with a window of its own, drawn by Chrome itself; the pane lists its tabs
    /// and brings its window forward.
    Window,
}

/// Where a task's Android emulator is shown. Either way it is the same emulator, on the task's
/// own AVD, and agents reach it through `adb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AndroidDisplay {
    /// The emulator runs without a window (`-no-window`), and the Device pane draws its screen
    /// and sends it the user's taps and keys, over the emulator's gRPC, which only this start
    /// has, guarded by a token.
    #[default]
    Pane,
    /// The emulator runs in a window of its own, drawn and driven by the emulator itself, with
    /// no gRPC: started as before the pane.
    Window,
}

/// Where agents may go in a task's browser (`browser/sites.rs`). The task's own addresses,
/// `localhost` and its stack's, are always open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserSites {
    /// Anywhere: no navigation is held, and the lists are kept but not used.
    #[default]
    Open,
    /// A site on no list is held until the user answers in the session's conversation: the
    /// first visit waits for them, a page that redirects may ask more than once, and the
    /// agent's work waits until they answer. A site refused on a list fails at once.
    Ask,
}

/// What a site on the local network that is on no list does while `browser_sites` asks: a
/// private or link-local address, a name under `.local`, `.lan`, `.internal` or `.home.arpa`,
/// or a name of one label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalNetwork {
    /// It is asked about as any other site is, in a card that says it is on the local network.
    #[default]
    Ask,
    /// It opens without asking, unless a list refuses it.
    Allow,
}

/// How Swarmed gets its new versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateMode {
    /// It looks by itself, at launch and every few hours, downloads what it finds, and
    /// installs that when it quits.
    #[default]
    Automatic,
    /// It looks only when asked to, in the About view.
    WhenAsked,
}

/// What a role's sessions start on unless something else is chosen for them.
///
/// A model or effort left out is the agent's own, or the starting agent's for a session an
/// agent starts, and a supervision left out is the role's own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoleDefault {
    /// A model by the name its agent offers it under, such as `fable`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// How hard the model thinks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
    /// The supervision its sessions start in, plan mode or Auto, for a role that changes no
    /// files (the architect, the planner and the reviewer). Auto counts only on an agent that
    /// judges each action in it, as Claude Code does: on any other the session starts in plan mode
    /// (`roles::holds`). Another supervision, or one for a role that changes files, is kept and not
    /// applied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supervision: Option<Supervision>,
}

/// The key the role defaults are kept under, a table of their own.
const ROLE_DEFAULTS: &str = "role_defaults";

/// The key the naming models are kept under, a table of their own.
const NAMING_MODELS: &str = "naming_models";

/// The key the side question models are kept under, a table of their own.
const SIDE_MODELS: &str = "side_models";

/// The key each kind of notice's level is kept under, a table of its own.
const NOTIFY: &str = "notify";

/// The key of [`Settings::remote_phone`], which is written only while it is on.
const REMOTE_PHONE: &str = "remote_phone";

/// The key of [`Settings::remote_keep_awake`], which is written only while it is on.
const REMOTE_KEEP_AWAKE: &str = "remote_keep_awake";

/// The key of [`Settings::remote_push`], which is written only while it is on.
const REMOTE_PUSH: &str = "remote_push";

/// The key of [`Settings::remote_push_always`], which is written only while it is on.
const REMOTE_PUSH_ALWAYS: &str = "remote_push_always";

/// The key of [`Settings::remote_relays`], which is written only while there are some.
const REMOTE_RELAYS: &str = "remote_relays";

/// The sound `notify_sound` names when the user chose none in particular: the system's.
pub(crate) const DEFAULT_SOUND: &str = "default";

/// The sound `notify_sound` names for no sound at all.
pub(crate) const NO_SOUND: &str = "none";

/// The smallest and largest text the app can be set to, in percent.
const TEXT_SCALE_RANGE: (u16, u16) = (80, 150);

impl Default for Settings {
    /// Visual Studio Code.
    fn default() -> Self {
        Self {
            editor: "code".to_string(),
            terminal_app: "Terminal".to_string(),
            auto_title: true,
            naming_models: BTreeMap::new(),
            side_models: BTreeMap::new(),
            guide_agent: DEFAULT_AGENT.to_string(),
            guide_model: "sonnet".to_string(),
            theme: Theme::System,
            palette: Palette::Swarm,
            style: Style::Colony,
            layout: Layout::Classic,
            text_scale: 100,
            user_stylesheet: false,
            default_supervision: Supervision::Auto,
            max_workers: MAX_SPAWNED,
            role_defaults: BTreeMap::new(),
            architect_decides: true,
            notifications: true,
            notify: BTreeMap::new(),
            notify_sound: DEFAULT_SOUND.to_string(),
            voice_input: true,
            voice_language: String::new(),
            html_views: true,
            claude_artifacts: true,
            tool_calls: ToolCalls::Folded,
            line_authors: false,
            turn_end_lines: true,
            menu_bar_icon: false,
            math: MathShown::Standard,
            limit_warnings: LimitWarnings::Frequent,
            continue_after_limit: false,
            switch_account_after_limit: false,
            fix_pull_requests: false,
            fix_pull_requests_per_hour: FIXES_PER_HOUR,
            push_pull_request_fixes: false,
            status_items: StatusItem::defaults(),
            status_command: String::new(),
            rules: String::new(),
            updates: UpdateMode::Automatic,
            agent_updates: true,
            branch_prefix: String::new(),
            put_away_merged: false,
            put_away_merged_days: 1,
            put_away_idle: false,
            put_away_idle_days: 14,
            put_away_closes_sessions: false,
            put_away_remove_days: 0,
            browser_program: String::new(),
            browser_idle_minutes: 30,
            browser_display: BrowserDisplay::Pane,
            browser_sites: BrowserSites::Open,
            browser_local_network: LocalNetwork::Ask,
            ios_device_type: String::new(),
            ios_runtime: String::new(),
            android_avd: String::new(),
            android_sdk: String::new(),
            android_quick_boot: false,
            android_display: AndroidDisplay::Pane,
            max_devices: DEVICES_AT_ONCE,
            device_idle_minutes: 30,
            snooze_morning_hour: 9,
            snooze_evening_hour: 18,
            keep_awake: false,
            keep_awake_while_working: false,
            remote_access: false,
            remote_port: REMOTE_PORT,
            remote_shell: false,
            remote_phone: false,
            remote_keep_awake: false,
            remote_push: false,
            remote_push_always: false,
            remote_relays: Vec::new(),
        }
    }
}

impl Settings {
    /// Loads the settings, or returns the defaults if the file does not exist. What cannot be
    /// understood costs only itself (`read`): only a file that cannot be read is an error.
    pub(crate) fn load(path: &Path) -> Result<Self> {
        Ok(Self::read(path)?.0)
    }

    /// Reads the settings key by key, with what could not be understood, said for the user. A
    /// key this version does not know is left out (a newer Swarmed may have written it), a value
    /// it cannot take leaves that setting at its default, and a file that is not TOML at all
    /// gives the defaults. One key must not stop the app, and none goes unsaid.
    pub(crate) fn read(path: &Path) -> Result<(Self, Problems)> {
        let Some(text) = lenient::read_if_there(path)? else {
            return Ok((Self::default(), Vec::new()));
        };
        match text.parse::<toml::Table>() {
            Ok(table) => Ok(Self::from_table(table)),
            Err(error) => {
                let meanwhile = format!(
                    "Every setting is at its default until it is fixed, and saving the settings \
                     keeps a copy of it as `{}`.",
                    lenient::unreadable_name(path)
                );
                Ok((
                    Self::default(),
                    vec![lenient::not_toml(&text, &error, &meanwhile)],
                ))
            }
        }
    }

    /// The settings a table read from the file holds, key by key, with what could not be
    /// understood ([`Settings::read`]).
    fn from_table(mut table: toml::Table) -> (Self, Problems) {
        // Entry by entry: one role's, one agent's or one kind of notice's that cannot be read
        // must not cost the others.
        let roles = table.remove(ROLE_DEFAULTS);
        let naming = table.remove(NAMING_MODELS);
        let side = table.remove(SIDE_MODELS);
        let notify = table.remove(NOTIFY);
        let relays = table.remove(REMOTE_RELAYS);
        let (mut settings, mut problems) = lenient::fields::<Self>(table);
        problems.extend(settings.workers_at_default_if_out_of_range());
        problems.extend(settings.fixes_at_default_if_out_of_range());
        problems.extend(settings.devices_at_default_if_out_of_range());
        problems.extend(settings.remote_port_at_default_if_none());
        if let Some(roles) = roles {
            let (read, said) = role_defaults_read(roles);
            settings.role_defaults = read;
            problems.extend(said);
        }
        if let Some(naming) = naming {
            let (read, said) = models_read(naming, NAMING_MODELS);
            settings.naming_models = read;
            problems.extend(said);
        }
        if let Some(side) = side {
            let (read, said) = models_read(side, SIDE_MODELS);
            settings.side_models = read;
            problems.extend(said);
        }
        if let Some(notify) = notify {
            let (read, said) = notify_read(notify);
            settings.notify = read;
            problems.extend(said);
        }
        if let Some(relays) = relays {
            let (read, said) = relays_read(&relays);
            settings.remote_relays = read;
            problems.extend(said);
        }
        (settings.within_limits(), problems)
    }

    /// How notices of `kind` tell the user: as chosen, or with a sound if nothing is.
    #[must_use]
    pub fn notify_level(&self, kind: NoticeKind) -> NotifyLevel {
        self.notify.get(kind.key()).copied().unwrap_or_default()
    }

    /// Puts `max_workers` back at its default if it is out of range, and says so. Not brought
    /// to the nearest end of the range, as the sizes are: the user wrote a ceiling by hand that
    /// this version does not take, and the default is the one the app chose for them.
    fn workers_at_default_if_out_of_range(&mut self) -> Option<String> {
        if WORKER_LIMITS.contains(&self.max_workers) {
            return None;
        }
        let written = std::mem::replace(&mut self.max_workers, MAX_SPAWNED);
        Some(format!(
            "`max_workers` is {written}, but it takes {} to {}, so it is at its default, \
             {MAX_SPAWNED}.",
            WORKER_LIMITS.start(),
            WORKER_LIMITS.end()
        ))
    }

    /// Puts `fix_pull_requests_per_hour` back at its default if it is out of range, and says
    /// so, as [`Settings::workers_at_default_if_out_of_range`] does: it is a cap the user wrote
    /// by hand.
    fn fixes_at_default_if_out_of_range(&mut self) -> Option<String> {
        if FIX_LIMITS.contains(&self.fix_pull_requests_per_hour) {
            return None;
        }
        let written = std::mem::replace(&mut self.fix_pull_requests_per_hour, FIXES_PER_HOUR);
        Some(format!(
            "`fix_pull_requests_per_hour` is {written}, but it takes {} to {}, so it is at its \
             default, {FIXES_PER_HOUR}.",
            FIX_LIMITS.start(),
            FIX_LIMITS.end()
        ))
    }

    /// Puts `max_devices` back at its default if it is out of range, and says so, as
    /// [`Settings::workers_at_default_if_out_of_range`] does: it is a ceiling the user wrote by
    /// hand.
    fn devices_at_default_if_out_of_range(&mut self) -> Option<String> {
        if DEVICE_LIMITS.contains(&self.max_devices) {
            return None;
        }
        let written = std::mem::replace(&mut self.max_devices, DEVICES_AT_ONCE);
        Some(format!(
            "`max_devices` is {written}, but it takes {} to {}, so it is at its default, \
             {DEVICES_AT_ONCE}.",
            DEVICE_LIMITS.start(),
            DEVICE_LIMITS.end()
        ))
    }

    /// Puts `remote_port` back at its default if it is 0, and says so: listening on port 0 is
    /// listening wherever the system puts it, which no device could find.
    fn remote_port_at_default_if_none(&mut self) -> Option<String> {
        if self.remote_port != 0 {
            return None;
        }
        self.remote_port = REMOTE_PORT;
        Some(format!(
            "`remote_port` is 0, but it takes 1 to 65535, so it is at its default, {REMOTE_PORT}."
        ))
    }

    /// The settings with every value brought into the range the app can show, and the branch
    /// prefix into the form it is kept in.
    fn within_limits(mut self) -> Self {
        let (smallest, largest) = TEXT_SCALE_RANGE;
        self.text_scale = self.text_scale.clamp(smallest, largest);
        self.put_away_merged_days = self.put_away_merged_days.min(MAX_DAYS);
        self.put_away_idle_days = self.put_away_idle_days.clamp(1, MAX_DAYS);
        self.put_away_remove_days = self.put_away_remove_days.min(MAX_DAYS);
        self.browser_idle_minutes = self.browser_idle_minutes.min(MAX_IDLE_MINUTES);
        self.device_idle_minutes = self.device_idle_minutes.min(MAX_IDLE_MINUTES);
        for picked in [
            &mut self.ios_device_type,
            &mut self.ios_runtime,
            &mut self.android_avd,
            &mut self.android_sdk,
        ] {
            *picked = picked.trim().to_string();
        }
        self.snooze_morning_hour = self.snooze_morning_hour.min(LAST_HOUR);
        self.snooze_evening_hour = self.snooze_evening_hour.min(LAST_HOUR);
        if self.remote_port == 0 {
            self.remote_port = REMOTE_PORT;
        }
        self.branch_prefix = crate::prefix::trimmed(&self.branch_prefix).to_string();
        self.voice_language = self.voice_language.trim().to_string();
        chosen_only(&mut self.role_defaults);
        // A blank agent is the default one; a blank model is the agent's own.
        self.guide_agent = match self.guide_agent.trim() {
            "" => DEFAULT_AGENT.to_string(),
            agent => agent.to_string(),
        };
        self.guide_model = self.guide_model.trim().to_string();
        models_chosen_only(&mut self.naming_models);
        models_chosen_only(&mut self.side_models);
        // A blank sound is the system's own.
        self.notify_sound = match self.notify_sound.trim() {
            "" => DEFAULT_SOUND.to_string(),
            sound => sound.to_string(),
        };
        self
    }

    /// The role defaults that differ from those `kept` has, as they would be saved: what the
    /// user chose now, to be checked before it is kept. One kept already is not checked again,
    /// so that one an agent's list has since dropped, or a newer Swarmed's role, never stops
    /// every other setting from being saved.
    pub(crate) fn role_defaults_new(&self, kept: &Self) -> Vec<(String, RoleDefault)> {
        let now = self.clone().within_limits().role_defaults;
        let kept = &kept.role_defaults;
        now.into_iter()
            .filter(|(role, chosen)| kept.get(role) != Some(chosen))
            .collect()
    }

    /// Writes the settings. Keys this version does not know, which a newer Swarmed may have
    /// written, are written back as they were, so this one does not erase that one's choices,
    /// and so are those inside a role's default ([`roles_written`]), the levels of notices
    /// it could not read ([`notify_written`]) and the relays as they were ([`relays_written`]).
    /// A file that is not TOML is kept beside it first: what the user wrote there is not lost to
    /// the defaults that stood in for it.
    ///
    /// Refused, with nothing written, for rules longer than [`MAX_RULES_BYTES`], for a
    /// `max_workers` out of [`WORKER_LIMITS`], for a `fix_pull_requests_per_hour` out of
    /// [`FIX_LIMITS`] and for a `max_devices` out of [`DEVICE_LIMITS`].
    pub(crate) fn save(&self, path: &Path) -> Result<()> {
        if self.rules.len() > MAX_RULES_BYTES {
            return Err(Error::RulesTooLong(MAX_RULES_BYTES));
        }
        if !WORKER_LIMITS.contains(&self.max_workers) {
            return Err(Error::WorkersOutOfRange(self.max_workers));
        }
        if !FIX_LIMITS.contains(&self.fix_pull_requests_per_hour) {
            return Err(Error::FixesPerHourOutOfRange(
                self.fix_pull_requests_per_hour,
            ));
        }
        if !DEVICE_LIMITS.contains(&self.max_devices) {
            return Err(Error::DevicesOutOfRange(self.max_devices));
        }
        let mut settings = self.clone().within_limits();
        let roles = std::mem::take(&mut settings.role_defaults);
        let naming = std::mem::take(&mut settings.naming_models);
        let side = std::mem::take(&mut settings.side_models);
        let notify = std::mem::take(&mut settings.notify);
        let relays = std::mem::take(&mut settings.remote_relays);
        let mut text = toml::to_string(&settings).map_err(|e| invalid(path, &e))?;
        // Every plain value before the first table, which would take in whatever follows it:
        // the settings' own, then the relays and the unknown ones, then the naming and side
        // question models', the role defaults' and the notices' tables, then the unknown tables.
        let kept = kept(path)?;
        let relays = relays_written(relays, kept.relays);
        let (tables, values): (toml::Table, toml::Table) = kept
            .unknown
            .into_iter()
            .chain(relays.map(|relays| (REMOTE_RELAYS.to_string(), relays)))
            .partition(|(_, value)| tabular(value));
        let mut parts = vec![values];
        let models = [(NAMING_MODELS, naming), (SIDE_MODELS, side)];
        for (key, models) in models.into_iter().filter(|(_, models)| !models.is_empty()) {
            let models = toml::Value::try_from(models).map_err(|e| invalid(path, &e))?;
            parts.push(toml::Table::from_iter([(key.to_string(), models)]));
        }
        let roles = roles_written(&roles, kept.roles).map_err(|e| invalid(path, &e))?;
        let notify = notify_written(&notify, kept.notify).map_err(|e| invalid(path, &e))?;
        let written = [(ROLE_DEFAULTS, roles), (NOTIFY, notify)];
        for (key, table) in written.into_iter().filter(|(_, table)| !table.is_empty()) {
            let table = toml::Value::Table(table);
            parts.push(toml::Table::from_iter([(key.to_string(), table)]));
        }
        parts.push(tables);
        for part in parts.iter().filter(|part| !part.is_empty()) {
            text.push_str(&toml::to_string(part).map_err(|e| invalid(path, &e))?);
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Whole, or whoever reads meanwhile takes it for everything at its default, the way in for
        // phones among them (`phone_app.rs`).
        whole_file::write(path, &text)?;
        Ok(())
    }
}

/// Whether `value` is written as a table of its own: a table, or a list of tables.
fn tabular(value: &toml::Value) -> bool {
    match value {
        toml::Value::Table(_) => true,
        toml::Value::Array(items) => !items.is_empty() && items.iter().all(toml::Value::is_table),
        _ => false,
    }
}

/// The role defaults in `value`, entry by entry, with what could not be understood, said for
/// the user: an entry that cannot be read is left out, and one for a role there is not is kept,
/// and not applied, as is a supervision a role cannot be set to start in
/// ([`supervision_problem`]).
fn role_defaults_read(value: toml::Value) -> (BTreeMap<String, RoleDefault>, Problems) {
    let toml::Value::Table(table) = value else {
        let said = format!("`{ROLE_DEFAULTS}` is not a table of roles, so it is at its default.");
        return (BTreeMap::new(), vec![said]);
    };
    let (read, mut problems) = lenient::entries_at::<RoleDefault>(table, ROLE_DEFAULTS);
    let unknown = read
        .keys()
        .filter(|role| crate::roles::find(role).is_none());
    problems.extend(unknown.map(|role| {
        format!(
            "`{ROLE_DEFAULTS}.{role}` is for a role this version of Swarmed does not know, \
             perhaps one a newer version has: it is kept, and not applied."
        )
    }));
    let supervisions = read
        .iter()
        .filter_map(|(role, chosen)| supervision_problem(role, chosen));
    problems.extend(supervisions);
    (read, problems)
}

/// What is wrong with the supervision `chosen` names for the role called `role`, said for the
/// user: one no role is set to start in, or one for a role that changes files, which holds
/// none. Either is kept, and not applied (`roles::holds`).
fn supervision_problem(role: &str, chosen: &RoleDefault) -> Option<String> {
    let supervision = chosen.supervision?;
    let at = format!("`{ROLE_DEFAULTS}.{role}.supervision`");
    if !crate::roles::STARTS_IN.contains(&supervision) {
        return Some(format!(
            "{at} is `{}`, but a role is set to start only in `plan` or `auto`: it is kept, and \
             not applied.",
            supervision.as_str()
        ));
    }
    let holds_none = crate::roles::find(role).is_some_and(|role| role.supervision.is_none());
    holds_none.then(|| {
        format!(
            "{at} is for a role that changes files, whose sessions start as chosen for them: it \
             is kept, and not applied."
        )
    })
}

/// The models by agent in `value`, kept under `key` (the naming models, the side question
/// models), entry by entry, with what could not be understood, said for the user: an agent's
/// that cannot be read is left out, and that agent goes on as if none was chosen.
fn models_read(value: toml::Value, key: &str) -> (BTreeMap<String, String>, Problems) {
    let toml::Value::Table(table) = value else {
        let said = format!("`{key}` is not a table of agents, so it is at its default.");
        return (BTreeMap::new(), vec![said]);
    };
    lenient::entries_at::<String>(table, key)
}

/// Each kind of notice's level in `value`, entry by entry, with what could not be understood,
/// said for the user: a level that cannot be read is left out, and that kind is told with a
/// sound, and one for a kind this version does not know is kept, and not applied.
fn notify_read(value: toml::Value) -> (BTreeMap<String, NotifyLevel>, Problems) {
    let toml::Value::Table(table) = value else {
        let said =
            format!("`{NOTIFY}` is not a table of kinds of notice, so it is at its default.");
        return (BTreeMap::new(), vec![said]);
    };
    let (read, mut problems) = lenient::entries_at::<NotifyLevel>(table, NOTIFY);
    let unknown = read.keys().filter(|kind| NoticeKind::find(kind).is_none());
    problems.extend(unknown.map(|kind| {
        format!(
            "`{NOTIFY}.{kind}` is for a kind of notice this version of Swarmed does not know, \
             perhaps one a newer version has: it is kept, and not applied."
        )
    }));
    (read, problems)
}

/// The levels of notices to write, from those `chosen` and the entries the file has
/// (`written`): a kind chosen now is written as chosen, `sound` included; one this version
/// could not read, which a newer Swarmed may have written, is written back as it was; and one
/// it read that is no longer chosen is left out.
fn notify_written(
    chosen: &BTreeMap<String, NotifyLevel>,
    written: toml::Table,
) -> std::result::Result<toml::Table, toml::ser::Error> {
    let (as_read, _) = lenient::entries_at::<NotifyLevel>(written.clone(), NOTIFY);
    let mut notify: toml::Table = written
        .into_iter()
        .filter(|(kind, _)| !as_read.contains_key(kind))
        .collect();
    for (kind, level) in chosen {
        notify.insert(kind.clone(), toml::Value::try_from(level)?);
    }
    Ok(notify)
}

/// The relays in `value`, entry by entry and as they are written, with which cannot be used and
/// why, said for the user. One that is no text is kept as its text in the file, by which it is
/// still one that cannot be used: a list of nothing else is not taken for none.
///
/// What is no list is kept so too, as the one entry of a list. A single address has its quotes
/// then, by which it is none: whoever wrote it meant to name relays, so the default ones must not
/// stand in, and a guess at what was meant would be told to every phone.
fn relays_read(value: &toml::Value) -> (Vec<String>, Problems) {
    let toml::Value::Array(entries) = value else {
        let said = format!(
            "`{REMOTE_RELAYS}` has to be a list of addresses, such as \
             `[\"https://relay.example\"]`. As it is, none can be used, and the default relays do \
             not stand in for them: take it out to use those."
        );
        return (vec![value.to_string()], vec![said]);
    };
    let text = |entry: &toml::Value| entry.as_str().map(String::from);
    let written: Vec<String> = entries
        .iter()
        .map(|entry| text(entry).unwrap_or_else(|| entry.to_string()))
        .collect();
    let judged = phone_relays::judged(&written);
    let mut problems: Problems = judged
        .left_out
        .into_iter()
        .map(|(at, why)| {
            let why = if entries[at].is_str() {
                why
            } else {
                LeftOut::NotText
            };
            relay_problem(at, &written[at], why)
        })
        .collect();
    if judged.usable.is_empty() && !written.is_empty() {
        problems.push(format!(
            "none of the addresses in `{REMOTE_RELAYS}` can be used, and the default relays do not \
             stand in for them: take the list out to use those."
        ));
    }
    (written, problems)
}

/// That the address `written`, the one `at` this place counted from 0, is left out, and why.
fn relay_problem(at: usize, written: &str, why: LeftOut) -> String {
    let which = at + 1;
    let shown = if phone_relays::can_be_shown(written) {
        format!(", `{written}`,")
    } else {
        String::new()
    };
    let why = why.why();
    format!("`{REMOTE_RELAYS}`: address {which}{shown} is left out, since {why}.")
}

/// The relays to write, from those `chosen` and what the file has (`written`), or none to leave the
/// key out. What the user did not change since it was read is written back as it was, what cannot
/// be used among it.
fn relays_written(chosen: Vec<String>, written: Option<toml::Value>) -> Option<toml::Value> {
    let nothing = |value: &toml::Value| value.as_array().is_some_and(Vec::is_empty);
    let unchanged = written.filter(|written| relays_read(written).0 == chosen);
    let chosen = || toml::Value::from(chosen);
    Some(unchanged.unwrap_or_else(chosen)).filter(|relays| !nothing(relays))
}

/// Trims each agent's model, and leaves out an agent whose model is blank: none is chosen.
fn models_chosen_only(models: &mut BTreeMap<String, String>) {
    models.retain(|_, model| {
        *model = model.trim().to_string();
        !model.is_empty()
    });
}

/// Trims each role's model, takes a blank one for none, and leaves out a role left with
/// neither a model, an effort nor a supervision.
fn chosen_only(roles: &mut BTreeMap<String, RoleDefault>) {
    for chosen in roles.values_mut() {
        let model = chosen.model.take().map(|model| model.trim().to_string());
        chosen.model = model.filter(|model| !model.is_empty());
    }
    roles.retain(|_, chosen| {
        chosen.model.is_some() || chosen.effort.is_some() || chosen.supervision.is_some()
    });
}

/// The role defaults to write, from those `chosen` and the entries the file has (`written`):
///
/// - a role whose default is what this version reads from the file, the user did not change:
///   its entry is written back as it was, keys this version does not know and all, and so is
///   one this version could not read or read as nothing, which a newer Swarmed may have
///   written;
/// - a role the user changed keeps the keys of its entry this version does not know, with the
///   fields it knows as chosen now;
/// - one taken out is left out, and a new one is written as chosen.
fn roles_written(
    chosen: &BTreeMap<String, RoleDefault>,
    written: toml::Table,
) -> std::result::Result<toml::Table, toml::ser::Error> {
    let (mut as_read, _) = role_defaults_read(toml::Value::Table(written.clone()));
    chosen_only(&mut as_read);
    let mut roles = toml::Table::new();
    for (role, entry) in written {
        let now = chosen.get(&role);
        if now == as_read.get(&role) {
            roles.insert(role, entry);
        } else if let Some(now) = now {
            roles.insert(role, overlaid(entry, now)?);
        }
    }
    for (role, now) in chosen {
        if !roles.contains_key(role) {
            roles.insert(role.clone(), toml::Value::try_from(now)?);
        }
    }
    Ok(roles)
}

/// The entry `entry` with the fields this version knows as `now` has them, and the keys it
/// does not know as they were. One that is not a table is replaced whole.
fn overlaid(
    entry: toml::Value,
    now: &RoleDefault,
) -> std::result::Result<toml::Value, toml::ser::Error> {
    let mut entry = match entry {
        toml::Value::Table(entry) => entry,
        _ => toml::Table::new(),
    };
    // Every field by name, so that a field added to `RoleDefault` must be added here too: one
    // left out of the list would keep the file's value under the one chosen now.
    let RoleDefault {
        model: _,
        effort: _,
        supervision: _,
    } = now;
    for known in ["model", "effort", "supervision"] {
        entry.remove(known);
    }
    if let toml::Value::Table(chosen) = toml::Value::try_from(now)? {
        entry.extend(chosen);
    }
    Ok(toml::Value::Table(entry))
}

/// The keys this version of the settings file has: every field, as it is written, and those
/// that are not written while they have their default: the role defaults, naming and side
/// question models and notices' levels, whether the phone app is on, whether the Mac is kept
/// awake for it, whether it gets notices, also while the user is at the Mac, and the relays it
/// goes by.
fn known_keys() -> Vec<String> {
    let written = toml::Value::try_from(Settings::default()).ok();
    let table = written.as_ref().and_then(toml::Value::as_table);
    let mut keys = table.map_or_else(Vec::new, |table| table.keys().cloned().collect());
    // Left out of what is written at their default, so not among the defaults'. One missing
    // here would be taken for a newer Swarmed's, and written back once it was turned off.
    let unwritten = [
        ROLE_DEFAULTS,
        NAMING_MODELS,
        SIDE_MODELS,
        NOTIFY,
        REMOTE_PHONE,
        REMOTE_KEEP_AWAKE,
        REMOTE_PUSH,
        REMOTE_PUSH_ALWAYS,
        REMOTE_RELAYS,
    ];
    keys.extend(unwritten.map(String::from));
    keys
}

/// What of the file is written back when the settings are saved ([`kept`]).
#[derive(Default)]
struct Kept {
    /// The keys this version does not know.
    unknown: toml::Table,
    /// The role defaults as the file has them, entry by entry, before anything is read.
    roles: toml::Table,
    /// The notices' levels as the file has them, entry by entry, before anything is read.
    notify: toml::Table,
    /// The relays as the file has them, whatever is there.
    relays: Option<toml::Value>,
}

/// What of the file at `path` is written back: the keys this version does not know, the role
/// defaults and the notices' levels as they are written there, if they are tables, and the relays
/// as they are. A file that is not TOML is moved aside instead (`lenient::keep_if_unreadable`),
/// before it is written over.
fn kept(path: &Path) -> Result<Kept> {
    lenient::keep_if_unreadable(path)?;
    let Some(text) = lenient::read_if_there(path)? else {
        return Ok(Kept::default());
    };
    let Ok(mut table) = text.parse::<toml::Table>() else {
        return Ok(Kept::default());
    };
    let mut table_at = |key: &str| match table.remove(key) {
        Some(toml::Value::Table(entries)) => entries,
        _ => toml::Table::new(),
    };
    let roles = table_at(ROLE_DEFAULTS);
    let notify = table_at(NOTIFY);
    let relays = table.remove(REMOTE_RELAYS);
    let known = known_keys();
    let unknown = table
        .into_iter()
        .filter(|(key, _)| !known.contains(key))
        .collect();
    Ok(Kept {
        unknown,
        roles,
        notify,
        relays,
    })
}

fn invalid(path: &Path, error: &dyn std::fmt::Display) -> Error {
    Error::Config {
        path: path.to_path_buf(),
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn naming_models_are_kept_by_agent_beside_keys_this_version_does_not_know() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        // A file from before the setting names on every agent's default.
        std::fs::write(&path, "later = 7\n").expect("writes");
        let mut settings = Settings::load(&path).expect("loads");
        assert!(settings.naming_models.is_empty());

        let chosen = [
            ("claude", " haiku "),
            ("codex", "gpt-mini"),
            ("gemini", " "),
        ];
        settings.naming_models = chosen
            .into_iter()
            .map(|(agent, model)| (agent.to_string(), model.to_string()))
            .collect();
        settings.save(&path).expect("saves");
        let read = Settings::load(&path).expect("loads").naming_models;
        // Trimmed, and a blank one is none chosen.
        let read: Vec<_> = read.iter().map(|(a, m)| (a.as_str(), m.as_str())).collect();
        assert_eq!(read, [("claude", "haiku"), ("codex", "gpt-mini")]);
        let written = std::fs::read_to_string(&path).expect("reads");
        let table: toml::Table = written.parse().expect("TOML");
        assert_eq!(table["later"].as_integer(), Some(7), "{written}");

        // One agent's that cannot be read costs only itself, and a save keeps the others.
        std::fs::write(&path, "[naming_models]\ncodex = 5\nclaude = \"haiku\"\n").expect("writes");
        let (mut settings, said) = Settings::read(&path).expect("reads");
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("`naming_models.codex`"), "{said:?}");
        settings.save(&path).expect("saves");
        let read = Settings::load(&path).expect("loads").naming_models;
        assert_eq!(read.get("claude").map(String::as_str), Some("haiku"));

        settings.naming_models.clear();
        settings.save(&path).expect("saves");
        let written = std::fs::read_to_string(&path).expect("reads");
        assert!(!written.contains("naming_models"), "{written}");
    }

    #[test]
    fn side_models_are_kept_by_agent_in_a_table_of_their_own() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        // A file from before the setting answers on every session's own model.
        std::fs::write(&path, "later = 7\n[naming_models]\nclaude = \"haiku\"\n").expect("writes");
        let mut settings = Settings::load(&path).expect("loads");
        assert!(settings.side_models.is_empty());

        settings.side_models = [
            ("claude", " sonnet "),
            ("codex", "gpt-mini"),
            ("gemini", ""),
        ]
        .into_iter()
        .map(|(agent, model)| (agent.to_string(), model.to_string()))
        .collect();
        settings.save(&path).expect("saves");
        let read = Settings::load(&path).expect("loads");
        // Trimmed, a blank one is none chosen, and the naming models stay apart.
        let side: Vec<_> = read
            .side_models
            .iter()
            .map(|(a, m)| (a.as_str(), m.as_str()))
            .collect();
        assert_eq!(side, [("claude", "sonnet"), ("codex", "gpt-mini")]);
        assert_eq!(
            read.naming_models.get("claude").map(String::as_str),
            Some("haiku")
        );
        let written = std::fs::read_to_string(&path).expect("reads");
        let table: toml::Table = written.parse().expect("TOML");
        assert_eq!(table["later"].as_integer(), Some(7), "{written}");
        assert!(table["side_models"].is_table(), "{written}");

        // One agent's that cannot be read costs only itself, and a save keeps the others.
        std::fs::write(&path, "[side_models]\ncodex = 5\nclaude = \"haiku\"\n").expect("writes");
        let (settings, said) = Settings::read(&path).expect("reads");
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("`side_models.codex`"), "{said:?}");
        settings.save(&path).expect("saves");
        let read = Settings::load(&path).expect("loads").side_models;
        assert_eq!(read.get("claude").map(String::as_str), Some("haiku"));
        // Not a table at all: at its default, and said so.
        std::fs::write(&path, "side_models = \"haiku\"\n").expect("writes");
        let (settings, said) = Settings::read(&path).expect("reads");
        assert!(settings.side_models.is_empty());
        assert!(said[0].contains("`side_models` is not a table"), "{said:?}");

        let mut settings = settings;
        settings.side_models.clear();
        settings.save(&path).expect("saves");
        let written = std::fs::read_to_string(&path).expect("reads");
        assert!(!written.contains("side_models"), "{written}");
    }

    /// Were the file emptied and then filled, whoever read in between would find every setting at its
    /// default, and whoever has it open would read on in the new text.
    #[test]
    fn a_save_leaves_the_text_before_it_whole_for_whoever_reads_it() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let on = Settings {
            remote_access: true,
            remote_phone: true,
            ..Settings::default()
        };
        on.save(&path).expect("saves");
        let text = std::fs::read_to_string(&path).expect("reads");
        let before = std::fs::File::open(&path).expect("opens");
        Settings::default().save(&path).expect("saves");
        assert_eq!(std::io::read_to_string(before).expect("reads on"), text);
        assert!(!Settings::load(&path).expect("reads").remote_access);
    }

    #[test]
    fn settings_survive_a_save_and_default_to_vs_code() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("nested").join("settings.toml");
        assert_eq!(Settings::load(&path).expect("defaults").editor, "code");

        let chosen = Settings {
            editor: "zed --new".to_string(),
            terminal_app: "Ghostty".to_string(),
            auto_title: false,
            naming_models: BTreeMap::from([("codex".to_string(), "gpt-mini".to_string())]),
            side_models: BTreeMap::from([("claude".to_string(), "haiku".to_string())]),
            guide_agent: "codex".to_string(),
            guide_model: String::new(),
            theme: Theme::Light,
            palette: Palette::Forest,
            style: Style::Plain,
            layout: Layout::Senior,
            text_scale: 110,
            user_stylesheet: true,
            default_supervision: Supervision::Ask,
            max_workers: 12,
            role_defaults: BTreeMap::from([(
                "reviewer".to_string(),
                RoleDefault {
                    model: Some("fable".to_string()),
                    effort: Some(Effort::Medium),
                    supervision: Some(Supervision::Plan),
                },
            )]),
            architect_decides: false,
            notifications: false,
            notify: BTreeMap::from([
                ("finished".to_string(), NotifyLevel::Quiet),
                ("checks_passed".to_string(), NotifyLevel::Off),
                ("needs_you".to_string(), NotifyLevel::Sound),
            ]),
            notify_sound: "Glass".to_string(),
            voice_input: false,
            voice_language: "de-DE".to_string(),
            html_views: false,
            claude_artifacts: false,
            tool_calls: ToolCalls::Hidden,
            line_authors: true,
            turn_end_lines: false,
            menu_bar_icon: true,
            math: MathShown::WithSingleDollars,
            limit_warnings: LimitWarnings::Rare,
            continue_after_limit: true,
            switch_account_after_limit: true,
            fix_pull_requests: true,
            fix_pull_requests_per_hour: 7,
            push_pull_request_fixes: true,
            status_items: vec![StatusItem::Cost],
            status_command: "~/bin/status".to_string(),
            rules: "Keep answers short.\nNo em dashes.".to_string(),
            updates: UpdateMode::WhenAsked,
            agent_updates: false,
            branch_prefix: "jd/feat".to_string(),
            put_away_merged: true,
            put_away_merged_days: 3,
            put_away_idle: true,
            put_away_idle_days: 30,
            put_away_closes_sessions: true,
            put_away_remove_days: 30,
            browser_program: "/Applications/Chromium.app/Contents/MacOS/Chromium".to_string(),
            browser_idle_minutes: 90,
            browser_display: BrowserDisplay::Window,
            browser_sites: BrowserSites::Ask,
            browser_local_network: LocalNetwork::Allow,
            ios_device_type: "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro".to_string(),
            ios_runtime: "com.apple.CoreSimulator.SimRuntime.iOS-27-0".to_string(),
            android_avd: "Pixel_9_API_36".to_string(),
            android_sdk: "/opt/android-sdk".to_string(),
            android_quick_boot: true,
            android_display: AndroidDisplay::Window,
            max_devices: 4,
            device_idle_minutes: 45,
            snooze_morning_hour: 7,
            snooze_evening_hour: 20,
            keep_awake: true,
            keep_awake_while_working: true,
            remote_access: true,
            remote_port: 24_300,
            remote_shell: true,
            remote_phone: true,
            remote_keep_awake: true,
            remote_push: true,
            remote_push_always: true,
            remote_relays: vec!["https://relay.example/".to_string()],
        };
        chosen.save(&path).expect("saves");
        assert_eq!(Settings::load(&path).expect("loads"), chosen);

        let endless = Settings {
            rules: "x".repeat(MAX_RULES_BYTES + 1),
            ..Settings::default()
        };
        assert!(matches!(endless.save(&path), Err(Error::RulesTooLong(_))));
        assert_eq!(Settings::load(&path).expect("loads"), chosen);
    }

    #[test]
    fn voice_input_is_on_in_the_systems_language_unless_chosen_otherwise() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let defaults = Settings::load(&path).expect("defaults");
        assert_eq!(
            (defaults.voice_input, defaults.voice_language.as_str()),
            (true, "")
        );
        // A value that cannot be read costs only its own key, and is said.
        let written = "voice_input = \"yes\"\nvoice_language = 7\ntheme = \"dark\"";
        std::fs::write(&path, written).expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        let read = (settings.voice_input, settings.voice_language.as_str());
        assert_eq!((read, settings.theme), ((true, ""), Theme::Dark));
        for key in ["`voice_input`", "`voice_language`"] {
            assert!(
                problems.iter().any(|said| said.contains(key)),
                "{problems:?}"
            );
        }
        // A language is kept without the spaces around it.
        std::fs::write(&path, "voice_input = false\nvoice_language = \" sv-SE \"").expect("writes");
        let chosen = Settings::load(&path).expect("loads");
        assert_eq!(
            (chosen.voice_input, chosen.voice_language.as_str()),
            (false, "sv-SE")
        );
    }

    #[test]
    fn guides_are_written_by_claude_code_on_sonnet_unless_chosen_otherwise() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let defaults = Settings::load(&path).expect("defaults");
        assert_eq!(
            (defaults.guide_agent.as_str(), defaults.guide_model.as_str()),
            ("claude", "sonnet")
        );
        // A blank agent is the default one; a blank model, the agent's own.
        std::fs::write(&path, "guide_agent = \" \"\nguide_model = \" \"").expect("writes");
        let blank = Settings::load(&path).expect("loads");
        assert_eq!(
            (blank.guide_agent.as_str(), blank.guide_model.as_str()),
            ("claude", "")
        );
        // One that cannot be read costs only itself.
        std::fs::write(&path, "guide_agent = 3\nguide_model = \"opus\"").expect("writes");
        let (read, said) = Settings::read(&path).expect("reads");
        assert_eq!(
            (read.guide_agent.as_str(), read.guide_model.as_str()),
            ("claude", "opus")
        );
        assert!(
            said.iter().any(|said| said.contains("`guide_agent`")),
            "{said:?}"
        );
    }

    #[test]
    fn text_size_stays_within_what_the_app_can_show() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        std::fs::write(&path, "text_scale = 900\ntheme = \"dark\"").expect("writes");
        let loaded = Settings::load(&path).expect("loads");
        assert_eq!((loaded.text_scale, loaded.theme), (150, Theme::Dark));
    }

    #[test]
    fn tool_calls_are_folded_unless_chosen_otherwise() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        assert_eq!(
            Settings::load(&path).expect("defaults").tool_calls,
            ToolCalls::Folded
        );
        // A file written before the setting existed, or by someone who never chose.
        std::fs::write(&path, "theme = \"dark\"").expect("writes");
        assert_eq!(
            Settings::load(&path).expect("loads").tool_calls,
            ToolCalls::Folded
        );
        std::fs::write(&path, "tool_calls = \"all\"").expect("writes");
        assert_eq!(
            Settings::load(&path).expect("loads").tool_calls,
            ToolCalls::All
        );
    }

    #[test]
    fn turn_end_lines_are_drawn_unless_turned_off() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        assert!(Settings::load(&path).expect("defaults").turn_end_lines);
        // A file written before the setting existed.
        std::fs::write(&path, "theme = \"dark\"").expect("writes");
        assert!(Settings::load(&path).expect("loads").turn_end_lines);
        std::fs::write(&path, "turn_end_lines = false").expect("writes");
        assert!(!Settings::load(&path).expect("loads").turn_end_lines);
    }

    #[test]
    fn who_wrote_each_line_is_marked_only_once_chosen() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        assert!(!Settings::load(&path).expect("defaults").line_authors);
        // A file written before the setting existed.
        std::fs::write(&path, "theme = \"dark\"").expect("writes");
        assert!(!Settings::load(&path).expect("loads").line_authors);
        std::fs::write(&path, "line_authors = true").expect("writes");
        assert!(Settings::load(&path).expect("loads").line_authors);
    }

    #[test]
    fn the_menu_bar_icon_is_off_unless_chosen() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        assert!(!Settings::load(&path).expect("defaults").menu_bar_icon);
        // A file written before the setting existed.
        std::fs::write(&path, "theme = \"dark\"").expect("writes");
        assert!(!Settings::load(&path).expect("loads").menu_bar_icon);
        std::fs::write(&path, "menu_bar_icon = true").expect("writes");
        assert!(Settings::load(&path).expect("loads").menu_bar_icon);
    }

    #[test]
    fn a_menu_bar_icon_that_cannot_be_read_costs_only_itself() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let written = "menu_bar_icon = \"yes\"\nturn_end_lines = false\n";
        std::fs::write(&path, written).expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert!(!settings.menu_bar_icon);
        assert!(!settings.turn_end_lines, "the others are read");
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("`menu_bar_icon`"), "{problems:?}");
    }

    #[test]
    fn math_is_drawn_without_single_dollars_unless_chosen_otherwise() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        assert_eq!(
            Settings::load(&path).expect("defaults").math,
            MathShown::Standard
        );
        // A file written before the setting existed.
        std::fs::write(&path, "theme = \"dark\"").expect("writes");
        assert_eq!(
            Settings::load(&path).expect("loads").math,
            MathShown::Standard
        );
        std::fs::write(&path, "math = \"with_single_dollars\"").expect("writes");
        assert_eq!(
            Settings::load(&path).expect("loads").math,
            MathShown::WithSingleDollars
        );
        // A choice a newer Swarmed may have: this one draws what it knows, and names the value.
        std::fs::write(&path, "math = \"everything\"\ntheme = \"dark\"").expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!(
            (settings.math, settings.theme),
            (MathShown::Standard, Theme::Dark)
        );
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("`math`"), "{problems:?}");
    }

    #[test]
    fn usage_warnings_are_frequent_unless_chosen_otherwise() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        // A file written before the setting existed says every warning, as Swarmed did then.
        std::fs::write(&path, "theme = \"dark\"").expect("writes");
        assert_eq!(
            Settings::load(&path).expect("loads").limit_warnings,
            LimitWarnings::Frequent
        );
        std::fs::write(&path, "limit_warnings = \"none\"").expect("writes");
        assert_eq!(
            Settings::load(&path).expect("loads").limit_warnings,
            LimitWarnings::None
        );
        // A choice a newer Swarmed may have: this one says every warning, and names the value.
        std::fs::write(&path, "limit_warnings = \"hourly\"\ntheme = \"dark\"").expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!(
            (settings.limit_warnings, settings.theme),
            (LimitWarnings::Frequent, Theme::Dark)
        );
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("`limit_warnings`"), "{problems:?}");
    }

    /// The settings file of `dir`, holding `text`.
    fn written(dir: &tempfile::TempDir, text: &str) -> std::path::PathBuf {
        let path = dir.path().join("settings.toml");
        std::fs::write(&path, text).expect("writes");
        path
    }

    /// The `[notify]` table of the file at `path`, as it is written there.
    fn notify_table(path: &Path) -> toml::Table {
        let text = std::fs::read_to_string(path).expect("reads");
        let mut table: toml::Table = text.parse().expect("TOML");
        match table.remove(NOTIFY) {
            Some(toml::Value::Table(notify)) => notify,
            other => panic!("no [notify] table but {other:?} in {text}"),
        }
    }

    #[test]
    fn every_notice_is_told_with_the_systems_sound_unless_chosen_otherwise() {
        let dir = tempfile::tempdir().expect("temp dir");
        // A file written before the settings existed tells every notice as Swarmed did then.
        let path = written(&dir, "theme = \"dark\"");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert!(problems.is_empty(), "{problems:?}");
        for kind in NoticeKind::ALL {
            assert_eq!(settings.notify_level(kind), NotifyLevel::Sound, "{kind:?}");
        }
        assert_eq!(settings.notify_sound, DEFAULT_SOUND);
        settings.save(&path).expect("saves");
        let text = std::fs::read_to_string(&path).expect("reads");
        assert!(!text.contains("[notify]"), "{text}");
        // A blank sound is the system's.
        let path = written(&dir, "notify_sound = \"  \"");
        assert_eq!(
            Settings::load(&path).expect("loads").notify_sound,
            "default"
        );
    }

    #[test]
    fn a_level_that_cannot_be_read_costs_only_itself_and_outlives_a_save() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = written(&dir, "[notify]\nfinished = \"loud\"\nfailed = \"quiet\"\n");
        let (mut settings, said) = Settings::read(&path).expect("reads");
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].contains("`notify.finished` could not be read"),
            "{said:?}"
        );
        assert_eq!(
            settings.notify_level(NoticeKind::Finished),
            NotifyLevel::Sound
        );
        assert_eq!(
            settings.notify_level(NoticeKind::Failed),
            NotifyLevel::Quiet
        );

        // Saved with another choice, the value this version cannot read is written back.
        settings
            .notify
            .insert("checks_passed".to_string(), NotifyLevel::Off);
        settings.save(&path).expect("saves");
        let notify = notify_table(&path);
        let level = |kind: &str| notify.get(kind).and_then(toml::Value::as_str);
        assert_eq!(level("finished"), Some("loud"));
        assert_eq!(level("failed"), Some("quiet"));
        assert_eq!(level("checks_passed"), Some("off"));

        // Chosen now, it is written as chosen; one read and no longer chosen is left out.
        settings
            .notify
            .insert("finished".to_string(), NotifyLevel::Quiet);
        settings.notify.remove("failed");
        settings.save(&path).expect("saves");
        let read = Settings::load(&path).expect("loads");
        assert_eq!(read.notify_level(NoticeKind::Finished), NotifyLevel::Quiet);
        assert_eq!(read.notify_level(NoticeKind::Failed), NotifyLevel::Sound);
        assert!(!notify_table(&path).contains_key("failed"));
    }

    #[test]
    fn a_level_for_a_kind_this_version_does_not_know_is_kept_and_written_back() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = written(&dir, "[notify]\nlater = \"quiet\"\nfinished = \"off\"\n");
        let (settings, said) = Settings::read(&path).expect("reads");
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].contains("`notify.later` is for a kind of notice"),
            "{said:?}"
        );
        assert!(said[0].contains("kept, and not applied"), "{said:?}");
        assert_eq!(settings.notify.get("later"), Some(&NotifyLevel::Quiet));
        assert_eq!(
            settings.notify_level(NoticeKind::Finished),
            NotifyLevel::Off
        );
        settings.save(&path).expect("saves");
        let notify = notify_table(&path);
        assert_eq!(
            notify.get("later").and_then(toml::Value::as_str),
            Some("quiet")
        );
    }

    #[test]
    fn notify_that_is_not_a_table_is_at_its_default_and_said() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = written(&dir, "notify = 3\nnotify_sound = \"Glass\"\n");
        let (settings, said) = Settings::read(&path).expect("reads");
        assert!(settings.notify.is_empty());
        assert_eq!(settings.notify_sound, "Glass", "the others are read");
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("`notify` is not a table"), "{said:?}");
    }

    #[test]
    fn the_levels_and_the_sound_survive_a_save_after_every_plain_value() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = written(&dir, "later = 7\n");
        let chosen = Settings {
            notify: [
                ("needs_you", NotifyLevel::Sound),
                ("finished", NotifyLevel::Quiet),
                ("checks_passed", NotifyLevel::Off),
            ]
            .into_iter()
            .map(|(kind, level)| (kind.to_string(), level))
            .collect(),
            notify_sound: " Submarine ".to_string(),
            ..Settings::default()
        };
        chosen.save(&path).expect("saves");
        let read = Settings::load(&path).expect("loads");
        assert_eq!(read.notify, chosen.notify);
        assert_eq!(read.notify_sound, "Submarine");
        // A level the user chose is kept as chosen, `sound` included.
        let notify = notify_table(&path);
        assert_eq!(
            notify.get("needs_you").and_then(toml::Value::as_str),
            Some("sound")
        );
        // The plain value this version does not know is still a plain value.
        let text = std::fs::read_to_string(&path).expect("reads");
        let table: toml::Table = text.parse().expect("TOML");
        assert_eq!(table["later"].as_integer(), Some(7), "{text}");
    }

    #[test]
    fn a_key_this_version_does_not_know_is_named_and_costs_nothing_else() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        // A newer Swarmed's setting, and a misspelt one: neither stops the rest.
        let written = "editor = \"zed\"\ncoming_later = \"yes\"\neditr = \"vim\"\n";
        std::fs::write(&path, written).expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!(settings.editor, "zed");
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(
            problems[0].contains("`coming_later` is not something"),
            "{problems:?}"
        );
        assert!(problems[1].contains("`editr`"), "{problems:?}");

        // Saved by this version, the newer one's keys are still there for it.
        Settings {
            auto_title: false,
            ..settings
        }
        .save(&path)
        .expect("saves");
        let saved = std::fs::read_to_string(&path).expect("reads back");
        assert!(saved.contains("coming_later = \"yes\""), "{saved}");
        let (again, _) = Settings::read(&path).expect("reads again");
        assert_eq!((again.editor.as_str(), again.auto_title), ("zed", false));
    }

    #[test]
    fn a_branch_prefix_is_kept_without_the_slashes_at_its_ends() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        // A file written before the setting existed has none: branches start with the login.
        std::fs::write(&path, "theme = \"dark\"").expect("writes");
        assert_eq!(Settings::load(&path).expect("loads").branch_prefix, "");
        // Written by hand with slashes at its ends, it is read without them.
        std::fs::write(&path, "branch_prefix = \" /jd/feat/ \"").expect("writes");
        assert_eq!(
            Settings::load(&path).expect("loads").branch_prefix,
            "jd/feat"
        );
        let typed = Settings {
            branch_prefix: "//team-a/".to_string(),
            ..Settings::default()
        };
        typed.save(&path).expect("saves");
        let saved = std::fs::read_to_string(&path).expect("reads back");
        assert!(saved.contains("branch_prefix = \"team-a\""), "{saved}");
    }

    #[test]
    fn nothing_is_put_away_by_itself_unless_turned_on_and_days_stay_in_range() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        // A file written before the settings existed.
        std::fs::write(&path, "theme = \"dark\"").expect("writes");
        let loaded = Settings::load(&path).expect("loads");
        assert!(!loaded.put_away_merged && !loaded.put_away_idle);
        assert!(!loaded.put_away_closes_sessions);
        assert_eq!(loaded.put_away_remove_days, 0);
        assert_eq!(
            (loaded.put_away_merged_days, loaded.put_away_idle_days),
            (1, 14)
        );
        let written = "put_away_merged_days = 0\nput_away_idle_days = 0\n";
        std::fs::write(&path, written).expect("writes");
        let loaded = Settings::load(&path).expect("loads");
        assert_eq!(
            (loaded.put_away_merged_days, loaded.put_away_idle_days),
            (0, 1)
        );
        std::fs::write(&path, "put_away_idle_days = 9000\n").expect("writes");
        assert_eq!(
            Settings::load(&path).expect("loads").put_away_idle_days,
            365
        );
        std::fs::write(&path, "put_away_remove_days = 9000\n").expect("writes");
        assert_eq!(
            Settings::load(&path).expect("loads").put_away_remove_days,
            365
        );
        std::fs::write(&path, "browser_idle_minutes = 100000\n").expect("writes");
        assert_eq!(
            Settings::load(&path).expect("loads").browser_idle_minutes,
            MAX_IDLE_MINUTES
        );
        std::fs::write(&path, "browser_display = \"window\"\n").expect("writes");
        let display = Settings::load(&path).expect("loads").browser_display;
        assert_eq!(display, BrowserDisplay::Window);
        // A way of showing it a newer Swarmed knows is the pane here.
        std::fs::write(&path, "browser_display = \"tab\"\n").expect("writes");
        let display = Settings::load(&path).expect("loads").browser_display;
        assert_eq!(display, BrowserDisplay::Pane);
    }

    #[test]
    fn agents_go_anywhere_until_asked_to_ask_and_a_value_unknown_costs_only_its_key() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let sites = |settings: &Settings| (settings.browser_sites, settings.browser_local_network);
        // A file written before the settings existed.
        std::fs::write(&path, "theme = \"dark\"").expect("writes");
        let loaded = Settings::load(&path).expect("loads");
        assert_eq!(sites(&loaded), (BrowserSites::Open, LocalNetwork::Ask));
        let written = "browser_sites = \"ask\"\nbrowser_local_network = \"allow\"\n";
        std::fs::write(&path, written).expect("writes");
        let loaded = Settings::load(&path).expect("loads");
        assert_eq!(sites(&loaded), (BrowserSites::Ask, LocalNetwork::Allow));
        // A value a newer Swarmed knows leaves only its own key at its default, and is named.
        let written = "browser_sites = \"refuse\"\nbrowser_local_network = \"allow\"\n\
                       theme = \"dark\"\n";
        std::fs::write(&path, written).expect("writes");
        let (loaded, problems) = Settings::read(&path).expect("reads");
        assert_eq!(sites(&loaded), (BrowserSites::Open, LocalNetwork::Allow));
        assert_eq!(loaded.theme, Theme::Dark);
        assert!(problems.iter().any(|said| said.contains("browser_sites")));
        let written = "browser_sites = \"ask\"\nbrowser_local_network = 3\n";
        std::fs::write(&path, written).expect("writes");
        let (loaded, problems) = Settings::read(&path).expect("reads");
        assert_eq!(sites(&loaded), (BrowserSites::Ask, LocalNetwork::Ask));
        assert!(
            problems
                .iter()
                .any(|said| said.contains("browser_local_network"))
        );
    }

    #[test]
    fn snoozes_wake_at_nine_and_six_unless_chosen_and_an_hour_stays_in_the_day() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let hours =
            |settings: &Settings| (settings.snooze_morning_hour, settings.snooze_evening_hour);
        // A file written before the settings existed.
        std::fs::write(&path, "theme = \"dark\"").expect("writes");
        assert_eq!(hours(&Settings::load(&path).expect("loads")), (9, 18));
        std::fs::write(&path, "snooze_morning_hour = 0\nsnooze_evening_hour = 23\n")
            .expect("writes");
        assert_eq!(hours(&Settings::load(&path).expect("loads")), (0, 23));
        std::fs::write(
            &path,
            "snooze_morning_hour = 24\nsnooze_evening_hour = 99\n",
        )
        .expect("writes");
        assert_eq!(hours(&Settings::load(&path).expect("loads")), (23, 23));
        // An hour no day has costs only itself, and is said.
        std::fs::write(
            &path,
            "snooze_morning_hour = -1\nsnooze_evening_hour = 17\n",
        )
        .expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!((hours(&settings), problems.len()), ((9, 17), 1));
        let late = Settings {
            snooze_evening_hour: 40,
            ..Settings::default()
        };
        late.save(&path).expect("saves");
        assert_eq!(hours(&Settings::load(&path).expect("loads")), (9, 23));
    }

    #[test]
    fn remote_access_is_off_on_its_own_port_and_a_port_no_device_could_find_is_the_default() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let remote = |settings: &Settings| (settings.remote_access, settings.remote_port);
        // A file written before the settings existed.
        std::fs::write(&path, "theme = \"dark\"").expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!(
            (remote(&settings), problems.len()),
            ((false, REMOTE_PORT), 0)
        );
        std::fs::write(&path, "remote_access = true\nremote_port = 8123\n").expect("writes");
        assert_eq!(remote(&Settings::load(&path).expect("loads")), (true, 8123));
        // A value it cannot take costs only itself, and is said.
        let written = "remote_access = \"yes\"\nremote_port = 70000\ntheme = \"dark\"\n";
        std::fs::write(&path, written).expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!(remote(&settings), (false, REMOTE_PORT));
        assert_eq!(settings.theme, Theme::Dark);
        assert_eq!(problems.len(), 2, "{problems:?}");
        // Port 0 is wherever the system puts it: the default, said.
        std::fs::write(&path, "remote_access = true\nremote_port = 0\n").expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!(remote(&settings), (true, REMOTE_PORT));
        assert!(problems[0].contains("`remote_port` is 0"), "{problems:?}");
        let nowhere = Settings {
            remote_port: 0,
            ..Settings::default()
        };
        nowhere.save(&path).expect("saves");
        assert_eq!(
            Settings::load(&path).expect("loads").remote_port,
            REMOTE_PORT
        );
    }

    #[test]
    fn terminals_and_the_tasks_browser_stay_on_this_machine_unless_the_user_writes_otherwise() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        assert!(!Settings::load(&path).expect("defaults").remote_shell);
        // A file written before the setting existed.
        std::fs::write(&path, "remote_access = true\n").expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!((settings.remote_shell, problems.len()), (false, 0));
        std::fs::write(&path, "remote_access = true\nremote_shell = true\n").expect("writes");
        let settings = Settings::load(&path).expect("loads");
        assert!(settings.remote_access && settings.remote_shell);
        // A value it cannot take costs only itself, and is said.
        let written = "remote_access = true\nremote_shell = \"yes\"\ntheme = \"dark\"\n";
        std::fs::write(&path, written).expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert!(settings.remote_access && !settings.remote_shell);
        assert_eq!(settings.theme, Theme::Dark);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("remote_shell"), "{problems:?}");
    }

    #[test]
    fn the_phone_app_is_named_in_the_file_only_while_it_is_on() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let named = || {
            std::fs::read_to_string(&path)
                .expect("reads")
                .contains("phone")
        };
        assert!(!Settings::load(&path).expect("defaults").remote_phone);
        Settings::default().save(&path).expect("saves");
        assert!(!named());
        let on = Settings {
            remote_phone: true,
            ..Settings::default()
        };
        on.save(&path).expect("saves");
        assert!(named());
        let (read, problems) = Settings::read(&path).expect("reads");
        assert_eq!((read, problems.len()), (on, 0));
        // Turned off, by this version as it is and by hand, it is gone from the file: not taken
        // for a newer Swarmed's setting, which would be written back as it was.
        Settings::default().save(&path).expect("saves");
        assert!(!named());
        std::fs::write(&path, "remote_phone = false\n").expect("writes");
        Settings::load(&path)
            .expect("loads")
            .save(&path)
            .expect("saves");
        assert!(!named());
        // A value it cannot take is off, and is said.
        std::fs::write(&path, "remote_phone = \"yes\"\n").expect("writes");
        let (read, problems) = Settings::read(&path).expect("reads");
        assert!(!read.remote_phone);
        assert!(problems[0].contains("remote_phone"), "{problems:?}");
    }

    #[test]
    fn keeping_the_mac_awake_while_swarmed_runs_is_off_unless_chosen() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        assert!(!Settings::load(&path).expect("defaults").keep_awake);
        std::fs::write(&path, "keep_awake = true\n").expect("writes");
        let read = Settings::load(&path).expect("loads");
        assert!(read.keep_awake);
        assert!(!read.remote_keep_awake, "the phone app's is another");
        // A value it cannot take is off, and is said.
        std::fs::write(&path, "keep_awake = \"always\"\n").expect("writes");
        let (read, problems) = Settings::read(&path).expect("reads");
        assert!(!read.keep_awake);
        assert!(problems[0].contains("`keep_awake`"), "{problems:?}");
    }

    #[test]
    fn keeping_the_mac_awake_while_there_is_work_is_off_unless_chosen_and_apart_from_the_other() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let read = |text: &str| {
            std::fs::write(&path, text).expect("writes");
            let (read, problems) = Settings::read(&path).expect("reads");
            let both = (read.keep_awake, read.keep_awake_while_working);
            (both, problems)
        };
        assert_eq!(read(""), ((false, false), vec![]));
        assert_eq!(read("keep_awake = true\n"), ((true, false), vec![]));
        let chosen = "keep_awake_while_working = true\n";
        assert_eq!(read(chosen), ((false, true), vec![]));
        let (both, problems) = read("keep_awake_while_working = \"smart\"\n");
        assert_eq!(both, (false, false));
        assert!(
            problems[0].contains("`keep_awake_while_working`"),
            "{problems:?}"
        );
    }

    #[test]
    fn keeping_the_mac_awake_for_phones_is_off_and_named_in_the_file_only_while_it_is_on() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let named = || {
            std::fs::read_to_string(&path)
                .expect("reads")
                .contains(REMOTE_KEEP_AWAKE)
        };
        assert!(!Settings::load(&path).expect("defaults").remote_keep_awake);
        // The phone app alone does not name it.
        let phone = Settings {
            remote_phone: true,
            ..Settings::default()
        };
        phone.save(&path).expect("saves");
        assert!(!named());
        let on = Settings {
            remote_keep_awake: true,
            ..phone.clone()
        };
        on.save(&path).expect("saves");
        assert!(named());
        let (read, problems) = Settings::read(&path).expect("reads");
        assert_eq!((read, problems.len()), (on, 0));
        // Turned off again, it is not taken for a newer Swarmed's setting and written back.
        phone.save(&path).expect("saves");
        assert!(!named());
        // A value it cannot take is off, and is said.
        std::fs::write(&path, "remote_keep_awake = \"always\"\n").expect("writes");
        let (read, problems) = Settings::read(&path).expect("reads");
        assert!(!read.remote_keep_awake);
        assert!(problems[0].contains("remote_keep_awake"), "{problems:?}");
    }

    #[test]
    fn notices_on_a_phone_are_off_and_named_in_the_file_only_while_they_are_on() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let named = || {
            std::fs::read_to_string(&path)
                .expect("reads")
                .contains("remote_push")
        };
        assert!(!Settings::load(&path).expect("defaults").remote_push);
        Settings::default().save(&path).expect("saves");
        assert!(!named());
        let on = Settings {
            remote_push: true,
            ..Settings::default()
        };
        on.save(&path).expect("saves");
        assert!(named());
        let (read, problems) = Settings::read(&path).expect("reads");
        assert_eq!((read, problems.len()), (on, 0));
        // Turned off again, it is not taken for a newer Swarmed's setting and written back.
        Settings::default().save(&path).expect("saves");
        assert!(!named());
        // A value it cannot take is off, and is said.
        std::fs::write(&path, "remote_push = \"on\"\n").expect("writes");
        let (read, problems) = Settings::read(&path).expect("reads");
        assert!(!read.remote_push);
        assert!(problems[0].contains("remote_push"), "{problems:?}");
    }

    #[test]
    fn notices_while_at_the_mac_are_off_and_named_in_the_file_only_while_they_are_on() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let named = || {
            let written = std::fs::read_to_string(&path).expect("reads");
            written.contains("remote_push_always")
        };
        assert!(!Settings::load(&path).expect("defaults").remote_push_always);
        // Not with the notices themselves either.
        let notices = Settings {
            remote_push: true,
            ..Settings::default()
        };
        notices.save(&path).expect("saves");
        assert!(!named());
        // On without them, it is kept until they are on too.
        let on = Settings {
            remote_push_always: true,
            ..Settings::default()
        };
        on.save(&path).expect("saves");
        assert!(named());
        let (read, problems) = Settings::read(&path).expect("reads");
        assert_eq!((read, problems.len()), (on, 0));
        // Turned off again, it is not taken for a newer Swarmed's setting and written back.
        notices.save(&path).expect("saves");
        assert!(!named());
        // A value it cannot take is off, and is said.
        std::fs::write(&path, "remote_push_always = \"yes\"\n").expect("writes");
        let (read, problems) = Settings::read(&path).expect("reads");
        assert!(!read.remote_push_always);
        assert!(problems[0].contains("remote_push_always"), "{problems:?}");
    }

    #[test]
    fn relays_are_named_in_the_file_only_while_there_are_some() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let named = || {
            std::fs::read_to_string(&path)
                .expect("reads")
                .contains("relays")
        };
        assert_eq!(
            Settings::load(&path).expect("defaults").remote_relays,
            [""; 0]
        );
        Settings::default().save(&path).expect("saves");
        assert!(!named());
        let own = Settings {
            remote_relays: vec!["https://relay.example".to_string()],
            ..Settings::default()
        };
        own.save(&path).expect("saves");
        let (read, problems) = Settings::read(&path).expect("reads");
        assert_eq!((read, problems.len()), (own, 0));
        // Taken out again, it is not taken for a newer Swarmed's setting and written back, and
        // neither is an empty list.
        Settings::default().save(&path).expect("saves");
        assert!(!named());
        std::fs::write(&path, "remote_relays = []\n").expect("writes");
        let (read, problems) = Settings::read(&path).expect("reads");
        assert_eq!((&read, problems.len()), (&Settings::default(), 0));
        read.save(&path).expect("saves");
        assert!(!named());
    }

    /// What the file at `path` has for the relays, beside a key this version does not know.
    fn relays_in(path: &Path) -> toml::Value {
        let text = std::fs::read_to_string(path).expect("reads");
        let mut table = text.parse::<toml::Table>().expect("is TOML");
        assert_eq!(table["later"].as_integer(), Some(7), "{text}");
        table.remove(REMOTE_RELAYS).expect("is there")
    }

    /// A switch pressed in Settings writes the whole file.
    #[test]
    fn saving_keeps_the_relays_as_the_user_wrote_them_also_those_that_cannot_be_used() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        for written in [
            r#"["https://Relay.Example", 7, "http://relay.example", { at = "home" }]"#,
            r#"[{ at = "home" }]"#,
            "[7]",
            r#""https://relay.example""#,
            "'https://relay.example'",
            r#""""#,
            "7",
            r#"{ first = "https://relay.example" }"#,
        ] {
            let text = format!("remote_relays = {written}\nlater = 7\n[notify]\n");
            std::fs::write(&path, text).expect("writes");
            let before = relays_in(&path);
            let mut settings = Settings::load(&path).expect("loads");
            settings.remote_access = true;
            settings.save(&path).expect("saves");
            assert_eq!(relays_in(&path), before, "{written}");
            assert!(Settings::load(&path).expect("loads").remote_access);
            // Changed, it is written as it is now.
            settings.remote_relays = vec!["https://other.example".to_string()];
            settings.save(&path).expect("saves");
            let other = toml::Value::from(vec!["https://other.example"]);
            assert_eq!(relays_in(&path), other);
        }
    }

    #[test]
    fn each_relay_that_cannot_be_used_is_said_with_why_and_its_password_is_not() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let read = |written: &str| {
            std::fs::write(&path, format!("remote_relays = {written}\n")).expect("writes");
            let (settings, problems) = Settings::read(&path).expect("reads");
            (settings.remote_relays, problems)
        };
        let (relays, problems) = read(
            r#"["http://relay.example", "https://relay.example", 7,
                "https://me:secret@relay.example"]"#,
        );
        // All of them, so that a list of which nothing can be used is not taken for none.
        assert_eq!(relays.len(), 4);
        assert_eq!(
            problems,
            [
                "`remote_relays`: address 1, `http://relay.example`, is left out, since it does \
                 not begin with `https://`.",
                "`remote_relays`: address 3, `7`, is left out, since it is no text.",
                "`remote_relays`: address 4 is left out, since it has a user name or a password \
                 in it, which every phone would be told.",
            ]
        );
        for none in ["[7]", r#"["relay.example"]"#] {
            let (relays, problems) = read(none);
            assert_eq!((relays.len(), problems.len()), (1, 2), "{problems:?}");
            assert!(problems[1].contains("the default relays do not stand in"));
        }
    }

    /// The problems reach paired devices, and agents by what the command prints.
    #[test]
    fn a_password_is_not_said_either_where_the_list_cannot_be_read_as_one() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        for written in [
            r#"remote_relays = "https://me:hunter2@relay.example""#,
            r#"remote_relays = { at = "https://me:hunter2@relay.example" }"#,
            r#"remote_relays = [["https://me:hunter2@relay.example"]]"#,
            r#"remote_relays = [{ at = "https://me:hunter2@relay.example" }]"#,
            r#"remote_relay = ["https://me:hunter2@relay.example"]"#,
            r#"remote_relays = ["https://me:hunter2@relay.example""#,
            r#"remote_relays = ["https://me:hunter2@relay.example]"#,
            "remote_relays = https://me:hunter2@relay.example",
            "remote_relays = [https://me:hunter2@relay.example]",
            r#"remote_relays "https://me:hunter2@relay.example""#,
        ] {
            std::fs::write(&path, format!("{written}\n")).expect("writes");
            let (_, problems) = Settings::read(&path).expect("reads");
            assert!(!problems.is_empty(), "{written}");
            assert!(!problems.concat().contains("hunter2"), "{problems:?}");
        }
    }

    #[test]
    fn relays_that_are_no_list_are_a_list_of_which_nothing_can_be_used() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        for written in [
            r#""https://relay.example""#,
            "'https://me:secret@relay.example'",
            "\"\"\"\nhttps://relay.example\"\"\"",
            r#""""#,
            "7",
            "true",
            "{}",
            r#"{ first = "https://relay.example" }"#,
        ] {
            std::fs::write(&path, format!("remote_relays = {written}\n")).expect("writes");
            let (settings, problems) = Settings::read(&path).expect("reads");
            assert_eq!(settings.remote_relays.len(), 1, "{written}");
            let judged = phone_relays::judged(&settings.remote_relays);
            assert_eq!(judged.usable, [""; 0], "{written}");
            assert_eq!(
                problems,
                ["`remote_relays` has to be a list of addresses, such as \
                     `[\"https://relay.example\"]`. As it is, none can be used, and the default \
                     relays do not stand in for them: take it out to use those."],
                "{written}"
            );
        }
    }

    #[test]
    fn workers_are_six_unless_chosen_and_a_number_out_of_range_is_the_default_said() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        assert_eq!(Settings::load(&path).expect("defaults").max_workers, 6);
        // A file written before the setting existed.
        std::fs::write(&path, "theme = \"dark\"").expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!((settings.max_workers, problems.len()), (MAX_SPAWNED, 0));
        for (written, read) in [(1, 1), (2, 2), (20, 20)] {
            std::fs::write(&path, format!("max_workers = {written}")).expect("writes");
            let (settings, problems) = Settings::read(&path).expect("reads");
            assert_eq!((settings.max_workers, problems), (read, vec![]));
        }
        // Written by hand out of range: the default, not the nearest end, and said.
        for written in [0, 21, 500] {
            std::fs::write(&path, format!("max_workers = {written}\ntheme = \"dark\""))
                .expect("writes");
            let (settings, problems) = Settings::read(&path).expect("reads");
            assert_eq!((settings.max_workers, settings.theme), (6, Theme::Dark));
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert!(
                problems[0].contains(&format!("`max_workers` is {written}")),
                "{problems:?}"
            );
            assert!(problems[0].contains("1 to 20"), "{problems:?}");
            assert!(problems[0].contains("at its default, 6"), "{problems:?}");
        }
        // Not a number of sessions at all.
        std::fs::write(&path, "max_workers = -3").expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!(settings.max_workers, 6);
        assert!(problems[0].contains("`max_workers`"), "{problems:?}");
    }

    #[test]
    fn devices_are_two_unless_chosen_and_a_number_out_of_range_is_the_default_said() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let defaults = Settings::load(&path).expect("defaults");
        assert_eq!(
            (defaults.max_devices, defaults.device_idle_minutes),
            (2, 30)
        );
        assert!(defaults.ios_device_type.is_empty() && defaults.android_avd.is_empty());
        for (written, read) in [(1, 1), (8, 8)] {
            std::fs::write(&path, format!("max_devices = {written}")).expect("writes");
            let (settings, problems) = Settings::read(&path).expect("reads");
            assert_eq!((settings.max_devices, problems), (read, vec![]));
        }
        for written in [0, 9, 64] {
            std::fs::write(&path, format!("max_devices = {written}\ntheme = \"dark\""))
                .expect("writes");
            let (settings, problems) = Settings::read(&path).expect("reads");
            assert_eq!((settings.max_devices, settings.theme), (2, Theme::Dark));
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert!(
                problems[0].contains(&format!("`max_devices` is {written}")),
                "{problems:?}"
            );
            assert!(problems[0].contains("1 to 8"), "{problems:?}");
            assert!(problems[0].contains("at its default, 2"), "{problems:?}");
        }
        std::fs::write(&path, "max_devices = -1").expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!(settings.max_devices, 2);
        assert!(problems[0].contains("`max_devices`"), "{problems:?}");
        std::fs::write(
            &path,
            "device_idle_minutes = 100000\nandroid_avd = \" Pixel \"\n",
        )
        .expect("writes");
        let settings = Settings::load(&path).expect("loads");
        assert_eq!(settings.device_idle_minutes, MAX_IDLE_MINUTES);
        assert_eq!(settings.android_avd, "Pixel");
    }

    #[test]
    fn an_emulator_boots_afresh_unless_quick_boot_is_chosen() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let defaults = Settings::load(&path).expect("defaults");
        assert!(
            !defaults.android_quick_boot,
            "a cold boot keeps what a crash would lose"
        );
        std::fs::write(&path, "android_quick_boot = true\n").expect("writes");
        assert!(Settings::load(&path).expect("loads").android_quick_boot);
        // A value it cannot be costs only its key.
        std::fs::write(&path, "android_quick_boot = \"yes\"\nmax_devices = 3\n").expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!(
            (settings.android_quick_boot, settings.max_devices),
            (false, 3)
        );
        assert!(
            problems
                .iter()
                .any(|said| said.contains("android_quick_boot")),
            "{problems:?}"
        );
    }

    #[test]
    fn an_emulator_is_drawn_in_the_pane_unless_a_window_is_chosen() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let defaults = Settings::load(&path).expect("defaults");
        assert_eq!(defaults.android_display, AndroidDisplay::Pane);
        std::fs::write(&path, "android_display = \"window\"\n").expect("writes");
        let display = Settings::load(&path).expect("loads").android_display;
        assert_eq!(display, AndroidDisplay::Window);
        // A way of showing it a newer Swarmed knows is the pane here, and costs only its key.
        std::fs::write(&path, "android_display = \"tab\"\nmax_devices = 3\n").expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!(
            (settings.android_display, settings.max_devices),
            (AndroidDisplay::Pane, 3)
        );
        assert!(
            problems.iter().any(|said| said.contains("android_display")),
            "{problems:?}"
        );
        let written = toml::to_string(&Settings {
            android_display: AndroidDisplay::Window,
            ..Settings::default()
        })
        .expect("writes");
        assert!(
            written.contains("android_display = \"window\""),
            "{written}"
        );
    }

    #[test]
    fn devices_out_of_range_are_not_saved() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let with = |max_devices| Settings {
            max_devices,
            ..Settings::default()
        };
        with(3).save(&path).expect("saves");
        for refused in [0, 9] {
            assert!(matches!(
                with(refused).save(&path),
                Err(Error::DevicesOutOfRange(n)) if n == refused
            ));
        }
        assert_eq!(Settings::load(&path).expect("loads").max_devices, 3);
        assert_eq!(
            Error::DevicesOutOfRange(0).to_string(),
            "how many tasks' devices may run at once is from 1 to 8, not 0"
        );
    }

    #[test]
    fn workers_out_of_range_are_not_saved() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let with = |max_workers| Settings {
            max_workers,
            ..Settings::default()
        };
        with(9).save(&path).expect("saves");
        for refused in [0, 21] {
            assert!(matches!(
                with(refused).save(&path),
                Err(Error::WorkersOutOfRange(n)) if n == refused
            ));
        }
        assert_eq!(Settings::load(&path).expect("loads").max_workers, 9);
        let said = Error::WorkersOutOfRange(0).to_string();
        assert_eq!(
            said,
            "how many open sessions may work for one session is from 1 to 20, not 0"
        );
    }

    #[test]
    fn sending_pull_requests_by_itself_is_off_three_an_hour_and_a_cap_out_of_range_is_said() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let defaults = Settings::load(&path).expect("defaults");
        let read = |settings: &Settings| {
            (
                settings.fix_pull_requests,
                settings.fix_pull_requests_per_hour,
            )
        };
        assert_eq!(read(&defaults), (false, 3));
        std::fs::write(
            &path,
            "fix_pull_requests = true\nfix_pull_requests_per_hour = 20",
        )
        .expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!((read(&settings), problems), ((true, 20), vec![]));
        // Written by hand out of range: the default, said, and the rest kept.
        for written in [0, 21] {
            let text = format!("fix_pull_requests = true\nfix_pull_requests_per_hour = {written}");
            std::fs::write(&path, text).expect("writes");
            let (settings, problems) = Settings::read(&path).expect("reads");
            assert_eq!(read(&settings), (true, 3));
            assert_eq!(problems.len(), 1, "{problems:?}");
            let said = &problems[0];
            assert!(
                said.contains(&format!("`fix_pull_requests_per_hour` is {written}")),
                "{said}"
            );
            assert!(
                said.contains("1 to 20") && said.contains("default, 3"),
                "{said}"
            );
        }
        // Saving one out of range is refused, and nothing is written.
        let with = |fix_pull_requests_per_hour| Settings {
            fix_pull_requests: true,
            fix_pull_requests_per_hour,
            ..Settings::default()
        };
        with(5).save(&path).expect("saves");
        for refused in [0, 21] {
            assert!(matches!(
                with(refused).save(&path),
                Err(Error::FixesPerHourOutOfRange(n)) if n == refused
            ));
        }
        assert_eq!(read(&Settings::load(&path).expect("loads")), (true, 5));
        assert_eq!(
            Error::FixesPerHourOutOfRange(0).to_string(),
            "how many times an hour a task's pull request news may be sent by itself is from 1 \
             to 20, not 0"
        );
    }

    fn reviewer(model: Option<&str>, effort: Option<Effort>) -> (String, RoleDefault) {
        let chosen = RoleDefault {
            model: model.map(String::from),
            effort,
            supervision: None,
        };
        ("reviewer".to_string(), chosen)
    }

    #[test]
    fn role_defaults_are_read_entry_by_entry_and_one_for_a_role_not_known_is_kept() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        assert!(
            Settings::load(&path)
                .expect("defaults")
                .role_defaults
                .is_empty()
        );
        let written = "theme = \"dark\"\n\
            [role_defaults.reviewer]\nmodel = \" fable \"\neffort = \"medium\"\n\
            [role_defaults.planner]\neffort = \"ultra\"\n\
            [role_defaults.critic]\nmodel = \"opus\"\n\
            [role_defaults.implementer]\nmodel = \"\"\nspeed = \"fast\"\n";
        std::fs::write(&path, written).expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!(settings.theme, Theme::Dark);
        let critic = RoleDefault {
            model: Some("opus".to_string()),
            ..RoleDefault::default()
        };
        // The planner's cannot be read and costs only itself; a blank model is none, and an
        // entry left with nothing is none either.
        assert_eq!(
            settings.role_defaults,
            BTreeMap::from([
                ("critic".to_string(), critic),
                reviewer(Some("fable"), Some(Effort::Medium)),
            ])
        );
        let said = problems.join("\n");
        assert!(
            said.contains("`role_defaults.planner` could not be read"),
            "{said}"
        );
        assert!(said.contains("`role_defaults.implementer.speed`"), "{said}");
        assert!(
            said.contains("`role_defaults.critic` is for a role"),
            "{said}"
        );
        assert_eq!(problems.len(), 3, "{problems:?}");

        std::fs::write(&path, "role_defaults = \"fable\"").expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert!(settings.role_defaults.is_empty());
        assert!(problems[0].contains("not a table of roles"), "{problems:?}");
    }

    #[test]
    fn role_defaults_are_written_after_every_plain_value_the_unknown_ones_included() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        // A newer Swarmed's keys: a plain one and a table.
        std::fs::write(&path, "future = 3\n[later]\nkind = \"x\"\n").expect("writes");
        let chosen = Settings {
            role_defaults: BTreeMap::from([reviewer(Some("fable"), Some(Effort::Medium))]),
            ..Settings::default()
        };
        chosen.save(&path).expect("saves");
        let text = std::fs::read_to_string(&path).expect("reads");
        let table: toml::Table = text.parse().expect("toml");
        // Each where it was, none inside another's table.
        assert_eq!(table["future"].as_integer(), Some(3), "{text}");
        assert_eq!(table["later"]["kind"].as_str(), Some("x"), "{text}");
        assert_eq!(
            table["role_defaults"]["reviewer"]["model"].as_str(),
            Some("fable"),
            "{text}"
        );
        let (read, problems) = Settings::read(&path).expect("reads");
        assert_eq!(read.role_defaults, chosen.role_defaults);
        assert_eq!(problems.len(), 2, "{problems:?}");
        // With none, nothing of them is written, and what was there is gone.
        Settings::default().save(&path).expect("saves");
        let text = std::fs::read_to_string(&path).expect("reads");
        assert!(!text.contains("role_defaults"), "{text}");
        assert!(text.contains("future = 3"), "{text}");
    }

    #[test]
    fn what_this_version_cannot_read_of_the_role_defaults_outlives_a_save() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        // A newer Swarmed's: a key inside an entry, an effort this version has not, and an
        // entry with nothing this version knows.
        let written = "[role_defaults.reviewer]\nmodel = \"fable\"\nfast = true\n\
            [role_defaults.planner]\neffort = \"ultra\"\n\
            [role_defaults.implementer]\nspeed = \"fast\"\n";
        std::fs::write(&path, written).expect("writes");
        let entry = |path: &Path, role: &str| {
            let text = std::fs::read_to_string(path).expect("reads");
            let table: toml::Table = text.parse().expect("toml");
            table[ROLE_DEFAULTS].get(role).cloned()
        };
        let as_written = |text: &str| toml::Value::Table(text.parse().expect("toml"));

        // A save of something else writes each back as it was.
        let mut settings = Settings::load(&path).expect("reads");
        assert_eq!(
            settings.role_defaults,
            BTreeMap::from([reviewer(Some("fable"), None)])
        );
        settings.editor = "zed".to_string();
        settings.save(&path).expect("saves");
        assert_eq!(
            entry(&path, "reviewer"),
            Some(as_written("model = \"fable\"\nfast = true"))
        );
        assert_eq!(
            entry(&path, "planner"),
            Some(as_written("effort = \"ultra\""))
        );
        assert_eq!(
            entry(&path, "implementer"),
            Some(as_written("speed = \"fast\""))
        );

        // A role the user changes keeps what this version does not know of it, and the others
        // stay as they were.
        let mut settings = Settings::load(&path).expect("reads");
        assert_eq!(settings.editor, "zed");
        settings.role_defaults = BTreeMap::from([reviewer(None, Some(Effort::Low))]);
        settings.save(&path).expect("saves");
        assert_eq!(
            entry(&path, "reviewer"),
            Some(as_written("fast = true\neffort = \"low\""))
        );
        assert_eq!(
            entry(&path, "planner"),
            Some(as_written("effort = \"ultra\""))
        );

        // One that could not be read gives way once the user chooses for that role, and one
        // taken out is gone.
        let mut settings = Settings::load(&path).expect("reads");
        let planner = RoleDefault {
            effort: Some(Effort::High),
            ..RoleDefault::default()
        };
        settings.role_defaults = BTreeMap::from([("planner".to_string(), planner.clone())]);
        settings.save(&path).expect("saves");
        assert_eq!(entry(&path, "reviewer"), None);
        assert_eq!(
            entry(&path, "planner"),
            Some(as_written("effort = \"high\""))
        );
        assert_eq!(
            entry(&path, "implementer"),
            Some(as_written("speed = \"fast\""))
        );
        let read = Settings::load(&path).expect("reads");
        assert_eq!(
            read.role_defaults,
            BTreeMap::from([("planner".to_string(), planner)])
        );
    }

    #[test]
    fn a_role_s_supervision_is_read_and_one_it_cannot_start_in_is_said_and_kept() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let written = "[role_defaults.reviewer]\nsupervision = \"plan\"\n\
            [role_defaults.planner]\nsupervision = \"bypass\"\n\
            [role_defaults.implementer]\nsupervision = \"auto\"\n";
        std::fs::write(&path, written).expect("writes");
        let starting = |supervision| RoleDefault {
            supervision: Some(supervision),
            ..RoleDefault::default()
        };
        // Each is read, a supervision alone too; two are said, and not applied (`roles::holds`).
        let (mut settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!(
            settings.role_defaults,
            BTreeMap::from([
                ("implementer".to_string(), starting(Supervision::Auto)),
                ("planner".to_string(), starting(Supervision::Bypass)),
                ("reviewer".to_string(), starting(Supervision::Plan)),
            ])
        );
        let said = problems.join("\n");
        assert!(
            said.contains("`role_defaults.planner.supervision` is `bypass`"),
            "{said}"
        );
        assert!(
            said.contains("`role_defaults.implementer.supervision` is for a role that changes"),
            "{said}"
        );
        assert_eq!(problems.len(), 2, "{problems:?}");

        // Saved, each is kept as it was, and the one the user changed is written as chosen.
        settings
            .role_defaults
            .insert("reviewer".to_string(), starting(Supervision::Auto));
        settings.save(&path).expect("saves");
        let text = std::fs::read_to_string(&path).expect("reads");
        let table: toml::Table = text.parse().expect("toml");
        let written = |role: &str| table[ROLE_DEFAULTS][role]["supervision"].as_str();
        assert_eq!(written("reviewer"), Some("auto"), "{text}");
        assert_eq!(written("planner"), Some("bypass"), "{text}");
        assert_eq!(written("implementer"), Some("auto"), "{text}");
        let read = Settings::load(&path).expect("reads");
        assert_eq!(read.role_defaults, settings.role_defaults);
    }

    #[test]
    fn a_role_default_that_is_not_a_table_is_kept_until_its_role_is_chosen() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        std::fs::write(&path, "[role_defaults]\nreviewer = \"fable\"\n").expect("writes");
        let mut settings = Settings::load(&path).expect("reads");
        assert!(settings.role_defaults.is_empty());
        settings.save(&path).expect("saves");
        let text = std::fs::read_to_string(&path).expect("reads");
        let table: toml::Table = text.parse().expect("toml");
        assert_eq!(
            table[ROLE_DEFAULTS]["reviewer"].as_str(),
            Some("fable"),
            "{text}"
        );
        settings.role_defaults = BTreeMap::from([reviewer(Some("opus"), None)]);
        settings.save(&path).expect("saves");
        let read = Settings::load(&path).expect("reads");
        assert_eq!(read.role_defaults, settings.role_defaults);
    }

    #[test]
    fn only_a_role_default_that_differs_from_the_one_kept_is_new() {
        let kept = Settings {
            role_defaults: BTreeMap::from([reviewer(Some("fable"), None)]),
            ..Settings::default()
        };
        let same = Settings {
            role_defaults: BTreeMap::from([reviewer(Some(" fable "), None)]),
            ..Settings::default()
        };
        assert_eq!(same.role_defaults_new(&kept), vec![]);
        let changed = Settings {
            role_defaults: BTreeMap::from([reviewer(Some("fable"), Some(Effort::Low))]),
            ..Settings::default()
        };
        assert_eq!(
            changed.role_defaults_new(&kept),
            vec![reviewer(Some("fable"), Some(Effort::Low))]
        );
        // One taken out is nothing to check; an empty one is none.
        let emptied = Settings {
            role_defaults: BTreeMap::from([reviewer(Some(" "), None)]),
            ..Settings::default()
        };
        assert_eq!(emptied.role_defaults_new(&kept), vec![]);
    }

    #[test]
    fn a_value_that_cannot_be_read_leaves_only_its_own_setting_at_its_default() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let written = "theme = \"neon\"\npalette = \"forest\"\ntext_scale = \"big\"\n";
        std::fs::write(&path, written).expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!(
            (settings.theme, settings.palette, settings.text_scale),
            (Theme::System, Palette::Forest, 100)
        );
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems.iter().any(|problem| problem.contains("`theme`")));
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("`text_scale`"))
        );
        assert!(problems[0].contains("at its default"), "{problems:?}");
    }

    #[test]
    fn a_file_that_is_not_toml_gives_the_defaults_and_is_kept_when_saved_over() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        let written = "editor = \"zed\"\nrules = \"keep it short\n";
        std::fs::write(&path, written).expect("writes");
        let (settings, problems) = Settings::read(&path).expect("reads");
        assert_eq!(settings, Settings::default());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("not TOML (line 2"), "{problems:?}");

        Settings::default().save(&path).expect("saves");
        let kept = std::fs::read_to_string(dir.path().join("settings.toml.unreadable"))
            .expect("kept aside");
        assert_eq!(kept, written);
        assert_eq!(
            Settings::read(&path).expect("reads").1,
            Vec::<String>::new()
        );
    }
}
