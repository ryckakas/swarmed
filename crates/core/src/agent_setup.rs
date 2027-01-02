//! Setting up agents: seeing whether one is installed, installing it, and, for agents other
//! than Claude Code, writing its entry in `agents.toml`, so that nobody has to edit that file
//! by hand.
//!
//! Only agents listed in [`KNOWN`] can be set up from here. Each is installed by a command a
//! front end shows the user before it is run. Signing in to an agent's account is never done
//! from here: that stays between the user and the agent's own program.
//!
//! Where Swarmed decides what a session that picks no model runs on (`picks_first`), that
//! default is the first model in the agent's entry. The user chooses it by moving another to
//! the front (`agent_default_model`), and reading the agent's models again (`model_sources.rs`)
//! keeps it there while the agent still offers it. It has no key of its own, so that a Swarmed of
//! another version sharing the data directory reads the same default from the same file.

use std::ffi::OsStr;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::Serialize;
use tokio::process::Command;
use toml::{Table, Value};

use crate::Core;
use crate::agent::{InAuto, KEPT_FROM_CLAUDE};
use crate::agent_upkeep::AgentUpkeep;
use crate::agent_upkeep::updating::{Updates, Version};
use crate::agents::{Agents, CLAUDE, Capabilities, picks_first};
use crate::claude_models::PerAccount;
use crate::error::{Error, Result};
use crate::hooks::{self, OutputSink};
use crate::model_sources::{KnownSource, Picked, ToldByAgent};
use crate::shellenv;
use crate::whole_file;

/// An agent Swarmed knows how to install and start.
pub(crate) struct Known {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    /// One sentence on what it is for.
    about: &'static str,
    /// The executable to look for.
    pub(crate) program: &'static str,
    /// The ways of installing it that Swarmed can bring up to date (`agent_upkeep.rs`), the one its
    /// program came by told by where that really is.
    pub(crate) updates: &'static [Updates],
    /// The variables that turn its own updates off, wherever Swarmed's environment has them.
    pub(crate) updates_off: &'static [&'static str],
    /// Programs that decide which models it offers besides its own, each looked for like it and
    /// none of them needed: its models are read again when one changes.
    pub(crate) beside: &'static [&'static str],
    /// The files of a repository that it sets up MCP servers from, which are looked at before a
    /// session on it starts there (`repo_servers.rs`): none for an agent that has Swarmed's tools
    /// under their plain name (`Capabilities::plain_server_name`).
    repo_servers: &'static [&'static str],
    /// The arguments that put it into ACP mode.
    args: &'static [&'static str],
    /// The environment variables it is started with, written into its `agents.toml` entry,
    /// where the user can change them.
    pub(crate) env: &'static [(&'static str, &'static str)],
    /// What installs it.
    install: Install,
    /// Where the models offered for it come from (`model_sources.rs`).
    pub(crate) models: &'static dyn KnownSource,
    /// Whether a session that leaves the model open is started on the first model listed for
    /// it, as one whose source says so always is (`defaults_to_first_listed`).
    first_listed: bool,
    /// What it can do that not every agent can ([`capabilities`]), which front ends are told with
    /// the agent (`AgentInfo`).
    ///
    /// Each entry says what its `in_auto` is known from: what was seen, or what its makers say.
    /// What one that asks sends is shown in Auto whatever modes it reports, since a later
    /// version can name them differently (`allows_unasked` in `agent/acp.rs`): so this stays
    /// true of it.
    capabilities: Capabilities,
    /// How the user gets it to act on their account, once it is installed.
    sign_in: &'static str,
    /// Whether it is the agent Swarmed runs by itself, with no entry in `agents.toml`.
    pub(crate) built_in: bool,
}

