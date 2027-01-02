//! The agents sessions can run on: Claude Code, plus any ACP agent the user has configured.
//!
//! Each agent offers models ([`ModelInfo`]), which its source says (`model_sources.rs`): an ACP
//! agent those `agents.toml` lists for it, by their names alone; Claude Code those its account's
//! `/model` picker offers, read from Claude Code itself and kept per account (`claude_models.rs`),
//! which this module knows nothing of: here it has only the four aliases offered until a list is
//! had ([`claude_fallback`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::account_usage::{self, UsageShown};
use crate::agent::{AcpBackend, AgentBackend, ClaudeBackend, InAuto};
use crate::agent_setup::{self, defaults_to_first_listed};
use crate::error::{Error, Result};
use crate::lenient::{self, Problems};
use crate::own_config::own_config;
use crate::paths::Paths;

/// The id of the agent every installation has.
pub const CLAUDE: &str = "claude";

/// The id of the agent a session runs on unless another is chosen.
pub const DEFAULT_AGENT: &str = CLAUDE;

/// One model an agent offers, as a menu lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelInfo {
    /// What Swarmed stores and sends for it: what Claude Code's `--model` and `set_model` take,
    /// or an ACP agent's own name for it.
    pub value: String,
    /// What it is shown as: Claude Code's `displayName`, such as `Fable 5.1`; the value for an
    /// ACP agent's.
    pub name: String,
    /// What it is for, in a few words: a menu's tooltip.
    #[serde(default)]
    pub description: Option<String>,
    /// The model it runs on: for an alias, such as `fable`, the version it stands for now
    /// (`claude-fable-5-2`), by which a model a session reports is named.
    #[serde(default)]
    pub resolved: Option<String>,
    /// Whether it is a version of its own, such as `claude-fable-5-1`, rather than an alias
    /// that follows the newest one.
    #[serde(default)]
    pub pinned: bool,
    /// The efforts it takes, by name, the least first: `None` where that is not known, and
    /// every effort is offered; empty for one that takes none.
    #[serde(default)]
    pub efforts: Option<Vec<String>>,
}

impl ModelInfo {
    /// A model known by its value alone, shown as it is: an ACP agent's.
    #[must_use]
    pub fn plain(value: &str) -> Self {
        Self {
            value: value.to_string(),
            name: value.to_string(),
            description: None,
            resolved: None,
            pinned: false,
            efforts: None,
        }
    }
}

impl From<&str> for ModelInfo {
    fn from(value: &str) -> Self {
        Self::plain(value)
    }
}

/// The models an agent offers an account, as its menu lists them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelList {
    /// What a session that leaves the model open runs on, as the agent describes it: Claude
    /// Code's `default` entry, which is Swarmed's "Default model" and no model to choose.
    #[serde(default)]
    pub default: Option<ModelInfo>,
    /// The models to choose from: Claude Code's aliases first, then its pinned versions.
    #[serde(default)]
    pub models: Vec<ModelInfo>,
}

impl ModelList {
    /// The values of its models, in order: what may be chosen.
    pub(crate) fn values(&self) -> Vec<String> {
        self.models
            .iter()
            .map(|model| model.value.clone())
            .collect()
    }

    /// The model whose value is `value`, else the one that runs on it (`resolved`).
    pub(crate) fn find(&self, value: &str) -> Option<&ModelInfo> {
        let by_value = self.models.iter().find(|model| model.value == value);
        let resolved = |model: &&ModelInfo| model.resolved.as_deref() == Some(value);
        by_value.or_else(|| self.models.iter().find(resolved))
    }
}

/// What Claude Code is offered with until a list was read from it, or when asking failed:
/// its four aliases, each for the newest version of its kind.
#[must_use]
pub(crate) fn claude_fallback() -> ModelList {
    let aliases = [
        ("opus", "Opus"),
        ("sonnet", "Sonnet"),
        ("haiku", "Haiku"),
        ("fable", "Fable"),
    ];
    let model = |(value, name): (&str, &str)| ModelInfo {
        name: name.to_string(),
        ..ModelInfo::plain(value)
    };
    ModelList {
        default: None,
        models: aliases.map(model).to_vec(),
    }
}

