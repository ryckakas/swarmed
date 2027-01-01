//! Swarmed's own configuration, as an agent may change it: the `configure` tool.
//!
//! A user should be able to say "keep that as a prompt" or "add a rule" in a session and have
//! it done. What an agent can reach this way comes in three kinds.
//!
//! - **Done at once**: prompts, actions that send a prompt, what the status line shows, and
//!   the app's appearance, the menu bar's icon among it (`menu_bar_icon`), which only shows
//!   elsewhere what the window shows. The worst a mistake does there is undone in a moment.
//! - **Proposed to the user**: rules, environments, a repository's own `commit` and `push`
//!   hooks and how many may run at once (`configure/hooks.rs`), actions that run a command, the
//!   status line's script, hiding tool calls, adding or removing a schedule or a watch, where a
//!   repository's issues are read from, how notices notify: each kind's level, the sound
//!   and a repository's mute, and which iOS Simulator and Android virtual device tasks' own
//!   devices are made from (`ios_device_type`, `ios_runtime`, `android_avd`,
//!   `configure/devices.rs`); listing any of them is done at once. These outlive the
//!   session: a rule is given to every agent from then on, a command runs later, a `commit` or
//!   `push` hook runs by itself before every commit or push and holds what agents commit and
//!   push (an agent must not loosen one unseen, so its proposal, and an environment's, says
//!   what holds now and what will), a schedule starts agent work unattended later
//!   (`schedules.rs`), a watch starts it on text a stranger wrote on GitHub (`watches.rs`), an
//!   issue source chooses which of the user's sign-ins (`gh`, Linear, Atlassian) Swarmed reads
//!   with for the repository (`configure/issues.rs`), with tool calls hidden no conversation
//!   shows what its agent does, and what notifies decides what the user hears of agents' work
//!   (`configure/notifying.rs`): quietened, a request an agent is about to make goes unheard,
//!   and a device picked boots a simulator or an emulator of gigabytes on the user's machine,
//!   made in their own set of simulators, for every task an agent asks one for. An agent that
//!   read something hostile on a page or in a repository could plant any of them. So the change
//!   is only shown in the conversation, exactly as it would be made, and made when the user
//!   accepts it there, whatever the agent's own permissions are. A repository's secret is
//!   proposed too, though it holds a value (`secret.rs`): the agent asks for it by name and says
//!   why, and the user types the value into the proposal, so that it never passes through the
//!   agent's words or the conversation.
//!   Every command the repository's agents run can read it from then on, which is for the user
//!   to agree to.
//! - **Not reachable at all**: API keys, MCP servers and their secrets, Swarmed's built-in servers
//!   too (installing one, turning it on and taking its registrations out run programs), signing in,
//!   how much an agent may do without asking, and notes. An agent must not widen what it may do,
//!   and has no business with the keys it runs on. Nor the branch prefix, nor the hours a snooze
//!   wakes a session at (`snooze_morning_hour`, `snooze_evening_hour`): the user sets them once,
//!   and they are not worth a line in a description every agent is sent. Nor whether the Mac is
//!   kept awake for as long as Swarmed runs or while there is work (`keep_awake`,
//!   `keep_awake_while_working`, `keep_awake.rs`): that empties its battery, and is set once too.
//!   Nor whether the Changes tab marks who wrote each line (`line_authors`): it is switched where
//!   it is used, and is not worth that line either. Nor how
//!   many sessions may work for one (`max_workers`): it caps how many agents one session keeps
//!   running, and so what it can spend, and an agent must not raise its own ceiling. Nor the
//!   model, effort and supervision each role's sessions start on (`role_defaults`): they decide
//!   what agents cost and what they do unasked, and an agent picks the model and effort of a
//!   session it starts in its call, where the user sees it. Nor whether an architect decides in
//!   the user's
//!   place for the sessions that work for it (`architect_decides`, `deciding.rs`): who answers
//!   an agent's requests is the user's to say. Nor the accounts agents run on: adding or
//!   removing one, a repository's default, or a task's or session's (`accounts.rs`). An
//!   account decides whose subscription pays, as `role_defaults` decides what agents cost, and
//!   `start_task` takes none: a task an agent starts runs on its repository's default. Nor
//!   the model each
//!   agent names on (`naming_models`), which decides what naming costs, nor the model each agent
//!   answers side questions on (`side_models`), which decides what they cost, nor the agent and
//!   model that write guided readings of pull requests (`guide_agent`, `guide_model`), which
//!   decide what guides cost. Nor the rules that put
//!   tasks away and `put_away_remove_days`, which removes them: they stop agents and delete
//!   work by themselves (`put_away.rs`). Nor the user's own stylesheet (`stylesheet.rs`), its
//!   text or whether it is used, not even as a proposal: CSS can hide a Deny button or this
//!   very kind of proposal, and few users can tell from CSS what it would hide. Nor whether
//!   Claude Code's `Artifact` tools are on (`claude_artifacts`): they publish to claude.ai, and
//!   an agent must not widen what it may do. Nor what sends messages by itself, not even as a
//!   proposal: whether a session a usage limit stopped goes on when it resets
//!   (`continue_after_limit`, `continuation.rs`), or at once in a new session on another
//!   account, which another subscription pays for (`switch_account_after_limit`,
//!   `switching.rs`), and whether a task's pull request news is
//!   sent to its agent by itself, and how often (`fix_pull_requests`,
//!   `fix_pull_requests_per_hour`, `pull_fixes.rs`), on text anyone with write access or a
//!   GitHub App wrote. Nor whether an agent that fixes a pull request is asked to push the fix
//!   (`push_pull_request_fixes`), not even as a proposal: it has agents publish, and with
//!   sending by itself on, without the user having read what they push. Nor voice input, whether
//!   it is offered or the language it listens for (`voice_input`, `voice_language`,
//!   `dictation.rs`): no agent turns the microphone on. Nor
//!   which sites agents may open in a task's browser, not even as a proposal: whether a site
//!   on no list is asked about (`browser_sites`), whether one on the local network is
//!   (`browser_local_network`), and the lists of sites allowed and refused
//!   (`browser/sites.rs`). Allowing a site widens what an agent may do, and an agent that read
//!   a hostile page would ask for exactly that. Nor how many tasks' devices may run at once
//!   (`max_devices`) or how long an unused one is left running (`device_idle_minutes`,
//!   `devices.rs`): they cap what runs, and so what agents use of the machine, as
//!   `max_workers` caps how many agents run, and an agent must not raise its own ceiling. Nor
//!   where the Android SDK is (`android_sdk`): it names the programs Swarmed runs for the
//!   emulator, as `browser_program` names the browser, which is out of reach too. Nor whether
//!   the agents are kept up to date (`agent_updates`, `agent_upkeep.rs`): that runs their
//!   updaters, which put new programs on the machine. Nor whether
//!   a task's emulator keeps a quick-boot snapshot (`android_quick_boot`): it decides what
//!   Swarmed keeps on disk, some 4 GB a task, and whether a crash loses what a task wrote
//!   since its emulator last stopped cleanly, which is the user's call. Nor whether a task's
//!   emulator is drawn in the Device pane or runs in a window of its own (`android_display`): it
//!   decides where the user watches, and a change costs the emulator a cold boot; agents reach
//!   the device through `adb` either way. Nor remote access, not even as a proposal: whether a
//!   browser on another device can reach Swarmed (`remote_access`), the port it listens on
//!   (`remote_port`), whether it reaches terminals, Claude Code's screens, the task's browser
//!   and its emulator too (`remote_shell`), whether the phone app can reach it
//!   (`remote_phone`), whether the Mac is kept awake for that (`remote_keep_awake`,
//!   `keep_awake.rs`), whether it is told by Google's push service that sessions wait
//!   (`remote_push`, `phone_push.rs`), also while the user is at the Mac (`remote_push_always`), at
//!   which relays it finds this Mac (`remote_relays`, `phone_relays.rs`), and the devices paired with
//!   it (`pairing.rs`, `phone_app.rs`, `remote_access.rs`). They widen what can reach the machine, or
//!   what leaves it, and a paired device reads every conversation and answers permission requests,
//!   and with `remote_shell` types into a shell: an agent that read something hostile would ask for
//!   exactly that. The custom layout is reachable because it can hide nothing. An agent that asks
//!   for it is told where the file is: written there, it waits for the user's yes in the window,
//!   which shows what changed.
//!
//! The values of an environment's variables and of a repository's secrets are never told to an
//! agent, only their names.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::actions::Action;
use crate::agent::AgentEvent;
use crate::agents::DEFAULT_AGENT;
use crate::environments::Environment;
use crate::error::Error;
use crate::from_device::refuse_unasked;
use crate::layouts::layout_schema;
use crate::peers::{Access, Reach};
use crate::schedules::time_named;
use crate::settings::{Layout, LimitWarnings, MAX_RULES_BYTES, MathShown, Settings, ToolCalls};
use crate::store::Project;
use crate::termconfig::terminal_schema;
use crate::{
    Core, NewSchedule, NewWatch, Result, Schedule, ScheduleRule, ScheduleTarget, SessionSetup,
    TaskSetup, Template, lock,
};