/// How an agent gets onto this machine.
enum Install {
    /// A Homebrew formula.
    Brew(&'static str),
    /// The agent's own installer, as its makers document it.
    Script(&'static str),
}

impl Install {
    /// The command as the user would type it.
    fn shown(&self) -> String {
        match self {
            Self::Brew(formula) => format!("brew install {formula}"),
            Self::Script(command) => (*command).to_string(),
        }
    }
}

pub(crate) const KNOWN: &[Known] = &[
    Known {
        id: CLAUDE,
        name: "Claude Code",
        about: "Anthropic's coding agent, on your Claude subscription. What sessions run on \
                unless you choose otherwise.",
        program: "claude",
        updates: &[
            Updates::itself(".local/share/claude/versions", &["update"], Version::InPath),
            Updates::cask("Caskroom/claude-code", "claude-code"),
            Updates::cask("Caskroom/claude-code@latest", "claude-code@latest"),
        ],
        updates_off: &["DISABLE_AUTOUPDATER", "DISABLE_UPDATES"],
        beside: &[],
        repo_servers: &[],
        args: &[],
        env: &[],
        install: Install::Script("curl -fsSL https://claude.ai/install.sh | bash"),
        models: &PerAccount,
        first_listed: false,
        capabilities: Capabilities {
            hears_mid_turn: true,
            sends_to_background: true,
            remote_control: true,
            resumes_at_message: true,
            judges_in_auto: true,
            own_sign_in: true,
            opening_takes_command: true,
            never_given: KEPT_FROM_CLAUDE,
            plans: true,
            // By its documentation: its auto mode decides what is safe and brings the rest to the
            // user.
            in_auto: InAuto::Asks,
            effort: true,
            compact_window: true,
            reports_servers: true,
            answers_to_own_skills: true,
            plain_server_name: true,
            ..Capabilities::NONE
        },
        sign_in: "To sign in, run `claude` in a terminal once and follow /login. Swarmed uses \
                  that login and never sees it.",
        built_in: true,
    },
    Known {
        id: "codex",
        name: "Codex",
        about: "OpenAI's coding agent, on your ChatGPT plan or an OpenAI API key.",
        program: "codex-acp",
        updates: &[Updates::formula("Cellar/codex-acp", "codex-acp")],
        updates_off: &[],
        // The Codex CLI, which the adapter does without: it carries a Codex of its own. Both keep
        // the models OpenAI offers the account in `~/.codex`, and a newer one is told of more.
        beside: &["codex"],
        repo_servers: &[".codex/config.toml"],
        args: &[],
        env: &[],
        install: Install::Brew("codex-acp"),
        models: &ToldByAgent,
        first_listed: false,
        capabilities: Capabilities {
            // It runs in its mode `agent`, which its adapter (codex-acp) describes as "Only ask for
            // actions detected as potentially unsafe". That is its word: no trial has seen it ask.
            in_auto: InAuto::Asks,
            effort: true,
            fast: true,
            ..Capabilities::NONE
        },
        sign_in: "To sign in, run `codex login` in a terminal once. Without the Codex CLI, \
                  `codex-acp login` does the same.",
        built_in: false,
    },
    Known {
        id: "opencode",
        name: "OpenCode",
        about: "An open-source coding agent that runs models from OpenRouter and other providers.",
        program: "opencode",
        updates: &[Updates::formula(
            "Cellar/opencode-v2",
            "anomalyco/tap/opencode-v2",
        )],
        updates_off: &["OPENCODE_DISABLE_AUTOUPDATE"],
        beside: &[],
        repo_servers: &[
            "opencode.json",
            "opencode.jsonc",
            ".opencode/opencode.json",
            ".opencode/opencode.jsonc",
        ],
        args: &["acp"],
        env: &[],
        install: Install::Brew("anomalyco/tap/opencode-v2"),
        models: &Picked(&[
            "openrouter/openai/gpt-6.2-sol",
            "openrouter/google/gemini-3.8-flash",
            "openrouter/anthropic/claude-sonnet-5.5",
        ]),
        first_listed: false,
        capabilities: Capabilities {
            // It has no mode `agent` or `auto`, so Swarmed allows every request in Auto
            // (`allows_unasked` in `agent/acp.rs`).
            in_auto: InAuto::AsksNothing,
            ..Capabilities::NONE
        },
        sign_in: "It uses the API keys stored in Settings.",
        built_in: false,
    },
    Known {
        id: "antigravity",
        name: "Antigravity",
        about: "Google's coding agent, on your Google account: free, Google AI Pro or Ultra.",
        program: "agy",
        updates: &[Updates::itself(
            ".local/bin/agy",
            &["update"],
            Version::Asked,
        )],
        updates_off: &["AGY_CLI_DISABLE_AUTO_UPDATE"],
        beside: &[],
        repo_servers: &[".agents/mcp_config.json", ".agent/mcp_config.json"],
        args: &["acp"],
        env: &[],
        install: Install::Script("curl -fsSL https://antigravity.google/cli/install.sh | bash"),
        models: &ToldByAgent,
        first_listed: false,
        capabilities: Capabilities {
            // It has a mode `auto`, but was never seen to ask in it (pull request 142), and with
            // `toolPermission` at `always-proceed` in its own settings it never does.
            in_auto: InAuto::AsksNothing,
            effort: true,
            ..Capabilities::NONE
        },
        sign_in: "To sign in, run `agy` in a terminal once and sign in with Google. Versions \
                  before 1.5 cannot be run from here: `agy update` brings it up to date.",
        built_in: false,
    },
    Known {
        id: "grok",
        name: "Grok Build",
        about: "xAI's coding agent, on your Grok sign-in.",
        program: "grok",
        updates: &[Updates::itself(
            ".grok/downloads",
            &["update"],
            Version::Asked,
        )],
        updates_off: &["GROK_DISABLE_AUTOUPDATER"],
        beside: &[],
        // `--no-leader` keeps one process per session, even with Grok's leader mode turned on.
        repo_servers: &[".grok/config.toml", ".mcp.json", ".cursor/mcp.json"],
        args: &["--no-auto-update", "agent", "--no-leader", "stdio"],
        env: &[
            // Its own reviewer would otherwise decide what runs unasked, and never ask. This
            // holds back Grok's own auto setting, and marks an entry that is to ask: what Claude
            // Code's settings say of that is undone in Ask and Plan by `have_it_ask` in
            // `agent/acp.rs`.
            ("GROK_AUTO_PERMISSION_MODE", "false"),
        ],
        install: Install::Script("curl -fsSL https://x.ai/cli/install.sh | bash"),
        models: &ToldByAgent,
        first_listed: false,
        capabilities: Capabilities {
            // It has no modes at all, so Swarmed allows every request in Auto, as for OpenCode.
            in_auto: InAuto::AsksNothing,
            effort: true,
            ..Capabilities::NONE
        },
        sign_in: "To sign in, run `grok login` in a terminal once. An xAI API key is not \
                  enough: sessions run on that sign-in.",
        built_in: false,
    },
    Known {
        id: "cursor",
        name: "Cursor",
        about: "Cursor's coding agent, on your Cursor plan.",
        // Never `agent`, its other name: Grok Build installs an `agent` too, which may come
        // first on the `PATH`.
        program: "cursor-agent",
        // Never with `--channel`, which would move the user to another line of versions.
        updates: &[Updates::itself(
            ".local/share/cursor-agent/versions",
            &["update"],
            Version::InPath,
        )],
        updates_off: &[],
        beside: &[],
        repo_servers: &[".cursor/mcp.json"],
        args: &["acp"],
        env: &[],
        install: Install::Script("curl https://cursor.com/install -fsS | bash"),
        models: &ToldByAgent,
        // Cursor starts on the model last chosen in any of its windows or sessions; the first
        // it lists is Auto, whose id differs from one account to another.
        first_listed: true,
        capabilities: Capabilities {
            plans: true,
            // It runs in its mode `agent` in Ask and Auto alike, and Swarmed shows every request it
            // sends. Seen live in Ask, with Cursor 2026.11.22 (pull request 590): it asks before
            // shell commands, and its file edits go through unasked. Auto had no live run of its
            // own, but Cursor is told the same in both.
            in_auto: InAuto::Asks,
            effort: true,
            fast: true,
            ..Capabilities::NONE
        },
        sign_in: "To sign in, run `cursor-agent login` in a terminal once, or store a Cursor \
                  API key in Settings, under API keys. `agent login` may reach Grok Build's \
                  `agent` instead.",
        built_in: false,
    },
];

/// Where OpenRouter lists its models. Public: asking needs no key and sends nothing of ours.
const OPENROUTER_MODELS: &str = "https://openrouter.ai/api/v1/models";

/// An agent that can be set up, and how far along it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AgentSetup {
    /// What sessions refer to the agent by.
    pub id: String,
    /// The name to show.
    pub name: String,
    /// One sentence on what it is for.
    pub about: String,
    /// Where its executable was found, if it is installed.
    pub installed: Option<PathBuf>,
    /// Whether `agents.toml` has an entry for it, so sessions can run on it.
    pub configured: bool,
    /// The models offered for it.
    pub models: Vec<String>,
    /// What a session on it that picks no model runs on, where Swarmed decides that: the first
    /// of `models`, which the user chooses (`agent_default_model`). `None` where the agent's
    /// own default is used.
    pub default_model: Option<String>,
    /// The command that installs it, to show before it is run.
    pub install_command: String,
    /// How the user signs in to it, which is never done from Swarmed.
    pub sign_in: String,
    /// Whether it is Claude Code, which needs no setting up beyond being installed and lists its
    /// models itself.
    pub built_in: bool,
    /// Where its models come from (`model_sources.rs`): `built_in` (the agent lists them for each
    /// account), `openrouter` (the user picks from OpenRouter's list) or `agent` (the agent itself
    /// is asked, for one list).
    pub model_source: String,
    /// How Swarmed keeps it up to date by itself, and how that last went.
    pub upkeep: AgentUpkeep,
}

/// What sessions on a known agent are started with, as `agents.toml` has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Runs {
    /// The program, where it is.
    pub(crate) program: PathBuf,
    /// Whether it is a command of the user's own rather than the program Swarmed looks for.
    pub(crate) custom: bool,
    pub(crate) args: Vec<String>,
    pub(crate) env: Vec<(String, String)>,
}