/// What an agent can do that not every agent can, and what is so of it alone: the core and the
/// front ends ask this, and never which agent it is.
///
/// By default what holds for an agent the user set up by hand, of which nothing is known. What
/// holds for one Swarmed knows is in its entry in `agent_setup.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a question of its own, apart from the others, which front ends read as it is"
)]
pub struct Capabilities {
    /// Whether a message written while it works is taken into the turn under way, at its next
    /// step, without stopping it: Claude Code's way. Any other takes a message only between
    /// turns, so one written meanwhile waits, or stops the turn to be sent: the protocol the
    /// others speak has no way to add to a turn under way.
    pub hears_mid_turn: bool,
    /// Whether a command or sub-agent that a tool call waits on can be sent to the background,
    /// so that the call returns and the turn goes on: Claude Code's Ctrl+B. The protocol the
    /// others speak has no way to let a call return while its work goes on.
    pub sends_to_background: bool,
    /// Whether its sessions can be reached from elsewhere by its own Remote Control
    /// (`remote.rs`).
    pub remote_control: bool,
    /// Whether it can resume a conversation of its own at an earlier message. Any other is told
    /// what was said up to there, in a new conversation (`rewind.rs`).
    pub resumes_at_message: bool,
    /// Whether its Auto judges each action, so that a role that changes no files may be held in
    /// it (`roles::holds`). That it asks there (`in_auto`) is not enough.
    pub judges_in_auto: bool,
    /// Whether it signs in by itself alone, and so is given none of the stored API keys.
    pub own_sign_in: bool,
    /// Whether a conversation of it that opens shows that it took in a first message that is a
    /// command, of which it may say nothing more (`sessions/handover.rs`).
    pub opening_takes_command: bool,
    /// What the names of the variables start with that it is never given, since they decide how it
    /// signs in and behaves.
    pub never_given: &'static [&'static str],
    /// Whether it plans before it acts when asked to, and asks for the plan to be approved.
    pub plans: bool,
    /// What it does in Auto with what it does not find safe.
    pub in_auto: InAuto,
    /// Whether its sessions can be given an effort, which the core matches to its own levels.
    pub effort: bool,
    /// Whether it has a fast mode to ask for.
    pub fast: bool,
    /// Whether its sessions can be given a size to compact at (`compacting.rs`).
    pub compact_window: bool,
    /// Whether it tells, as a session on it starts, what became of every server it has, its own
    /// among them: the list of servers then shows that, and the ones only it knows of
    /// (`mcp_own.rs`). What an ACP agent's start lists is only what Swarmed passed it.
    pub reports_servers: bool,
    /// Whether it answers to the skills it has by itself: a message that calls one as `/name` goes
    /// to it as it was typed, and it picks among those of one name. Any other agent takes no skill
    /// by name, so Swarmed hands it what the skill says in the message's place (`skills.rs`).
    pub answers_to_own_skills: bool,
    /// Whether it is given Swarmed's own tool server as `swarmed` alone. Any other agent is given
    /// it under a name of this installation's own (`server_name.rs`).
    pub plain_server_name: bool,
}

impl Capabilities {
    /// What the default is, for a constant to start from.
    pub(crate) const NONE: Self = Self {
        hears_mid_turn: false,
        sends_to_background: false,
        remote_control: false,
        resumes_at_message: false,
        judges_in_auto: false,
        own_sign_in: false,
        opening_takes_command: false,
        never_given: &[],
        plans: false,
        in_auto: InAuto::AsksNothing,
        effort: false,
        fast: false,
        compact_window: false,
        reports_servers: false,
        answers_to_own_skills: false,
        plain_server_name: false,
    };

    /// Whether it is never given a variable of this name.
    pub(crate) fn never_gets(&self, variable: &str) -> bool {
        self.never_given
            .iter()
            .any(|start| variable.starts_with(start))
    }
}