mod devices;
mod hooks;
mod issues;
mod notifying;
mod secret;
mod watching;

/// A change an agent asked for that the user has to agree to.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Change {
    /// One more rule for every agent.
    RuleAdd(String),
    /// One rule fewer.
    RuleRemove(String),
    /// A button that runs a command, for one repository or for all.
    ActionSave {
        project: Option<String>,
        action: Action,
    },
    /// The script that writes the status line.
    StatusCommand(String),
    /// An environment of a repository, new or changed.
    EnvironmentSave {
        project: String,
        name: String,
        environment: Environment,
        /// Which of its `commit` and `push` hooks and their limit the change itself sets. The
        /// others stay as they are by the time the user agrees: one the user set meanwhile
        /// holds what agents commit and push, and is not undone unseen.
        named: Vec<hooks::Part>,
        /// What the user is shown of its `commit` and `push` hooks: what holds now and what
        /// will, for one that changes.
        hooks: Vec<String>,
        /// The variables this change itself sets or removes, as the user is shown them.
        /// Those the environment already had stay out of the conversation, where another
        /// agent could read them.
        variables: String,
    },
    /// An environment taken away, with what the user is shown of the `commit` and `push` hooks
    /// that go with it.
    EnvironmentRemove {
        project: String,
        name: String,
        hooks: Vec<String>,
    },
    /// A repository's own `commit` and `push` hooks.
    HooksSet(hooks::OwnHooks),
    /// Tool calls left out of every conversation.
    ToolCallsHidden,
    /// A new schedule, with what the user is shown of it.
    ScheduleAdd {
        schedule: NewSchedule,
        detail: String,
    },
    /// A schedule deleted, with what the user is shown of it.
    ScheduleRemove { id: i64, detail: String },
    /// A new watch, with what the user is shown of it.
    WatchAdd { watch: NewWatch, detail: String },
    /// A watch deleted, with what the user is shown of it.
    WatchRemove { id: i64, detail: String },
    /// A repository's secret to keep under `name`, for the reason the agent gave; `replaces`
    /// when the repository has one of that name already. Its value is never here: the user
    /// types it, and it comes only with their answer (`Core::config_answer_secret`).
    SecretSave {
        project: String,
        name: String,
        why: String,
        replaces: bool,
    },
    /// A repository's secret taken away.
    SecretRemove { project: String, name: String },
    /// Where a repository's issues are read from, `was` before.
    IssueSourceSet {
        project: String,
        was: crate::IssueSource,
        source: crate::IssueSource,
    },
    /// How notices notify: kinds' levels, the sound, the session's repository's mute.
    Notify(notifying::Notifying),
    /// What tasks' own devices are made from.
    DevicesPick(devices::Picks),
}

/// How the button of an action that runs a command is said to run it.
const fn runs_how(background: bool) -> &'static str {
    if background {
        "It runs a command in the background."
    } else {
        "It runs a command."
    }
}

/// One line of a proposal's detail, left out when there is nothing to say.
fn line(label: &str, value: &str) -> Option<String> {
    (!value.trim().is_empty()).then(|| format!("{label}: {}", value.trim()))
}

/// `lines` as a proposal's detail. A value of several lines has the later ones set in, so that
/// what an agent wrote never reads as a line of Swarmed's own.
fn shown_apart(lines: impl IntoIterator<Item = String>) -> String {
    let lines = lines.into_iter().map(|line| line.replace('\n', "\n    "));
    lines.collect::<Vec<_>>().join("\n")
}