impl Runs {
    /// `agent`'s own program, found at `program`, as Swarmed sets it up: with the arguments and
    /// variables it writes into a new entry.
    pub(crate) fn set_up(agent: &Known, program: PathBuf) -> Self {
        Self {
            args: agent.args.iter().map(ToString::to_string).collect(),
            env: owned(agent.env),
            ..Self::found(program)
        }
    }

    /// The agent's own program, found at `program`, on its own.
    pub(crate) fn found(program: PathBuf) -> Self {
        Self {
            program,
            custom: false,
            args: vec![],
            env: vec![],
        }
    }

    /// What `entry`, an agent's in `agents.toml`, starts in place of `agent`'s own program, which
    /// may be a command of the user's own. `None` if its command is not there.
    fn of(agent: &Known, entry: &Table, dirs: &[PathBuf]) -> Option<Self> {
        let command = Path::new(entry.get("command")?.as_str()?);
        let program = if command.components().count() > 1 {
            Some(command.to_path_buf()).filter(|path| path.is_file())
        } else {
            find_program(command.to_str()?, dirs)
        };
        let args = entry.get("args").and_then(Value::as_array);
        let args = args.into_iter().flatten().filter_map(Value::as_str);
        let env = entry.get("env").and_then(Value::as_table);
        let env = env.into_iter().flatten();
        let env = env.filter_map(|(name, value)| Some((name.clone(), value.as_str()?.into())));
        Some(Self {
            program: program?,
            custom: command.file_name() != Some(OsStr::new(agent.program)),
            args: args.map(String::from).collect(),
            env: env.collect(),
        })
    }
}