/// An agent as a front end shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AgentInfo {
    /// What sessions refer to the agent by.
    pub id: String,
    /// The name to show.
    pub name: String,
    /// The models worth offering; for Claude Code, those of the main account. A session may
    /// also name one that is not listed.
    pub models: Vec<ModelInfo>,
    /// What a session that leaves the model open runs on, as the agent describes it: Claude
    /// Code's `default` entry for the main account, for "Default model"'s tooltip and
    /// efforts. `None` where the agent says nothing of it.
    pub model_default: Option<ModelInfo>,
    /// Every named account's models, where each account has its own: Claude Code's alone, read or
    /// the four aliases until they are (`claude_models.rs`), empty for any other agent.
    pub account_models: BTreeMap<String, ModelList>,
    /// What a session that leaves the model open runs on, where Swarmed decides that and not
    /// the agent: the first of `models`, for an agent whose own default is not one to go by
    /// and whose own configuration names none.
    pub default_model: Option<String>,
    /// What it can do that not every agent can.
    pub capabilities: Capabilities,
    /// How its account's usage is shown, if it can be read: it has a usage reader
    /// (`account_usage/readers.rs`). The core decides it from its readers by the agent's id,
    /// whatever is given here.
    pub usage: Option<UsageShown>,
}

/// One entry of `agents.toml`: an ACP agent and how to start it. A key it does not know is
/// read past and named (`lenient`), never a reason to leave the agent out.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
struct AgentConfig {
    /// The name to show; defaults to the entry's key.
    name: Option<String>,
    /// The agent's executable.
    command: String,
    /// The arguments that put it into ACP mode, such as `["acp"]`.
    #[serde(default)]
    args: Vec<String>,
    /// Extra environment variables for the agent.
    #[serde(default)]
    env: BTreeMap<String, String>,
    /// Model names to offer for it. For an agent whose default Swarmed decides
    /// (`picks_first`), the first is that default.
    #[serde(default)]
    models: Vec<String>,
    /// Whether to give it the MCP servers the other agents have. On unless set to false.
    shared_mcp_servers: Option<bool>,
    /// The name that setting had while only Claude Code's servers were shared. Swarmed wrote
    /// `false` here for agents with a list of their own, which now get what they lack, so it
    /// is read past: a file written then must still load.
    #[serde(rename = "claude_code_mcp_servers")]
    _before: Option<bool>,
}

/// Whether a session on agent `id` that leaves the model open runs on the first model its
/// entry lists (`defaults_to_first_listed`). Not where the agent's own configuration names a
/// model ([`OwnConfig::model_named`](crate::own_config::OwnConfig::model_named)): that is its
/// default, and Swarmed picks none.
pub(crate) fn picks_first(id: &str, paths: &Paths) -> bool {
    let named = || own_config(id).and_then(|config| config.model_named(paths));
    defaults_to_first_listed(id) && named().is_none()
}

/// The agents by id, each with the backend that runs it.
#[derive(Debug, Clone)]
pub(crate) struct Agents(BTreeMap<String, Agent>);

#[derive(Debug, Clone)]
struct Agent {
    info: AgentInfo,
    backend: Arc<dyn AgentBackend>,
    /// Whether sessions on it are given the MCP servers of the other agents that it lacks.
    gets_shared_mcp_servers: bool,
    /// Whether it comes from `agents.toml`, and goes when that file is read again without it.
    from_file: bool,
    /// The program that has to be on this machine for the agent to start, if Swarmed knows it.
    program: Option<PathBuf>,
}

/// The entries of `agents.toml` that can be read, with what could not, said for the user;
/// `None` if the text is not TOML at all.
fn entries_in(text: &str) -> Option<(BTreeMap<String, AgentConfig>, Problems)> {
    let table = text.parse::<toml::Table>().ok()?;
    let (mut entries, mut problems) = lenient::entries::<AgentConfig>(table);
    if entries.remove(CLAUDE).is_some() {
        problems.push(format!(
            "`{CLAUDE}` is built in and cannot be redefined, so that entry is left out."
        ));
    }
    Some((entries, problems))
}

/// What of `agents.toml`'s `text` cannot be understood, said for the user.
fn problems_in_text(text: &str) -> Problems {
    if let Some((_, problems)) = entries_in(text) {
        return problems;
    }
    let meanwhile = "Its agents are not offered until it is fixed; Claude Code is.";
    let error = text.parse::<toml::Table>().err();
    error.map_or_else(Vec::new, |error| {
        vec![lenient::not_toml(text, &error, meanwhile)]
    })
}