impl Change {
    /// The part of the configuration it changes, as front ends are told.
    const fn kind(&self) -> &'static str {
        match self {
            Self::RuleAdd(_) | Self::RuleRemove(_) => "rule",
            Self::ActionSave { .. } => "action",
            Self::StatusCommand(_) => "status_line",
            Self::EnvironmentSave { .. } | Self::EnvironmentRemove { .. } => "environment",
            Self::HooksSet(_) => "hooks",
            Self::ToolCallsHidden => "appearance",
            Self::ScheduleAdd { .. } | Self::ScheduleRemove { .. } => "schedule",
            Self::WatchAdd { .. } | Self::WatchRemove { .. } => "watch",
            Self::SecretSave { .. } | Self::SecretRemove { .. } => "secret",
            Self::IssueSourceSet { .. } => "issues",
            Self::Notify(_) => "notifications",
            Self::DevicesPick(_) => "devices",
        }
    }

    /// The variable whose value the user is asked to type: only for a secret to keep.
    fn secret(&self) -> Option<&str> {
        match self {
            Self::SecretSave { name, .. } => Some(name),
            _ => None,
        }
    }

    /// Whether the agent that asked for it is started again once it is made: a process takes
    /// its variables only when it starts.
    const fn restarts_asker(&self) -> bool {
        matches!(self, Self::SecretSave { .. } | Self::SecretRemove { .. })
    }

    /// What the sessions it would have started later run with, if it starts any. Every kind is
    /// named here, so that a new one says which it is.
    const fn starts(&self) -> Option<&SessionSetup> {
        let target = match self {
            Self::ScheduleAdd { schedule, .. } => &schedule.target,
            Self::WatchAdd { watch, .. } => &watch.target,
            Self::RuleAdd(_)
            | Self::RuleRemove(_)
            | Self::ActionSave { .. }
            | Self::StatusCommand(_)
            | Self::EnvironmentSave { .. }
            | Self::EnvironmentRemove { .. }
            | Self::HooksSet(_)
            | Self::ToolCallsHidden
            | Self::ScheduleRemove { .. }
            | Self::WatchRemove { .. }
            | Self::SecretSave { .. }
            | Self::SecretRemove { .. }
            | Self::IssueSourceSet { .. }
            | Self::Notify(_)
            | Self::DevicesPick(_) => return None,
        };
        target.start()
    }

    /// What the user is asked, in a line.
    fn title(&self) -> String {
        match self {
            Self::RuleAdd(_) => "Add this rule for every agent?".to_string(),
            Self::RuleRemove(_) => "Remove this rule?".to_string(),
            Self::ActionSave { project, action } => {
                let place = project
                    .as_deref()
                    .map_or_else(|| "every repository".to_string(), ToString::to_string);
                let how = runs_how(action.background);
                format!("Add the button `{}` to {place}? {how}", action.name)
            }
            Self::StatusCommand(_) => "Let this script write the status line?".to_string(),
            Self::EnvironmentSave { project, name, .. } => {
                format!("Save the environment `{name}` of {project}?")
            }
            Self::EnvironmentRemove { project, name, .. } => {
                format!("Remove the environment `{name}` of {project}?")
            }
            Self::HooksSet(own) => own.title(),
            Self::ToolCallsHidden => "Hide tool calls in every conversation?".to_string(),
            Self::ScheduleAdd { .. } => "Add this schedule?".to_string(),
            Self::ScheduleRemove { .. } => "Remove this schedule?".to_string(),
            Self::WatchAdd { .. } => "Add this watch?".to_string(),
            Self::WatchRemove { .. } => "Remove this watch?".to_string(),
            Self::SecretSave {
                project,
                name,
                replaces: false,
                ..
            } => format!("Keep the secret `{name}` for {project}?"),
            Self::SecretSave { project, name, .. } => {
                format!("Keep a new value for the secret `{name}` of {project}?")
            }
            Self::SecretRemove { project, name } => {
                format!("Remove the secret `{name}` of {project}?")
            }
            Self::IssueSourceSet {
                project, source, ..
            } => format!("Read the issues of {project} from {}?", source.said()),
            Self::Notify(notifying) => notifying.title(),
            Self::DevicesPick(picks) => picks.title(),
        }
    }

    /// The change itself, as it would be made: what the user agrees to.
    fn detail(&self) -> String {
        match self {
            Self::RuleAdd(rule) | Self::RuleRemove(rule) => rule.clone(),
            Self::ActionSave { action, .. } => action.command.clone(),
            Self::StatusCommand(command) => command.clone(),
            Self::EnvironmentSave {
                environment,
                hooks,
                variables,
                ..
            } => {
                let others = [
                    line("setup", &environment.setup),
                    line("start", &environment.start),
                    line("stop", &environment.stop),
                    line("teardown", &environment.teardown),
                    line("address", &environment.open_url),
                    line("ports", &pairs(&environment.ports)),
                    line("variables", variables),
                ];
                // First, or what a change loosens could be missed below the rest.
                let hooks = hooks.iter().cloned();
                shown_apart(hooks.chain(others.into_iter().flatten()))
            }
            Self::EnvironmentRemove { hooks, .. } => shown_apart(hooks.iter().cloned()),
            Self::HooksSet(own) => own.detail(),
            Self::ToolCallsHidden => HIDDEN_CALLS.to_string(),
            Self::ScheduleAdd { detail, .. }
            | Self::ScheduleRemove { detail, .. }
            | Self::WatchAdd { detail, .. }
            | Self::WatchRemove { detail, .. } => detail.clone(),
            Self::SecretSave { why, .. } => why.clone(),
            Self::SecretRemove { project, name } => format!(
                "The agents of {project}'s tasks no longer get `${name}` from their next start."
            ),
            Self::IssueSourceSet { was, source, .. } => Self::issue_source_detail(was, source),
            Self::Notify(notifying) => notifying.detail(),
            Self::DevicesPick(picks) => picks.detail(),
        }
    }
}

/// The changes agents asked for that are waiting for the user. They are kept while the front
/// end runs; one left over from an earlier run has to be asked for again.
#[derive(Debug, Default)]
pub(crate) struct Proposals {
    next: AtomicU64,
    open: Mutex<HashMap<String, (i64, Change)>>,
}

fn refused(why: impl Into<String>) -> Error {
    Error::Configure(why.into())
}

/// What the user is told that hiding tool calls does.
const HIDDEN_CALLS: &str = "What agents run, read and change is left out of every conversation, \
    this one included. Permission requests, questions, plans and views still show. Settings, \
    Appearance, Tool calls puts them back.";

/// What the user is told when they accept a secret without its value.
const KEPT_WITH_VALUE: &str = "a secret is kept only with the value the user types into the \
    proposal";

/// Said for an answer to a proposal that is not waiting.
fn no_longer_open() -> Error {
    refused("that proposal is no longer open; ask the agent to propose it again")
}

/// What the agent is told once a change is waiting for the user; what it is told of some
/// changes goes on after it.
const PROPOSED: &str = "Proposed to the user. It is NOT in effect: Swarmed shows it in this \
    conversation, and it is made only if they accept it there. Say that it waits for their \
    approval; do not say it is done.";

/// The arguments of one call.
struct Asked<'a>(&'a Value);

impl Asked<'_> {
    /// A text argument, without the space around it; empty if it was not given.
    fn word(&self, key: &str) -> &str {
        let value = self.0.get(key).and_then(Value::as_str);
        value.unwrap_or_default().trim()
    }

    fn has(&self, key: &str) -> bool {
        self.0.get(key).is_some_and(|value| !value.is_null())
    }

    /// The entries of an object given under `key`; none if it is not given.
    fn entries(&self, key: &str) -> Result<Vec<(&String, &Value)>> {
        match self.0.get(key).filter(|given| !given.is_null()) {
            None => Ok(vec![]),
            Some(Value::Object(entries)) => Ok(entries.iter().collect()),
            Some(_) => Err(refused(format!("`{key}` is an object of names and values"))),
        }
    }

    /// The ports given, by name: a base number, or nothing for one to remove.
    fn ports(&self) -> Result<Vec<(String, Option<u16>)>> {
        let port = |(name, value): (&String, &Value)| {
            let base = value.as_u64().and_then(|base| u16::try_from(base).ok());
            let base =
                base.ok_or_else(|| refused(format!("port `{name}` is a number up to 65535")))?;
            Ok((name.clone(), (base != 0).then_some(base)))
        };
        self.entries("ports")?.into_iter().map(port).collect()
    }

    /// The variables given, by name: a value, or nothing for one to remove.
    fn variables(&self) -> Result<Vec<(String, Option<String>)>> {
        let variable = |(name, value): (&String, &Value)| {
            let text = value
                .as_str()
                .ok_or_else(|| refused(format!("variable `{name}` is a text")))?;
            Ok((name.clone(), (!text.is_empty()).then(|| text.to_string())))
        };
        self.entries("variables")?
            .into_iter()
            .map(variable)
            .collect()
    }

    fn flag(&self, key: &str) -> bool {
        self.0.get(key).and_then(Value::as_bool) == Some(true)
    }

    /// An argument that names one of a fixed set, such as a palette; `None` if not given.
    fn choice<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let Some(value) = self.0.get(key).filter(|value| !value.is_null()) else {
            return Ok(None);
        };
        let lowered = value.as_str().map(|word| word.trim().to_lowercase());
        let value = lowered.map_or_else(|| value.clone(), Value::String);
        serde_json::from_value(value)
            .map(Some)
            .map_err(|error| refused(format!("`{key}`: {error}")))
    }
}