/// Whether a session on agent `id` that leaves the model open runs on the first model listed
/// for it rather than on the agent's own default. So for an agent whose models the user picks
/// from OpenRouter: with no model named in its own configuration, OpenCode's default is
/// whichever model OpenRouter added last, which may be one the user's account is not allowed,
/// or one no good at using tools. Whether its configuration names one is the caller's to ask.
/// And so for an agent marked `first_listed`, such as Cursor, whose own default is whatever
/// was chosen last anywhere.
pub(crate) fn defaults_to_first_listed(id: &str) -> bool {
    let picked = |agent: &&Known| agent.first_listed || agent.models.first_is_default();
    KNOWN.iter().filter(picked).any(|agent| agent.id == id)
}

/// What agent `id` can do: the default for one the user set up by hand, of which nothing is known.
/// It goes by the id, so an entry of `agents.toml` that runs a command of the user's own under a
/// known one counts as that agent.
///
/// What is asked here is what has no [`Core`] at hand, or is called without one too. All else asks
/// the agents there are (`Agents::capabilities`), whose entries have theirs from here.
pub(crate) fn capabilities(id: &str) -> Capabilities {
    let known = KNOWN.iter().find(|agent| agent.id == id);
    known.map_or(Capabilities::NONE, |agent| agent.capabilities)
}

/// What agent `id` does in Auto with what it does not find safe. An agent the user set up by hand
/// counts as one that asks nothing: nothing is known of it.
///
/// Both that go by it have it from the same entry: what a paired device may choose
/// (`from_device.rs`), which asks here, and whether a request is shown in Auto (`allows_unasked` in
/// `agent/acp.rs`).
pub(crate) fn in_auto(id: &str) -> InAuto {
    capabilities(id).in_auto
}

/// The variables that turn an agent's own updates off, of every agent (`Known::updates_off`).
pub(crate) fn updates_off() -> impl Iterator<Item = &'static str> {
    KNOWN.iter().flat_map(|agent| agent.updates_off).copied()
}

/// The files of a repository that are looked at before a session on agent `id` starts there
/// (`Known::repo_servers`): none for an agent the user set up by hand, of which nothing is known.
pub(crate) fn repo_servers(id: &str) -> &'static [&'static str] {
    let known = KNOWN.iter().find(|agent| agent.id == id);
    known.map_or(&[], |agent| agent.repo_servers)
}

/// What agent `id` is called; its id, for one the user set up by hand.
pub(crate) fn name_of(id: &str) -> &str {
    let known = KNOWN.iter().find(|agent| agent.id == id);
    known.map_or(id, |agent| agent.name)
}

/// Whether a session on agent `id` can plan before it acts, so that one forked onto it from a
/// planning session keeps planning. Claude Code does, and Cursor; any other agent, and one
/// the user set up by hand, does not.
pub(crate) fn plans_first(id: &str) -> bool {
    capabilities(id).plans
}

pub(crate) fn known(id: &str) -> Result<&'static Known> {
    KNOWN
        .iter()
        .find(|agent| agent.id == id)
        .ok_or_else(|| Error::AgentNotFound(id.to_string()))
}

/// The first of `dirs` that holds an executable file called `program`.
pub(crate) fn find_program(program: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter()
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
}

/// Where programs are looked for: the `PATH`, then the places installers use.
pub(crate) fn default_tool_dirs() -> Vec<PathBuf> {
    tool_dirs_on(&shellenv::path())
}

/// The folders of `path`, then the places installers use.
fn tool_dirs_on(path: &OsStr) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::split_paths(path).collect();
    dirs.extend(shellenv::usual_dirs());
    dirs
}

/// Where a [`Core`] looks for programs, used as the list of folders it stands for.
#[derive(Debug)]
pub(crate) enum ToolDirs {
    /// These and no others.
    Chosen(Vec<PathBuf>),
    /// Those of [`default_tool_dirs`]. The shell may say its `PATH` only after the core was
    /// opened (`shellenv.rs`), and what is installed in its folders is found from then on.
    Default {
        meanwhile: Vec<PathBuf>,
        learned: OnceLock<Vec<PathBuf>>,
    },
}