/// What of the `agents.toml` at `path` cannot be understood, said for the user.
pub(crate) fn problems_in(path: &Path) -> Result<Problems> {
    Ok(problems_in_text(
        &lenient::read_if_there(path)?.unwrap_or_default(),
    ))
}

/// Whether `program` can be started: the file it names if it names a path, else a file of
/// that name in one of `dirs`.
fn is_installed(program: &Path, dirs: &[PathBuf]) -> bool {
    if program.components().count() > 1 {
        return program.is_file();
    }
    dirs.iter().any(|dir| dir.join(program).is_file())
}

fn claude_info() -> AgentInfo {
    AgentInfo {
        id: CLAUDE.to_string(),
        name: "Claude Code".to_string(),
        models: claude_fallback().models,
        model_default: None,
        account_models: BTreeMap::new(),
        default_model: None,
        capabilities: agent_setup::capabilities(CLAUDE),
        usage: account_usage::shown(CLAUDE, "Claude Code"),
    }
}

impl Agents {
    /// Claude Code on `claude`, and nothing else.
    pub(crate) fn only_claude(claude: Arc<dyn AgentBackend>) -> Self {
        let agent = Agent {
            info: claude_info(),
            backend: claude,
            gets_shared_mcp_servers: true,
            from_file: false,
            program: None,
        };
        Self(BTreeMap::from([(CLAUDE.to_string(), agent)]))
    }

    /// Claude Code plus the ACP agents in `agents.toml`, if that file exists. What of the file
    /// cannot be understood is left out (`problems_in` says what): it never keeps Swarmed from
    /// starting.
    pub(crate) fn load(paths: &Paths) -> Result<Self> {
        let mut agents = Self::only_claude(Arc::new(ClaudeBackend::default()));
        agents.reload(paths)?;
        Ok(agents)
    }

    /// Reads `agents.toml` again: the agents it listed before are replaced by the ones it lists
    /// now. Claude Code and agents registered directly stay as they are. An entry that cannot
    /// be read is left out, and a file that is not TOML leaves everything as it was; what that
    /// was is returned, said for the user. The agents' own configurations are read with it, for
    /// the model one of them names ([`picks_first`]).
    pub(crate) fn reload(&mut self, paths: &Paths) -> Result<Problems> {
        let text = lenient::read_if_there(&paths.agents_config())?.unwrap_or_default();
        let Some((entries, problems)) = entries_in(&text) else {
            return Ok(problems_in_text(&text));
        };
        self.0.retain(|_, agent| !agent.from_file);
        for (id, entry) in entries {
            let first_listed = picks_first(&id, paths);
            self.add(id, entry, first_listed);
        }
        Ok(problems)
    }

    /// Adds an entry of the file. With `first_listed`, a session that leaves the model open
    /// runs on the first model the entry lists.
    fn add(&mut self, id: String, entry: AgentConfig, first_listed: bool) {
        let name = entry.name.unwrap_or_else(|| id.clone());
        let default_model = entry.models.first().filter(|_| first_listed).cloned();
        let usage = account_usage::shown(&id, &name);
        let capabilities = agent_setup::capabilities(&id);
        let info = AgentInfo {
            id: id.clone(),
            name,
            models: entry
                .models
                .iter()
                .map(|model| model.as_str().into())
                .collect(),
            model_default: None,
            account_models: BTreeMap::new(),
            default_model: default_model.clone(),
            capabilities,
            usage,
        };
        let program = PathBuf::from(&entry.command);
        let backend = AcpBackend {
            program: entry.command.into(),
            args: entry.args,
            env: entry.env.into_iter().collect(),
            default_model,
            in_auto: capabilities.in_auto,
        };
        let agent = Agent {
            info,
            backend: Arc::new(backend),
            gets_shared_mcp_servers: entry.shared_mcp_servers.unwrap_or(true),
            from_file: true,
            program: Some(program),
        };
        self.0.insert(id, agent);
    }