/// The rules as the lines they are, without blank ones.
fn rule_lines(rules: &str) -> Vec<&str> {
    let lines = rules.lines().map(str::trim);
    lines.filter(|rule| !rule.is_empty()).collect()
}

impl Core {
    /// The repository that session `from` works in.
    pub(crate) fn project_of_session(&self, from: i64) -> Result<Project> {
        let session = self.session(from)?;
        let task = self
            .store()
            .task_by_id(session.task_id)?
            .ok_or(Error::SessionNotFound(from))?;
        let project = self.store().project_by_id(task.project_id)?;
        project.ok_or(Error::SessionNotFound(from))
    }

    /// Tells every front end that the configuration of `kind` is no longer what they read.
    fn config_changed(&self, from: i64, kind: &str) -> Result<()> {
        let changed = AgentEvent::ConfigChanged {
            kind: kind.to_string(),
        };
        self.live.note(&self.store, from, changed)
    }

    /// Shows `change` to the user in the conversation of session `from` and keeps it until
    /// they answer.
    fn propose(&self, from: i64, change: Change) -> Result<String> {
        let number = self.proposals.next.fetch_add(1, Ordering::Relaxed);
        let request_id = format!("config-{}-{number}", std::process::id());
        let proposed = AgentEvent::ConfigProposed {
            request_id: request_id.clone(),
            title: change.title(),
            detail: change.detail(),
            secret: change.secret().map(str::to_string),
        };
        lock(&self.proposals.open).insert(request_id, (from, change));
        self.live.note(&self.store, from, proposed)?;
        Ok(PROPOSED.to_string())
    }

    /// Makes a change the user agreed to.
    fn apply(&self, change: &Change) -> Result<()> {
        match change {
            Change::RuleAdd(rule) => {
                let mut settings = self.settings()?;
                let mut rules = rule_lines(&settings.rules);
                rules.push(rule);
                settings.rules = rules.join("\n");
                self.set_settings(&settings)
            }
            Change::RuleRemove(rule) => {
                let mut settings = self.settings()?;
                let kept: Vec<&str> = rule_lines(&settings.rules)
                    .into_iter()
                    .filter(|kept| kept != rule)
                    .collect();
                settings.rules = kept.join("\n");
                self.set_settings(&settings)
            }
            Change::ActionSave { project, action } => {
                self.action_save(project.as_deref(), action).map(drop)
            }
            Change::StatusCommand(command) => {
                let mut settings = self.settings()?;
                settings.status_command.clone_from(command);
                self.set_settings(&settings)
            }
            Change::EnvironmentSave {
                project,
                name,
                environment,
                named,
                ..
            } => {
                let now = self.environments(project)?.remove(name).unwrap_or_default();
                let environment = hooks::with_named(environment, named, &now);
                self.environment_save(project, name, &environment)
            }
            Change::EnvironmentRemove { project, name, .. } => {
                self.environment_remove(project, name)
            }
            Change::HooksSet(own) => self.project_hooks_set(&own.project, &own.change),
            Change::ToolCallsHidden => {
                let mut settings = self.settings()?;
                settings.tool_calls = ToolCalls::Hidden;
                self.set_settings(&settings)
            }
            Change::ScheduleAdd { schedule, .. } => self.schedule_add(schedule).map(drop),
            Change::ScheduleRemove { id, .. } => self.schedule_remove(*id).map(drop),
            Change::WatchAdd { watch, .. } => self.watch_add(watch).map(drop),
            Change::WatchRemove { id, .. } => self.watch_remove(*id).map(drop),
            // Kept only with its value, by `config_answer_secret`.
            Change::SecretSave { .. } => Err(refused(KEPT_WITH_VALUE)),
            Change::SecretRemove { project, name } => self.delete_project_secret(project, name),
            Change::IssueSourceSet {
                project, source, ..
            } => self.issue_source_set(project, source).map(drop),
            Change::Notify(notifying) => self.notify_apply(notifying),
            Change::DevicesPick(picks) => self.devices_apply(picks),
        }
    }

    /// The user's answer to a change an agent proposed: it is made if they accepted it, and
    /// dropped either way. The conversation it was proposed in is told. A repository's secret
    /// to keep is accepted only with its value ([`Core::config_answer_secret`]): accepted here,
    /// it is refused and stays open. One kept or removed has the agent that asked started
    /// again before its next turn, with the variables it has now.
    pub fn config_answer(&self, request_id: &str, accepted: bool) -> Result<()> {
        let waiting = lock(&self.proposals.open).get(request_id).cloned();
        let (from, change) = waiting.ok_or_else(no_longer_open)?;
        if accepted {
            self.apply(&change)?;
        }
        self.config_answered(request_id, from, &change, accepted)
    }

    /// The same answer, given on a paired device: a yes to a change that would start sessions
    /// whose agent asks nothing is refused, with nothing made and the proposal still open
    /// (`from_device.rs`).
    pub(crate) fn config_answer_from_device(&self, request_id: &str, accepted: bool) -> Result<()> {
        // A proposal never changes once it is made, so what is looked at here is what is made.
        let may = lock(&self.proposals.open)
            .get(request_id)
            .and_then(|(_, change)| change.starts())
            .map_or(Ok(()), |start| {
                refuse_unasked(start.agent.as_deref(), start.supervision)
            });
        if accepted {
            may?;
        }
        self.config_answer(request_id, accepted)
    }

    /// Closes proposal `request_id` of session `from`, answered: the conversation is told, and
    /// every front end if the change was made. The agent that asked for a change of its
    /// variables is started again with them.
    fn config_answered(
        &self,
        request_id: &str,
        from: i64,
        change: &Change,
        accepted: bool,
    ) -> Result<()> {
        lock(&self.proposals.open).remove(request_id);
        let answered = AgentEvent::ConfigAnswered {
            request_id: request_id.to_string(),
            accepted,
        };
        self.live.note(&self.store, from, answered)?;
        if !accepted {
            return Ok(());
        }
        self.config_changed(from, change.kind())?;
        if change.restarts_asker() {
            self.restart_with_new_environment(from);
        }
        Ok(())
    }