impl ToolDirs {
    /// The folders, given the `PATH` the shell has said, if it has.
    fn given(&self, said: Option<&OsStr>) -> &[PathBuf] {
        match self {
            Self::Chosen(dirs) => dirs,
            Self::Default { meanwhile, learned } => {
                said.map_or(meanwhile, |path| learned.get_or_init(|| tool_dirs_on(path)))
            }
        }
    }
}

impl Default for ToolDirs {
    fn default() -> Self {
        Self::Default {
            meanwhile: default_tool_dirs(),
            learned: OnceLock::new(),
        }
    }
}

impl Deref for ToolDirs {
    type Target = [PathBuf];

    fn deref(&self) -> &[PathBuf] {
        self.given(shellenv::learned())
    }
}

/// `agents.toml` as a table; empty if there is no such file yet.
pub(crate) fn read_config(path: &Path) -> Result<Table> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Table::new()),
        Err(e) => return Err(e.into()),
    };
    toml::from_str(&text).map_err(|e| Error::Config {
        path: path.to_path_buf(),
        message: e.to_string(),
    })
}

/// The models `config`, `agents.toml` as a table, lists for agent `id`.
pub(crate) fn models_listed(config: &Table, id: &str) -> Vec<String> {
    let models = config.get(id).and_then(|entry| entry.get("models"));
    let models = models.and_then(Value::as_array).into_iter().flatten();
    let named = models.filter_map(Value::as_str);
    named.map(String::from).collect()
}

fn strings(values: &[String]) -> Value {
    Value::Array(values.iter().cloned().map(Value::String).collect())
}

/// `env`, names and values, as strings of their own.
fn owned(env: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = |(name, value): &(&str, &str)| ((*name).to_string(), (*value).to_string());
    env.iter().map(owned).collect()
}

/// Puts `env` into the `env` table of an agent's `entry`, each variable only where the entry
/// has none of that name: a value the user set there, and every other variable, is kept.
fn write_env(entry: &mut Table, env: &[(&str, &str)]) {
    if env.is_empty() {
        return;
    }
    let table = entry
        .entry("env")
        .or_insert_with(|| Value::Table(Table::new()));
    if !table.is_table() {
        *table = Value::Table(Table::new());
    }
    let Some(table) = table.as_table_mut() else {
        return;
    };
    for (name, value) in env {
        table
            .entry((*name).to_string())
            .or_insert_with(|| Value::String((*value).to_string()));
    }
}

/// `models` with `model` moved to the front, the others in their order; as they were if
/// `model` is not among them.
pub(crate) fn put_first(mut models: Vec<String>, model: &str) -> Vec<String> {
    if let Some(at) = models.iter().position(|listed| listed == model) {
        models[..=at].rotate_right(1);
    }
    models
}

/// The model ids in OpenRouter's answer, each with the prefix agents name the provider by.
fn openrouter_ids(answer: &str) -> Vec<String> {
    let parsed: serde_json::Value = serde_json::from_str(answer).unwrap_or_default();
    let models = parsed.get("data").and_then(serde_json::Value::as_array);
    let id = |model: &serde_json::Value| Some(format!("openrouter/{}", model.get("id")?.as_str()?));
    models.map_or_else(Vec::new, |models| models.iter().filter_map(id).collect())
}

/// Every model OpenRouter offers right now, named the way agents take them, for choosing from.
/// Asks OpenRouter's public list, with `curl`.
pub async fn openrouter_models() -> Result<Vec<String>> {
    let output = Command::new("curl")
        .args(["-fsS", "--max-time", "15", OPENROUTER_MODELS])
        .output()
        .await?;
    let models = openrouter_ids(&String::from_utf8_lossy(&output.stdout));
    if !output.status.success() || models.is_empty() {
        return Err(Error::Install {
            agent: "OpenRouter".to_string(),
            reason: "its list of models could not be read".to_string(),
        });
    }
    Ok(models)
}

impl Core {
    /// The agents that can be set up from here, with what is done for each.
    pub fn agent_setups(&self) -> Result<Vec<AgentSetup>> {
        let config = read_config(&self.paths.agents_config())?;
        Ok(KNOWN
            .iter()
            .map(|agent| self.setup_of(agent, &config))
            .collect())
    }

    /// Agent `id` as it can be set up from here, and how far along that is.
    pub fn agent_setup(&self, id: &str) -> Result<AgentSetup> {
        let agent = known(id)?;
        let config = read_config(&self.paths.agents_config())?;
        Ok(self.setup_of(agent, &config))
    }

    fn setup_of(&self, agent: &Known, config: &Table) -> AgentSetup {
        let entry = config.get(agent.id).and_then(Value::as_table);
        let models = models_listed(config, agent.id);
        let first_is_default = picks_first(agent.id, &self.paths);
        let installed = find_program(agent.program, &self.tool_dirs);
        AgentSetup {
            id: agent.id.to_string(),
            name: agent.name.to_string(),
            about: agent.about.to_string(),
            configured: entry.is_some() || (agent.built_in && installed.is_some()),
            installed,
            default_model: models.first().filter(|_| first_is_default).cloned(),
            models,
            install_command: agent.install.shown(),
            sign_in: agent.sign_in.to_string(),
            built_in: agent.built_in,
            model_source: agent.models.told().to_string(),
            upkeep: self.upkeep_of(agent, config),
        }
    }