    /// Registers an agent directly; how the tests add ones that are not in a file.
    pub(crate) fn insert(&mut self, info: AgentInfo, backend: Arc<dyn AgentBackend>) {
        let agent = Agent {
            info: AgentInfo {
                usage: account_usage::shown(&info.id, &info.name),
                ..info
            },
            backend,
            gets_shared_mcp_servers: true,
            from_file: false,
            program: None,
        };
        self.0.insert(agent.info.id.clone(), agent);
    }

    /// What agent `id` is called, if it is set up here.
    pub(crate) fn name(&self, id: &str) -> Option<String> {
        self.0.get(id).map(|agent| agent.info.name.clone())
    }

    /// What agent `id` can do. Of one that is not set up here, such as a session's whose entry was
    /// taken out of `agents.toml`, what is known of it all the same. So where there is no
    /// [`Core`](crate::Core) to have this from, `agent_setup::capabilities` says the same.
    pub(crate) fn capabilities(&self, id: &str) -> Capabilities {
        let known = || agent_setup::capabilities(id);
        let agent = self.0.get(id);
        agent.map_or_else(known, |agent| agent.info.capabilities)
    }

    pub(crate) fn infos(&self) -> Vec<AgentInfo> {
        // The default one first, the rest by id.
        let (default, others): (Vec<_>, Vec<_>) = self
            .0
            .values()
            .partition(|agent| agent.info.id == DEFAULT_AGENT);
        default
            .into_iter()
            .chain(others)
            .map(|agent| agent.info.clone())
            .collect()
    }

    /// The agents a session can be started on here and now: those whose program is found, by
    /// its path or by its name in one of `dirs`. One that is configured but not installed
    /// could only fail, so it is not offered. The default one first, the rest by id.
    pub(crate) fn available(&self, dirs: &[PathBuf]) -> Vec<AgentInfo> {
        let installed = |info: &AgentInfo| {
            let program = self
                .0
                .get(&info.id)
                .and_then(|agent| agent.program.as_ref());
            program.is_none_or(|program| is_installed(program, dirs))
        };
        self.infos().into_iter().filter(installed).collect()
    }

    fn agent(&self, id: &str) -> Result<&Agent> {
        self.0
            .get(id)
            .ok_or_else(|| Error::AgentNotFound(id.to_string()))
    }

    /// What a session on this agent that leaves the model open runs on, if Swarmed decides it.
    pub(crate) fn default_model(&self, id: &str) -> Option<String> {
        self.0.get(id)?.info.default_model.clone()
    }

    /// The models agent `id` offers, as its menu lists them: none for an agent there is not.
    /// Claude Code's are its account's, which only the core knows (`Core::models_offered`):
    /// what is here for it is only the four aliases.
    pub(crate) fn models(&self, id: &str) -> &[ModelInfo] {
        self.0.get(id).map_or(&[], |agent| &agent.info.models)
    }

    pub(crate) fn backend(&self, id: &str) -> Result<Arc<dyn AgentBackend>> {
        Ok(Arc::clone(&self.agent(id)?.backend))
    }