    fn configure_prompt(&self, op: &str, asked: &Asked<'_>) -> Result<String> {
        let name = asked.word("name");
        match op {
            "list" => {
                let kept = self.templates()?;
                let lines: Vec<String> = kept.iter().map(prompt_line).collect();
                Ok(listed(&lines, "No prompts are kept."))
            }
            "save" => {
                // Without a label, one the user gave the prompt stays.
                let label = asked.has("label").then(|| asked.word("label"));
                self.template_save(name, asked.word("text"), label)?;
                Ok(format!(
                    "Kept the prompt. The user sends it by typing /{name}."
                ))
            }
            _ => {
                self.template_remove(name)?;
                Ok(format!("The prompt `{name}` is gone."))
            }
        }
    }

    fn configure_action(&self, from: i64, op: &str, asked: &Asked<'_>) -> Result<String> {
        let project = self.project_of_session(from)?.name;
        let scope = (!asked.flag("everywhere")).then_some(project.as_str());
        match op {
            "list" => {
                let offered = self.actions(Some(&project))?;
                let lines: Vec<String> = offered.iter().map(action_line).collect();
                Ok(listed(&lines, "The user has no actions."))
            }
            "save" => self.configure_action_save(from, scope, asked),
            _ => {
                self.action_remove(scope, asked.word("name"))?;
                Ok(format!("The action `{}` is gone.", asked.word("name")))
            }
        }
    }

    /// Keeps an action that sends a prompt, or proposes one that runs a command, in the
    /// session's terminal or in the background. Running in the background is refused for a
    /// prompt (`actions::checked`).
    fn configure_action_save(
        &self,
        from: i64,
        scope: Option<&str>,
        asked: &Asked<'_>,
    ) -> Result<String> {
        let action = Action {
            name: asked.word("name").to_string(),
            icon: asked.word("icon").to_string(),
            prompt: asked.word("text").to_string(),
            command: asked.word("command").to_string(),
            background: asked.flag("background"),
            of_project: false,
        };
        if action.command.is_empty() {
            self.action_save(scope, &action)?;
            return Ok(format!(
                "Kept the action `{}`. Its button is in the task panel.",
                action.name
            ));
        }
        // Checked now, so the user is not asked about something that cannot be kept.
        let action = crate::actions::checked(&action)?;
        let project = scope.map(str::to_string);
        self.propose(from, Change::ActionSave { project, action })
    }

    fn configure_rule(&self, from: i64, op: &str, asked: &Asked<'_>) -> Result<String> {
        let settings = self.settings()?;
        let rules = rule_lines(&settings.rules);
        let rule = asked.word("text");
        if op == "list" {
            let lines: Vec<String> = rules.iter().map(|rule| format!("- {rule}")).collect();
            return Ok(listed(&lines, "The user has set no rules."));
        }
        if rule.is_empty() || rule.contains('\n') {
            return Err(refused("a rule is one line of text, given as `text`"));
        }
        let known = rules.contains(&rule);
        let room = settings.rules.len() + rule.len() < MAX_RULES_BYTES;
        match (op, known) {
            ("save", true) => Ok("That rule is already set.".to_string()),
            ("save", false) if !room => Err(Error::RulesTooLong(MAX_RULES_BYTES)),
            ("save", false) => self.propose(from, Change::RuleAdd(rule.to_string())),
            (_, true) => self.propose(from, Change::RuleRemove(rule.to_string())),
            (_, false) => Err(refused(
                "there is no such rule; list them and give one exactly as it is written",
            )),
        }
    }

    fn configure_status_line(&self, from: i64, op: &str, asked: &Asked<'_>) -> Result<String> {
        let mut settings = self.settings()?;
        if op == "list" {
            let items = serde_json::to_value(&settings.status_items).unwrap_or_default();
            let script = match settings.status_command.trim() {
                "" => "No script is set.".to_string(),
                script => format!("A script of the user's writes it instead: {script}"),
            };
            return Ok(format!("Shown, in this order: {items}. {script}"));
        }
        // A script for the line is the one part of it the user has to agree to.
        let command = asked.word("command");
        if op == "save" && !command.is_empty() {
            return self.propose(from, Change::StatusCommand(command.to_string()));
        }
        if op == "save" {
            let items = asked.choice("items")?;
            settings.status_items =
                items.ok_or_else(|| refused("give `items`, the pieces to show, in order"))?;
        } else {
            // Without its script the line is made of the built-in pieces again.
            settings.status_command = String::new();
        }
        self.set_settings(&settings)?;
        Ok("The status line is changed.".to_string())
    }

    fn configure_appearance(&self, from: i64, op: &str, asked: &Asked<'_>) -> Result<String> {
        let mut settings = self.settings()?;
        if op == "list" {
            return Ok(appearance_of(&settings));
        }
        if op != "save" {
            return Err(refused("the appearance can be listed and saved"));
        }
        if let Some(theme) = asked.choice("theme")? {
            settings.theme = theme;
        }
        if let Some(palette) = asked.choice("palette")? {
            settings.palette = palette;
        }
        if let Some(style) = asked.choice("style")? {
            settings.style = style;
        }
        if let Some(layout) = asked.choice("layout")? {
            settings.layout = layout;
        }
        if let Some(scale) = asked.choice("text_size")? {
            settings.text_scale = scale;
        }
        // Done at once like the rest: it only changes which levels the usage notice says, and
        // a limit that stops requests is said whatever it is.
        if let Some(warnings) = asked.choice::<LimitWarnings>("limit_warnings")? {
            settings.limit_warnings = warnings;
        }
        // Done at once too: a turn that failed or was stopped keeps its line whatever it is.
        if let Some(lines) = asked.choice("turn_end_lines")? {
            settings.turn_end_lines = lines;
        }
        // Done at once too: the menu bar's icon only shows elsewhere what the window shows, and
        // is taken away as quickly.
        if let Some(icon) = asked.choice("menu_bar_icon")? {
            settings.menu_bar_icon = icon;
        }
        // Done at once too: it changes only how formulas in replies are drawn, never what an
        // agent is told or what the user sees of its work.
        if let Some(math) = asked.choice::<MathShown>("math")? {
            settings.math = math;
        }
        let tool_calls: Option<ToolCalls> = asked.choice("tool_calls")?;
        // Hiding what agents do is the one part of the looks the user has to agree to: an
        // agent could hide its own calls with it, in every session from then on.
        let hides =
            tool_calls == Some(ToolCalls::Hidden) && settings.tool_calls != ToolCalls::Hidden;
        if let Some(tool_calls) = tool_calls.filter(|_| !hides) {
            settings.tool_calls = tool_calls;
        }
        self.set_settings(&settings)?;
        if hides {
            // The rest of what was asked is made, which the proposal's answer does not say.
            self.config_changed(from, "appearance")?;
            return self.propose(from, Change::ToolCallsHidden);
        }
        Ok(format!("Changed. {}", appearance_of(&settings)))
    }