    /// What sessions on `agent` are started with, by `config`, `agents.toml` as a table: `None`
    /// while it is not set up, or its program is not there. Claude Code needs no setting up.
    pub(crate) fn runs(&self, agent: &Known, config: &Table) -> Option<Runs> {
        if !agent.built_in {
            let entry = config.get(agent.id)?.as_table()?;
            return Runs::of(agent, entry, &self.tool_dirs);
        }
        find_program(agent.program, &self.tool_dirs).map(Runs::found)
    }

    /// The command that installs `agent`, as the shell is to run it.
    fn install_command(&self, agent: &Known) -> Result<String> {
        match agent.install {
            Install::Script(command) => Ok(command.to_string()),
            Install::Brew(formula) => {
                let brew = find_program("brew", &self.tool_dirs).ok_or_else(|| Error::Install {
                    agent: agent.name.to_string(),
                    reason: "Homebrew was not found; install the agent yourself, then come back"
                        .to_string(),
                })?;
                Ok(format!("'{}' install {formula}", brew.display()))
            }
        }
    }

    /// Installs a known agent, forwarding what the installer prints to `sink`, then writes its
    /// entry in `agents.toml`, if it needs one, so sessions can run on it at once.
    pub async fn agent_install(&self, id: &str, sink: OutputSink<'_>) -> Result<AgentSetup> {
        let agent = known(id)?;
        let failed = |reason: String| Error::Install {
            agent: agent.name.to_string(),
            reason,
        };
        let command = self.install_command(agent)?;
        hooks::run("install", &command, &std::env::temp_dir(), &[], sink)
            .await
            .map_err(|e| failed(e.to_string()))?;
        if find_program(agent.program, &self.tool_dirs).is_none() {
            return Err(failed(format!(
                "the installer finished, but `{}` is nowhere to be found",
                agent.program
            )));
        }
        self.set_up_installed(agent).await
    }

    /// What follows `agent`'s installer: its entry is written, if it needs one, and its models are
    /// read, where it has one list for everybody. Where each account has its own, its first
    /// session asks for it (`claude_models.rs`), which comes once somebody has signed in to it.
    /// The others have no such moment, and so are asked here.
    async fn set_up_installed(&self, agent: &'static Known) -> Result<AgentSetup> {
        let configured = self.agent_configure(agent.id, None)?;
        if !agent.models.per_account() {
            // Not being able to list its models yet, say before the user has signed in, is no
            // reason to call the install a failure.
            self.models_refresh(agent.id, None).await.ok();
        }
        // Nor is not being able to read again what was just set up.
        Ok(self.agent_setup(agent.id).unwrap_or(configured))
    }

    /// Makes `model` what a session on agent `id` that picks no model runs on, by listing it
    /// first: only for an agent whose default Swarmed decides (`AgentSetup::default_model`),
    /// and only a model offered for it. The other models keep their order.
    pub fn agent_default_model(&self, id: &str, model: &str) -> Result<AgentSetup> {
        let agent = known(id)?;
        let refused = |reason: String| Error::Install {
            agent: agent.name.to_string(),
            reason,
        };
        if !picks_first(agent.id, &self.paths) {
            return Err(refused(
                "a session that picks no model runs on its own default, which is not Swarmed's \
                 to choose"
                    .to_string(),
            ));
        }
        let config = read_config(&self.paths.agents_config())?;
        let models = self.setup_of(agent, &config).models;
        if !models.iter().any(|offered| offered == model) {
            return Err(refused(format!(
                "`{model}` is not among the models offered for it"
            )));
        }
        self.agent_configure(id, Some(put_first(models, model)))
    }

    /// Writes a known agent's entry in `agents.toml` and puts it to use: where its executable
    /// is, how to start it, and the models to offer, `models` if given, else the ones it has,
    /// else a few to start with. Anything else in the file is kept, except comments.
    pub fn agent_configure(&self, id: &str, models: Option<Vec<String>>) -> Result<AgentSetup> {
        let agent = known(id)?;
        let path = self.paths.agents_config();
        let mut config = read_config(&path)?;
        if agent.built_in {
            return Ok(self.setup_of(agent, &config));
        }
        let program = find_program(agent.program, &self.tool_dirs);
        // The whole path, since an app started from the Dock has a shorter `PATH` than a shell.
        let command = program.map_or_else(
            || agent.program.to_string(),
            |found| found.to_string_lossy().into_owned(),
        );
        let entry = config
            .entry(agent.id)
            .or_insert_with(|| Value::Table(Table::new()));
        let Some(entry) = entry.as_table_mut() else {
            return Err(Error::Config {
                path,
                message: format!("`{}` is not a table", agent.id),
            });
        };
        let args: Vec<String> = agent.args.iter().map(ToString::to_string).collect();
        let starting = agent.models.starting();
        // Written for agents with servers of their own while only Claude Code's were shared.
        entry.remove("claude_code_mcp_servers");
        entry.insert("name".into(), Value::String(agent.name.to_string()));
        entry.insert("command".into(), Value::String(command));
        entry.insert("args".into(), strings(&args));
        write_env(entry, agent.env);
        match models {
            Some(models) => drop(entry.insert("models".into(), strings(&models))),
            None => drop(entry.entry("models").or_insert_with(|| strings(&starting))),
        }
        self.write_agents(&path, &config)?;
        let setup = self.setup_of(agent, &config);
        Ok(setup)
    }