    /// Whether sessions on this agent are given the MCP servers of the other agents.
    pub(crate) fn gets_shared_mcp_servers(&self, id: &str) -> Result<bool> {
        Ok(self.agent(id)?.gets_shared_mcp_servers)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::agent::{AgentCommand, AgentEvent, SessionSpec, Supervision};
    use crate::agent_setup::KNOWN;
    use crate::own_config::tests::paths_in;

    fn load(toml: &str) -> Result<Agents> {
        let dir = tempfile::tempdir()?;
        let paths = paths_in(dir.path());
        std::fs::write(paths.agents_config(), toml)?;
        Agents::load(&paths)
    }

    #[test]
    fn claude_is_always_there_and_listed_first() {
        let agents = load("[aaa]\ncommand = \"aaa\"\n").expect("loads");
        let ids: Vec<String> = agents.infos().into_iter().map(|info| info.id).collect();
        assert_eq!(ids, ["claude", "aaa"]);
        assert!(agents.backend("claude").is_ok());
        assert!(matches!(agents.backend("nope"), Err(Error::AgentNotFound(id)) if id == "nope"));
    }

    #[test]
    fn an_entry_describes_how_to_start_an_acp_agent() {
        let agents = load(
            r#"
[opencode]
name = "OpenCode"
command = "opencode"
args = ["acp"]
models = ["openrouter/openai/gpt-5.6"]
[opencode.env]
OPENCODE_CONFIG = "/tmp/x"
"#,
        )
        .expect("loads");
        let info = agents.infos().pop().expect("two agents");
        assert_eq!((info.name.as_str(), info.models.len()), ("OpenCode", 1));
    }

    /// Whoever has a `Core` asks the agents, and whoever has none asks the table, so the two say
    /// the same of every agent, one the user set up by hand among them, and of one that is not set
    /// up here.
    #[test]
    fn every_agent_can_do_here_what_the_table_of_known_agents_says() {
        let ids = || KNOWN.iter().map(|agent| agent.id).chain(["goose"]);
        let entries: Vec<String> = ids()
            .filter(|id| *id != CLAUDE)
            .map(|id| format!("[{id}]\ncommand = \"{id}\"\n"))
            .collect();
        let agents = load(&entries.concat()).expect("loads");
        let infos = agents.infos();
        for id in ids() {
            let info = infos.iter().find(|info| info.id == id).expect("is there");
            assert_eq!(info.capabilities, agent_setup::capabilities(id), "{id}");
            assert_eq!(
                agents.capabilities(id),
                agent_setup::capabilities(id),
                "{id}"
            );
        }
        assert_eq!(infos.len(), ids().count());

        let none_set_up = load("").expect("loads");
        assert!(none_set_up.name("codex").is_none());
        for id in ids().chain(["gone"]) {
            let can = none_set_up.capabilities(id);
            assert_eq!(can, agent_setup::capabilities(id), "{id}");
        }
        assert!(none_set_up.capabilities("codex").effort);
        assert_eq!(none_set_up.capabilities("gone"), Capabilities::default());
    }

    /// Whether the user is asked about a command the agent `id` wants to run in Auto, where its
    /// entry runs the scripted agent of the integration tests, which reports no modes.
    async fn asked_about_in_auto(id: &str) -> bool {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_acp_agent.py");
        let entry = format!("[{id}]\ncommand = \"python3\"\nargs = [{script:?}]\n");
        let agents = load(&entry).expect("loads");
        let spec = SessionSpec {
            cwd: std::env::temp_dir(),
            supervision: Supervision::Auto,
            ..SessionSpec::default()
        };
        let backend = agents.backend(id).expect("is there");
        let mut handle = backend.start(spec).expect("starts");
        let run = AgentCommand::UserMessage("run: ls".into());
        handle.commands.send(run).expect("listens");
        let mut asked = None;
        while asked.is_none() {
            let next = tokio::time::timeout(Duration::from_secs(10), handle.events.recv());
            asked = match next.await.expect("in time").expect("goes on") {
                AgentEvent::PermissionRequest { .. } => Some(true),
                AgentEvent::ToolResult { .. } => Some(false),
                _ => None,
            };
        }
        asked == Some(true)
    }

    /// By the id of the entry alone, whatever command it runs.
    #[tokio::test]
    async fn an_entry_under_the_id_of_an_agent_known_to_ask_in_auto_is_asked_about_there() {
        assert!(asked_about_in_auto("cursor").await);
        assert!(asked_about_in_auto("codex").await);
        assert!(!asked_about_in_auto("opencode").await);
        assert!(!asked_about_in_auto("goose").await);
    }

    #[test]
    fn only_openrouter_agents_and_cursor_default_to_the_first_listed() {
        // Cursor's own default is the model last chosen anywhere; the others keep theirs.
        let agents = load(
            "[opencode]\ncommand = \"opencode\"\nmodels = [\"openrouter/a/one\", \"openrouter/b/two\"]\n\
             [codex]\ncommand = \"codex-acp\"\nmodels = [\"gpt-x\", \"gpt-y\"]\n\
             [cursor]\ncommand = \"cursor-agent\"\nmodels = [\"auto-smart\", \"gpt-5.5\"]\n\
             [antigravity]\ncommand = \"agy\"\nmodels = [\"gemini-a\", \"gemini-b\"]\n\
             [grok]\ncommand = \"grok\"\nmodels = [\"grok-a\", \"grok-b\"]\n\
             [bare]\ncommand = \"opencode\"\n",
        )
        .expect("loads");
        let defaults: Vec<(String, Option<String>)> = agents
            .infos()
            .into_iter()
            .map(|info| (info.id, info.default_model))
            .collect();
        assert_eq!(
            defaults,
            [
                ("claude".to_string(), None),
                ("antigravity".to_string(), None),
                ("bare".to_string(), None),
                ("codex".to_string(), None),
                ("cursor".to_string(), Some("auto-smart".to_string())),
                ("grok".to_string(), None),
                ("opencode".to_string(), Some("openrouter/a/one".to_string())),
            ]
        );
    }

    #[test]
    fn a_model_named_in_opencodes_own_configuration_stays_its_default() {
        let dir = tempfile::tempdir().expect("folder");
        let paths = paths_in(dir.path());
        std::fs::write(
            paths.agents_config(),
            "[opencode]\ncommand = \"opencode\"\nmodels = [\"openrouter/a/one\"]\n",
        )
        .expect("writes");
        let default_model = |agents: &Agents| agents.default_model("opencode");

        let mut agents = Agents::load(&paths).expect("loads");
        assert_eq!(default_model(&agents), Some("openrouter/a/one".to_string()));

        // The user chose a model there: it is OpenCode's default, and Swarmed picks none.
        let own = "{ // mine\n \"model\": \"anthropic/claude\" }";
        std::fs::create_dir(&paths.opencode_config_dir).expect("folder");
        std::fs::write(paths.opencode_config_dir.join("opencode.jsonc"), own).expect("writes");
        agents.reload(&paths).expect("reloads");
        assert_eq!(default_model(&agents), None);
    }

    #[test]
    fn every_agent_gets_the_shared_mcp_servers_unless_told_not_to() {
        // The setting's earlier name is read past, whatever it says.
        let agents = load(
            "[a]\ncommand = \"a\"\nclaude_code_mcp_servers = false\n\
             [b]\ncommand = \"b\"\nshared_mcp_servers = false\n",
        );
        let gets = |id: &str| {
            agents
                .as_ref()
                .ok()
                .and_then(|agents| agents.gets_shared_mcp_servers(id).ok())
        };
        assert_eq!(
            (gets("a"), gets("b"), gets("claude")),
            (Some(true), Some(false), Some(true))
        );
    }

    #[test]
    fn a_missing_file_means_only_claude_and_what_cannot_be_read_costs_only_itself() {
        let missing = Agents::load(&paths_in(Path::new("/nonexistent"))).expect("loads");
        assert_eq!(missing.infos().len(), 1);

        // A misspelt entry, a redefined Claude Code and a key from a newer Swarmed: the rest
        // is still offered, and each is said.
        let text = "[x]\ncomand = \"typo\"\n[claude]\ncommand = \"other\"\n\
                    [good]\ncommand = \"good\"\ncolour = \"red\"\n";
        let agents = load(text).expect("loads");
        let ids: Vec<String> = agents.infos().into_iter().map(|info| info.id).collect();
        assert_eq!(ids, ["claude", "good"]);
        assert!(agents.backend("claude").is_ok());
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("agents.toml");
        std::fs::write(&path, text).expect("writes");
        let problems = problems_in(&path).expect("reads");
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("`x` could not be read"))
        );
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("`good.colour`"))
        );
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("`claude` is built in"))
        );
    }

    #[test]
    fn a_file_that_is_not_toml_leaves_the_agents_as_they_were() {
        let dir = tempfile::tempdir().expect("temp dir");
        let paths = paths_in(dir.path());
        let path = paths.agents_config();
        std::fs::write(&path, "[a]\ncommand = \"a\"\n").expect("writes");
        let mut agents = Agents::load(&paths).expect("loads");
        std::fs::write(&path, "[a\ncommand = \"a\"\n").expect("writes");
        let problems = agents.reload(&paths).expect("reloads");
        assert!(problems[0].contains("not TOML (line 1"), "{problems:?}");
        assert_eq!(agents.infos().len(), 2);
        // Opened that way, Swarmed starts with Claude Code alone.
        assert_eq!(Agents::load(&paths).expect("loads").infos().len(), 1);
    }
}