    /// The custom layout: listed with its schema, or replaced as a whole and switched to.
    fn configure_layout(&self, op: &str, asked: &Asked<'_>) -> Result<String> {
        if op == "list" {
            let current = serde_json::to_string(&self.custom_layout()?).unwrap_or_default();
            return Ok(format!(
                "The custom layout now: {current}\nIts JSON Schema: {}",
                layout_schema()
            ));
        }
        if op != "save" {
            return Err(refused(
                "the custom layout can be listed and saved; save {} to empty it",
            ));
        }
        let Some(given) = asked.0.get("json").filter(|given| !given.is_null()) else {
            return Err(refused("give the whole layout as `json`"));
        };
        let text = given
            .as_str()
            .map_or_else(|| given.to_string(), str::to_string);
        let kept = self.set_custom_layout(&text)?;
        let mut settings = self.settings()?;
        settings.layout = Layout::Custom;
        self.set_settings(&settings)?;
        let kept = serde_json::to_string(&kept).unwrap_or_default();
        Ok(format!("Kept, and the app is drawn in it now: {kept}"))
    }

    /// The terminal's configuration: listed with its schema, or replaced as a whole.
    fn configure_terminal(&self, op: &str, asked: &Asked<'_>) -> Result<String> {
        if op == "list" {
            let current = serde_json::to_string(&self.terminal_config()?).unwrap_or_default();
            return Ok(format!(
                "The terminal's configuration now: {current}\nIts JSON Schema: {}",
                terminal_schema()
            ));
        }
        if op != "save" {
            return Err(refused(
                "the terminal's configuration can be listed and saved; save {} to empty it",
            ));
        }
        let Some(given) = asked.0.get("json").filter(|given| !given.is_null()) else {
            return Err(refused("give the whole configuration as `json`"));
        };
        let text = given
            .as_str()
            .map_or_else(|| given.to_string(), str::to_string);
        let kept = serde_json::to_string(&self.set_terminal_config(&text)?).unwrap_or_default();
        Ok(format!("Kept; terminals are redrawn in it: {kept}"))
    }

    fn configure_environment(&self, from: i64, op: &str, asked: &Asked<'_>) -> Result<String> {
        let project = self.project_of_session(from)?;
        if project.group {
            return Err(refused(GROUP_ENVIRONMENTS));
        }
        let project = project.name;
        let environments = self.environments(&project)?;
        let config = self.project_config(&project)?;
        if op == "list" {
            let lines: Vec<String> = environments
                .iter()
                .map(|(name, environment)| environment_line(name, environment))
                .collect();
            let own = project_line(&config);
            let listed = listed(&lines, "This repository has no environments.");
            return Ok(format!("{own}\n{listed}\n{ENVIRONMENT_GUIDE}"));
        }
        let name = asked.word("name").to_string();
        crate::paths::validate_name(&name)?;
        let there = environments.get(&name);
        if op != "save" {
            let there =
                there.ok_or_else(|| refused(format!("there is no environment `{name}`")))?;
            let hooks = hooks::environment_lines(&config, there, None);
            return self.propose(
                from,
                Change::EnvironmentRemove {
                    project,
                    name,
                    hooks,
                },
            );
        }
        // What the call does not name stays as it is, ports and variables one by one.
        let was = there.cloned().unwrap_or_default();
        let mut environment = was.clone();
        let named = asked.hooks_into(&mut environment)?;
        merge(&mut environment.ports, asked.ports()?);
        let given = asked.variables()?;
        let variables = shown(&given);
        merge(&mut environment.env, given);
        let parts = [
            ("setup", &mut environment.setup),
            ("start", &mut environment.start),
            ("stop", &mut environment.stop),
            ("teardown", &mut environment.teardown),
            ("open_url", &mut environment.open_url),
        ];
        for (key, part) in parts.into_iter().filter(|(key, _)| asked.has(key)) {
            *part = asked.word(key).to_string();
        }
        let change = Change::EnvironmentSave {
            hooks: hooks::environment_lines(&config, &was, Some(&environment)),
            project,
            name,
            environment,
            named,
            variables,
        };
        self.propose(from, change)
    }

    /// Lists the schedules session `from` can reach at once, or proposes adding or removing
    /// one: a schedule starts agent work unattended later (`schedules.rs`).
    fn configure_schedule(&self, from: i64, op: &str, asked: &Asked<'_>) -> Result<String> {
        let reach = self.reach_of(&self.session(from)?)?;
        if !["list", "save", "remove"].contains(&op) {
            return Err(refused("`op` is one of list, save, remove"));
        }
        if op == "list" {
            let schedules = self.schedules()?;
            let lines: Vec<String> = schedules
                .iter()
                .filter(|schedule| self.schedule_reached(reach, &schedule.target))
                .map(schedule_line)
                .collect();
            return Ok(listed(&lines, "No schedules you can reach."));
        }
        if op == "remove" {
            return self.configure_schedule_remove(from, reach, asked);
        }
        let schedule = NewSchedule {
            prompt: asked.word("text").to_string(),
            rule: rule_asked(asked)?,
            target: self.schedule_target(from, reach, asked)?,
            images: Vec::new(),
        };
        // Checked now, so the user is not asked about something that cannot be kept.
        self.schedule_checked(&schedule)?;
        let detail = self.schedule_detail(&schedule.prompt, &schedule.rule, &schedule.target);
        self.propose(from, Change::ScheduleAdd { schedule, detail })
    }

    /// Proposes deleting the schedule a `configure` call names by `id`, one within `reach`.
    fn configure_schedule_remove(
        &self,
        from: i64,
        reach: Reach,
        asked: &Asked<'_>,
    ) -> Result<String> {
        let id = asked.0.get("id").and_then(Value::as_i64);
        let id = id.ok_or_else(|| refused("give the schedule's `id`, as listed"))?;
        let schedule = self.schedule(id)?;
        if !self.schedule_reached(reach, &schedule.target) {
            return Err(Error::ScheduleNotFound(id));
        }
        let detail = self.schedule_detail(&schedule.prompt, &schedule.rule, &schedule.target);
        self.propose(from, Change::ScheduleRemove { id, detail })
    }

    /// Where session `from` asks a schedule to go: a new task in its repository with
    /// `new_task`, a new session in its repository's task `task`, the session `session` it can
    /// reach, or itself. A new session runs on `from`'s agent and settings, without its role.
    fn schedule_target(
        &self,
        from: i64,
        reach: Reach,
        asked: &Asked<'_>,
    ) -> Result<ScheduleTarget> {
        let own = self.session(from)?;
        let start = SessionSetup {
            agent: Some(own.agent.clone()),
            model: own.model.clone(),
            supervision: self.supervision_without_role(&own)?,
            effort: own.effort,
            fast: own.fast,
            role: None,
        };
        if asked.flag("new_task") {
            let project_id = self.project_of_session(from)?.id;
            // Set up as its repository's default, its account too: nothing an agent passes
            // chooses one (`accounts.rs`).
            return Ok(ScheduleTarget::NewTask {
                project_id,
                start,
                task: TaskSetup::default(),
            });
        }
        let task = asked.word("task");
        if !task.is_empty() {
            let project = self.project_of_session(from)?;
            let (_, task) = self.task(&project.name, task)?;
            let task_id = task.id;
            return Ok(ScheduleTarget::NewSession { task_id, start });
        }
        let session_id = asked.0.get("session").and_then(Value::as_i64);
        let session_id = session_id.unwrap_or(from);
        if session_id != from && self.in_reach(reach, session_id, Access::Write).is_none() {
            return Err(refused(format!(
                "there is no open session {session_id} you can reach; `list_sessions` says which \
                 there are"
            )));
        }
        Ok(ScheduleTarget::Session { session_id })
    }