    /// Saves `agents.toml` and makes the running core use it.
    fn write_agents(&self, path: &Path, config: &Table) -> Result<()> {
        let text = toml::to_string(config).map_err(|e| Error::Config {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let header = "# Agents Swarmed can run besides Claude Code. Written from Settings; \
                      editing by hand is fine.\n\n";
        whole_file::write(path, &format!("{header}{text}"))?;
        self.reload_agents()
    }

    /// Reads `agents.toml` again, so a change to it takes effect without a restart. What of
    /// it could not be understood is left out and is the error, so whoever just changed the
    /// file hears it; the agents that could be read are in use either way.
    pub(crate) fn reload_agents(&self) -> Result<()> {
        let mut agents = self
            .agents
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let problems = Agents::reload(&mut agents, &self.paths)?;
        if problems.is_empty() {
            return Ok(());
        }
        Err(Error::Config {
            path: self.paths.agents_config(),
            message: problems.join(" "),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use serde_json::json;

    use super::*;
    use crate::agent::FakeBackend;
    use crate::agent_upkeep::tests::put;
    use crate::lock;
    use crate::own_config::tests::paths_in;

    #[test]
    fn programs_are_looked_for_in_the_shells_folders_once_it_has_said_them() {
        let said = OsStr::new("/late/bin:/usr/bin");
        let late = Path::new("/late/bin");
        let dirs = ToolDirs::default();
        assert!(!dirs.given(None).iter().any(|dir| dir == late));
        let given = dirs.given(Some(said));
        assert_eq!(given.first().map(PathBuf::as_path), Some(late));
        assert!(given.ends_with(&shellenv::usual_dirs()));
        // Folders that were chosen are the only ones, whatever the shell says.
        let chosen = ToolDirs::Chosen(vec![PathBuf::from("/chosen")]);
        assert_eq!(chosen.given(Some(said)), [PathBuf::from("/chosen")]);
    }

    #[test]
    fn a_program_is_found_in_the_first_directory_that_has_it() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (first, second) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir_all(&first).expect("dir");
        std::fs::create_dir_all(&second).expect("dir");
        std::fs::write(second.join("opencode"), "").expect("file");
        let dirs = [first.clone(), second.clone()];
        assert_eq!(
            find_program("opencode", &dirs),
            Some(second.join("opencode"))
        );
        assert_eq!(find_program("goose", &dirs), None);
        // A directory of that name is not a program.
        std::fs::create_dir(first.join("opencode")).expect("dir");
        assert_eq!(
            find_program("opencode", &dirs),
            Some(second.join("opencode"))
        );
    }

    /// A Claude Code that nobody is signed in to, which notes in `asked` the account it is asked for
    /// its models on.
    fn signed_out(asked: Arc<Mutex<Vec<Option<PathBuf>>>>) -> FakeBackend {
        FakeBackend::listing(move |account| {
            lock(&asked).push(account);
            Box::pin(std::future::ready(Err("not signed in".to_string())))
        })
    }

    /// Where agent `id` is, whether it is set up, and its models, once its installer is done.
    async fn installed(core: &Core, id: &str) -> (Option<PathBuf>, bool, Vec<String>) {
        let setup = core.set_up_installed(known(id).expect("known")).await;
        let setup = setup.expect("sets up");
        (setup.installed, setup.configured, setup.models)
    }

    #[tokio::test]
    async fn an_agent_just_installed_is_asked_for_its_models_but_not_claude_code() {
        let dir = tempfile::tempdir().expect("temp dir");
        let tools = dir.path().join("tools");
        let lists = r#"#!/bin/sh
read greeting
echo '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}'
read session
echo '{"jsonrpc":"2.0","id":2,"result":{"configOptions":[{"id":"model","options":[{"value":"gpt-a"}]}]}}'
"#;
        put(&tools.join("claude"), "#!/bin/sh\n");
        put(&tools.join("codex-acp"), lists);
        put(&tools.join("grok"), "#!/bin/sh\nexit 1\n");
        let asked = Arc::new(Mutex::new(Vec::new()));
        let claude = Arc::new(signed_out(Arc::clone(&asked)));
        let mut core = Core::with_backend(paths_in(dir.path()), claude).expect("opens");
        core.set_tool_dirs(vec![tools.clone()]);

        let claude = installed(&core, CLAUDE).await;
        assert_eq!(claude, (Some(tools.join("claude")), true, vec![]));
        assert_eq!(*lock(&asked), []);
        // Asked for it, it would have been.
        assert!(core.models_refresh(CLAUDE, None).await.is_err());
        assert_eq!(*lock(&asked), [None]);

        let codex = installed(&core, "codex").await;
        let told = vec!["gpt-a".to_string()];
        assert_eq!(codex, (Some(tools.join("codex-acp")), true, told));
        // One that lists none yet, say before the user has signed in, is installed all the same.
        let grok = installed(&core, "grok").await;
        assert_eq!(grok, (Some(tools.join("grok")), true, vec![]));
    }

    #[test]
    fn a_repository_s_servers_are_looked_at_for_each_agent_that_has_the_tools_by_another_name() {
        for agent in KNOWN {
            let plain = agent.capabilities.plain_server_name;
            assert_eq!(repo_servers(agent.id).is_empty(), plain, "{}", agent.id);
        }
        assert_eq!(repo_servers("mine"), [""; 0]);
    }

    /// All of it, so that a change to any is made on purpose. The UI offers by it an effort, a fast
    /// mode, plan mode, Auto and a compact window.
    #[test]
    fn each_known_agent_can_do_what_is_known_of_it_and_one_set_up_by_hand_nothing() {
        let none = Capabilities {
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
        let claude = Capabilities {
            hears_mid_turn: true,
            sends_to_background: true,
            remote_control: true,
            resumes_at_message: true,
            judges_in_auto: true,
            own_sign_in: true,
            opening_takes_command: true,
            never_given: &["ANTHROPIC_", "CLAUDE"],
            plans: true,
            in_auto: InAuto::Asks,
            effort: true,
            fast: false,
            compact_window: true,
            reports_servers: true,
            answers_to_own_skills: true,
            plain_server_name: true,
        };
        let codex = Capabilities {
            in_auto: InAuto::Asks,
            effort: true,
            fast: true,
            ..none
        };
        let cursor = Capabilities {
            plans: true,
            ..codex
        };
        let effort_alone = Capabilities {
            effort: true,
            ..none
        };
        let expected = [
            (CLAUDE, claude),
            ("codex", codex),
            ("opencode", none),
            ("antigravity", effort_alone),
            ("grok", effort_alone),
            ("cursor", cursor),
        ];
        assert!(
            KNOWN
                .iter()
                .map(|agent| agent.id)
                .eq(expected.map(|(id, _)| id))
        );
        for (id, can) in expected {
            assert_eq!(capabilities(id), can, "{id}");
        }
        for nothing in [capabilities("goose"), Capabilities::default()] {
            assert_eq!(nothing, none);
        }
    }

    /// By these names front ends read it (`Capabilities` in the UI's `api/types.ts`).
    #[test]
    fn front_ends_are_told_what_an_agent_can_do_by_the_names_it_has_here() {
        let told = |id: &str| serde_json::to_value(capabilities(id)).expect("serializes");
        assert_eq!(
            told(CLAUDE),
            json!({
                "hears_mid_turn": true,
                "sends_to_background": true,
                "remote_control": true,
                "resumes_at_message": true,
                "judges_in_auto": true,
                "own_sign_in": true,
                "opening_takes_command": true,
                "never_given": ["ANTHROPIC_", "CLAUDE"],
                "plans": true,
                "in_auto": "asks",
                "effort": true,
                "fast": false,
                "compact_window": true,
                "reports_servers": true,
                "answers_to_own_skills": true,
                "plain_server_name": true,
            })
        );
        let by_hand = told("goose");
        assert_eq!(by_hand["in_auto"], "asks_nothing");
        assert_eq!(by_hand["never_given"], json!([]));
    }

    #[test]
    fn only_claude_code_and_cursor_plan_before_they_act() {
        assert!(plans_first(CLAUDE));
        assert!(plans_first("cursor"));
        for id in ["codex", "opencode", "antigravity", "grok", "goose"] {
            assert!(!plans_first(id), "{id}");
        }
    }

    #[test]
    fn a_model_is_put_first_and_the_others_keep_their_order() {
        let models = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
        let listed = models(&["auto", "gpt", "grok", "gemini"]);
        assert_eq!(
            put_first(listed.clone(), "grok"),
            models(&["grok", "auto", "gpt", "gemini"])
        );
        assert_eq!(put_first(listed.clone(), "auto"), listed);
        assert_eq!(put_first(listed.clone(), "gone"), listed);
        assert_eq!(put_first(vec![], "grok"), Vec::<String>::new());
    }

    #[test]
    fn openrouter_models_are_named_with_their_provider_prefix() {
        let answer = r#"{"data":[{"id":"openai/gpt-6.2-sol","name":"x"},{"id":"x-ai/grok-4.7"},{"name":"no id"}]}"#;
        assert_eq!(
            openrouter_ids(answer),
            ["openrouter/openai/gpt-6.2-sol", "openrouter/x-ai/grok-4.7"]
        );
        assert_eq!(openrouter_ids("not json"), Vec::<String>::new());
    }
}