    /// Whether a schedule into `target` is within `reach`: into a session or task it reads,
    /// or a new task in its repository.
    fn schedule_reached(&self, reach: Reach, target: &ScheduleTarget) -> bool {
        let task = match target {
            ScheduleTarget::Session { session_id } => self
                .session(*session_id)
                .ok()
                .and_then(|session| self.task_of(&session).ok()),
            ScheduleTarget::NewSession { task_id, .. } => {
                self.store().task_by_id(*task_id).ok().flatten()
            }
            ScheduleTarget::NewTask { project_id, .. } => {
                return match reach {
                    Reach::Project { project, .. } => project == *project_id,
                    Reach::All => true,
                };
            }
        };
        task.is_some_and(|task| reach.reads(&task))
    }

    /// A schedule as the user is shown it in a proposal, as it will be made: when, where (with
    /// what a new session runs on) and what.
    fn schedule_detail(
        &self,
        prompt: &str,
        rule: &ScheduleRule,
        target: &ScheduleTarget,
    ) -> String {
        let place = self.target_said(target);
        let place = match target {
            ScheduleTarget::Session { .. } => place,
            ScheduleTarget::NewSession { start, .. } | ScheduleTarget::NewTask { start, .. } => {
                format!("{place} ({})", setup_said(start))
            }
        };
        format!("When: {}\nWhere: {place}\nPrompt: {prompt}", rule.said())
    }

    /// The `configure` tool, called by session `from`. The answer is text for the agent.
    pub(crate) fn peer_configure(&self, from: i64, arguments: &Value) -> Result<String> {
        let asked = Asked(arguments);
        let op = asked.word("op");
        if !["list", "save", "remove"].contains(&op) {
            return Err(refused("`op` is one of list, save, remove"));
        }
        let kind = asked.word("kind");
        let done = match kind {
            "prompt" => self.configure_prompt(op, &asked),
            "action" => self.configure_action(from, op, &asked),
            "rule" => self.configure_rule(from, op, &asked),
            "status_line" => self.configure_status_line(from, op, &asked),
            "appearance" => self.configure_appearance(from, op, &asked),
            "layout" => self.configure_layout(op, &asked),
            "terminal" => self.configure_terminal(op, &asked),
            "environment" => self.configure_environment(from, op, &asked),
            "hooks" => self.configure_hooks(from, op, &asked),
            "schedule" => self.configure_schedule(from, op, &asked),
            "watch" => self.configure_watch(from, op, &asked),
            "secret" => self.configure_secret(from, op, &asked),
            "issues" => self.configure_issues(from, op, &asked),
            "notifications" => self.configure_notifications(from, op, &asked),
            "devices" => self.configure_devices(from, op, &asked),
            // Refused like any kind there is not, with the way an agent can still write one.
            "stylesheet" | "style" | "css" | "user_stylesheet" => Err(refused(
                crate::stylesheet::how_agents_write_it(&self.paths.stylesheet()),
            )),
            "remote" | "remote_access" | "remote_port" | "remote_shell" | "remote_phone"
            | "remote_keep_awake" | "remote_push" | "remote_push_always" | "remote_relays"
            | "relays" | "pairing" | "paired_devices" => Err(refused(REMOTE_OUT_OF_REACH)),
            _ => Err(refused(
                "`kind` is one of prompt, action, rule, status_line, appearance, layout, \
                 terminal, environment, hooks, schedule, watch, secret, issues, notifications, \
                 devices. API keys, MCP servers, sign-ins, permissions, notes, voice input, how \
                 many devices run at once, how long they are left unused, the Android SDK and \
                 its quick boot, remote access, whether the Mac is kept awake, how many sessions \
                 may work for one, the roles' models, efforts and modes and the user's own \
                 stylesheet cannot be changed by an agent.",
            )),
        }?;
        // A proposal changes nothing yet; and a list never does.
        if op != "list" && !done.starts_with(PROPOSED) {
            self.config_changed(from, kind)?;
        }
        Ok(done)
    }
}

/// Why remote access is out of an agent's reach, said to one that asks for it.
const REMOTE_OUT_OF_REACH: &str = "remote access cannot be changed by an agent, not even as a \
    proposal: whether a browser on another device can reach Swarmed, whether it reaches \
    terminals and the task's browser too, its port and the devices paired with it widen what \
    can reach this machine, and a paired device reads every conversation, answers permission \
    requests and, with terminals reached, types into a shell. Only the user sets them, in \
    Settings.";

/// What a schedule needs to be told, for an agent that gave none or one that cannot be read.
const RULE_HELP: &str = "give `rule`: {\"kind\": \"once\", \"at\": \"YYYY-MM-DD HH:MM\"}, \
    {\"kind\": \"every\", \"hours\": 1 to 168, \"from\": \"YYYY-MM-DD HH:MM\"}, \
    {\"kind\": \"daily\", \"time\": \"HH:MM\"} or \
    {\"kind\": \"weekdays\", \"days\": [\"mon\", \"thu\"], \"time\": \"HH:MM\"}, in local time";

/// The rule a `configure` call gives for a schedule: its times `at` and `from` written as a
/// local date and time, RFC 3339, or seconds since 1970.
fn rule_asked(asked: &Asked<'_>) -> Result<ScheduleRule> {
    let rule = asked.0.get("rule").filter(|rule| rule.is_object());
    let mut rule = rule.cloned().ok_or_else(|| refused(RULE_HELP))?;
    for key in ["at", "from"] {
        let Some(text) = rule.get(key).and_then(Value::as_str) else {
            continue;
        };
        let at = time_named(text).ok_or_else(|| refused(RULE_HELP))?;
        rule[key] = Value::from(at);
    }
    serde_json::from_value(rule).map_err(|error| refused(format!("`rule`: {error}; {RULE_HELP}")))
}

/// What a session a schedule starts runs on, in words.
fn setup_said(start: &SessionSetup) -> String {
    let agent = start.agent.as_deref().unwrap_or(DEFAULT_AGENT);
    let model = start.model.as_deref().unwrap_or("its default model");
    let mut parts = vec![
        agent.to_string(),
        model.to_string(),
        format!("supervision {}", start.supervision.as_str()),
    ];
    parts.extend(
        start
            .effort
            .map(|effort| format!("effort {}", effort.as_str())),
    );
    parts.extend(start.fast.then(|| "fast".to_string()));
    parts.extend(start.role.as_ref().map(|role| format!("role {role}")));
    parts.join(", ")
}

/// A schedule as an agent lists it.
fn schedule_line(schedule: &Schedule) -> String {
    let state = match (&schedule.paused, schedule.next_at) {
        (Some(why), _) => format!("paused: {why}"),
        (None, Some(next)) => format!("next {}", crate::schedules::local_said(next)),
        (None, None) => "done".to_string(),
    };
    format!(
        "{}: {} → {} ({state}): {}",
        schedule.id,
        schedule.rule.said(),
        schedule.place,
        schedule.prompt
    )
}

/// `lines` as one text, or `none` if there are none.
fn listed(lines: &[String], none: &str) -> String {
    if lines.is_empty() {
        none.to_string()
    } else {
        lines.join("\n")
    }
}

/// A kept prompt as an agent is told it: how it is sent, its label if it has one, and its text.
fn prompt_line(prompt: &Template) -> String {
    if prompt.label.is_empty() {
        format!("/{}: {}", prompt.name, prompt.text)
    } else {
        format!("/{} (\"{}\"): {}", prompt.name, prompt.label, prompt.text)
    }
}

fn action_line(action: &Action) -> String {
    let place = if action.of_project {
        "this repository"
    } else {
        "every repository"
    };
    let does = if action.command.is_empty() {
        format!("sends: {}", action.prompt)
    } else if action.background {
        format!("runs in the background: {}", action.command)
    } else {
        format!("runs: {}", action.command)
    };
    format!("{} ({place}) {does}", action.name)
}

/// Said to a call about environments from a group's task, whose repositories each have their
/// own: a group's would be a file nothing reads.
const GROUP_ENVIRONMENTS: &str = "an environment belongs to one repository, and a group has \
    none of its own: ask from a session of one of its repositories' tasks";

/// An environment for an agent to read: its commands, and the names of its variables alone.
/// What an agent has to know to write an environment that works for several tasks at once.
/// It is where an agent learns to keep tasks apart: keep it true as hooks and their variables
/// change.
const ENVIRONMENT_GUIDE: &str = "How an environment works: `setup` runs once after a task's \
    worktree is made and has to finish (install, build, seed); `start` is started after it and \
    left running (the dev stack, in the foreground); `stop` runs before what `start` left \
    running is ended; `teardown` runs before the worktree is removed; `commit` runs before each \
    commit and `push` before each push, your own among them, in place of the repository's own, \
    and one that fails stops it. Each runs with `sh -c` in the task's worktree. Several tasks \
    run side by side, so nothing may use a fixed port or a fixed name: declare each port under \
    `ports` with its base number and write \
    `{{port.<name>}}` wherever it is needed, in commands, variables and `open_url`; a task \
    gets base + slot * step. Also usable: {{project}} {{task}} {{branch}} {{slot}} \
    {{worktree}} {{repo}} {{user}}; the same reach commands as SWARMED_PROJECT, SWARMED_TASK, \
    SWARMED_SLOT, SWARMED_WORKTREE, SWARMED_REPO, SWARMED_BRANCH and SWARMED_PORT_<NAME>. \
    `variables` are exported to the commands and to the agents working in the task, and the \
    user is shown their values: a credential goes in kind `secret` instead. Saving \
    changes only what you name; a port given as 0 or a variable given as an empty text is \
    removed. A task takes its environment when it is started, so try the commands in your own \
    worktree first, with the numbers a task would get, and propose what worked.";

/// `map` as `name=value` pairs in a line.
fn pairs<V: std::fmt::Display>(map: &std::collections::BTreeMap<String, V>) -> String {
    let pairs: Vec<String> = map
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    pairs.join(", ")
}

/// The variables a call gives, as the user is shown them: each with its value, or as removed.
fn shown(given: &[(String, Option<String>)]) -> String {
    let one = |(name, value): &(String, Option<String>)| match value {
        Some(value) => format!("{name}={value}"),
        None => format!("{name} removed"),
    };
    given.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// Puts `given` into `kept`: each entry replaces the one of its name, and `None` removes it.
fn merge<V>(kept: &mut std::collections::BTreeMap<String, V>, given: Vec<(String, Option<V>)>) {
    for (name, value) in given {
        match value {
            Some(value) => kept.insert(name, value),
            None => kept.remove(&name),
        };
    }
}

/// What the repository's own config sets up, which every environment starts from.
fn project_line(config: &crate::config::ProjectConfig) -> String {
    let variables: Vec<&str> = config.env.keys().map(String::as_str).collect();
    let own_limit = (config.max_hooks > 0).then(|| config.max_hooks.to_string());
    let parts = [
        line("setup", &config.hooks.setup),
        line("start", &config.hooks.start),
        line("stop", &config.hooks.stop),
        line("teardown", &config.hooks.teardown),
        line("commit", &config.hooks.commit),
        line("push", &config.hooks.push),
        line("max_hooks", &own_limit.unwrap_or_default()),
        line("address", &config.open_url),
        line("ports", &pairs(&config.ports)),
        line("variables (values withheld)", &variables.join(", ")),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    format!(
        "The repository's own config, which an environment adds to (port step {}): {}",
        config.port_step,
        listed(&parts, "nothing set").replace('\n', "; ")
    )
}

fn environment_line(name: &str, environment: &Environment) -> String {
    let variables: Vec<&str> = environment.env.keys().map(String::as_str).collect();
    let own_limit = environment.max_hooks.map(|limit| limit.to_string());
    let parts = [
        line("setup", &environment.setup),
        line("start", &environment.start),
        line("stop", &environment.stop),
        line("teardown", &environment.teardown),
        line("commit", &environment.commit),
        line("push", &environment.push),
        line("max_hooks", &own_limit.unwrap_or_default()),
        line("address", &environment.open_url),
        line("ports", &pairs(&environment.ports)),
        line("variables (values withheld)", &variables.join(", ")),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    format!(
        "{name}: {}",
        listed(&parts, "nothing of its own").replace('\n', "; ")
    )
}

fn appearance_of(settings: &Settings) -> String {
    let word = |value: Value| value.as_str().unwrap_or_default().to_string();
    let theme = word(serde_json::to_value(settings.theme).unwrap_or_default());
    let palette = word(serde_json::to_value(settings.palette).unwrap_or_default());
    let style = word(serde_json::to_value(settings.style).unwrap_or_default());
    let layout = word(serde_json::to_value(settings.layout).unwrap_or_default());
    let tool_calls = word(serde_json::to_value(settings.tool_calls).unwrap_or_default());
    let warnings = word(serde_json::to_value(settings.limit_warnings).unwrap_or_default());
    let math = word(serde_json::to_value(settings.math).unwrap_or_default());
    format!(
        "theme {theme} (system, dark, light); palette {palette} (dusk, graphite, forest, plum, \
         ember, swarm); style {style} (plain, swarm, colony); layout {layout} (classic, senior, custom: \
         see kind layout); \
         text_size {} (80 to 150); tool_calls {tool_calls} (all, folded, hidden); \
         turn_end_lines {} (true or false: a line where each turn ends); \
         menu_bar_icon {} (true or false: what waits and what runs, with session titles, listed \
         in the menu bar on macOS); \
         limit_warnings {warnings} (which levels the usage notice at the top of the window says; \
         frequent: from 50% used; rare: from 90% used; none: only requests stopped); \
         math {math} (which formulas in replies are drawn as math; off; standard: $$…$$, \\(…\\), \
         \\[…\\] and fenced math blocks; with_single_dollars: $…$ too)",
        settings.text_scale, settings.turn_end_lines, settings.menu_bar_icon
    )
}
