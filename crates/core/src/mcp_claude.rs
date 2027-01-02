//! Claude Code's own MCP servers and skills, read from its files, never changed.
//!
//! Where they are is in the readers this one is made of: the user's and the repository's servers
//! in `mcp.rs`, the plugins' in `mcp_plugins.rs`. What is there depends on more than the folder
//! of the program: on the repository, the worktree, and the account whose files are read
//! ([`Where`]). Which of them it is depends on what is asked, and the answers are never to be
//! mixed up:
//!
//! - **what it has** ([`OwnConfig::mcp_names`]): every server of the repository's `.mcp.json`,
//!   approved or not. Claude Code reads that file itself and asks the user about it, so it is
//!   given no second server by a name that is in there. Names only;
//! - **what is shown of it** ([`OwnConfig::mcp_views`]): the servers of its configuration as its
//!   files have them ([`Written`]), with nothing filled in from the environment. Where no session
//!   asks there is no worktree, and so no repository's file to read;
//! - **what others are given of it** ([`OwnConfig::mcp_servers`]), and **what it is handed back
//!   itself** ([`OwnConfig::mcp_handed_back`]): of the repository's, only what the user approved
//!   in Claude Code. The file is the branch author's, and a server in it is a command to run: an
//!   agent handed one starts it without the question Claude Code would have asked. One that is not
//!   approved is not even read, so that nothing of the environment is filled into it.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::Value;

use crate::agent_setup::known;
use crate::agent_upkeep::updating::is_on;
use crate::agents::CLAUDE;
use crate::mcp::{self, McpServer, McpTransport, Written};
use crate::mcp_own::{McpServerView, quoted};
use crate::mcp_plugins;
use crate::own_config::{OwnConfig, Registered, Where};
use crate::paths::Paths;
use crate::repolore::Registration;
use crate::skills::{PLUGINS, REPO_CLAUDE};

/// What a front end knows Claude Code's servers and skills by. It is defined by the agent's id,
/// since `skill_folders` in `skills.rs` takes an agent's id as the origin of its skills.
///
/// It is compared with the origin of a skill or a server, never with an agent: what one can do is
/// asked of its `Capabilities`. The test `asks_by_id.rs` cannot see a comparison with it.
pub(crate) const ORIGIN: &str = CLAUDE;

/// Claude Code, whose servers and skills are in the files of an account, in its plugins and in
/// the repository it works in.
pub(crate) struct ClaudeCode;

impl OwnConfig for ClaudeCode {
    fn id(&self) -> &'static str {
        CLAUDE
    }

    fn name(&self) -> &'static str {
        "Claude Code"
    }

    fn mcp_place(&self) -> &'static str {
        "Claude Code's own servers"
    }

    /// Those of its configuration. Its plugins' are not among them: Claude Code says itself what
    /// became of them, by names of its own.
    fn mcp_views(&self, at: Where<'_>) -> Vec<McpServerView> {
        configured(at).iter().map(view_of).collect()
    }

    /// The repository's whether or not the user approved them, and its plugins', by the names
    /// they have there.
    fn mcp_names(&self, at: Where<'_>) -> BTreeSet<String> {
        let plugins = mcp_plugins::plugin_servers(&at.claude.home);
        let plugins = plugins.into_iter().map(|server| server.name);
        let configured = configured(at);
        let configured = configured.iter().map(|server| server.name().to_string());
        configured.chain(plugins).collect()
    }

    /// What is configured goes before the plugins', and a plugin's of a name that is configured
    /// too stays in. The pool keeps the first of a name, so the configured one is handed on. But
    /// Claude Code starts both, and whoever looks for a server by what it runs has to see the
    /// plugin's as well (`builtin_mcp::repolore_use`).
    fn mcp_servers(&self, at: Where<'_>) -> Vec<McpServer> {
        let mut servers = approved(at);
        servers.extend(mcp_plugins::plugin_servers(&at.claude.home));
        servers
    }

    /// Those it starts without asking, by the names it starts them under: one handed back under
    /// its own name takes the place of its own.
    fn mcp_handed_back(&self, at: Where<'_>) -> Vec<McpServer> {
        let mut servers = approved(at);
        let plugins = mcp_plugins::plugin_servers_as_claude_code_names_them(&at.claude.home);
        servers.extend(plugins);
        servers
    }

    /// The user's own, then those of every folder, whichever repository they were registered in,
    /// then its plugins'.
    fn mcp_registered(&self, at: Where<'_>) -> Vec<Registered> {
        let own = mcp::claude_code_servers_anywhere(&at.claude.config).into_iter();
        let own = own.map(|(folder, server)| match folder {
            None => Registered {
                scope: "user",
                place: self.mcp_place().to_string(),
                server,
            },
            Some(folder) => Registered {
                scope: "local",
                place: format!("Claude Code's servers for {folder}"),
                server,
            },
        });
        let plugins = mcp_plugins::plugin_servers(&at.claude.home).into_iter();
        let plugins = plugins.map(|server| Registered {
            scope: "plugin",
            place: "Claude Code's plugins".to_string(),
            server,
        });
        own.chain(plugins).collect()
    }

    /// The user's own, by its name, and a plugin installed for the user. Any other belongs to a
    /// folder, where the command would not run.
    fn mcp_removal(&self, said: &Registration) -> Option<Vec<String>> {
        let name = said.name.as_str();
        match said.scope.as_str() {
            "user" => {
                let words = ["claude", "mcp", "remove", name, "--scope", "user"];
                Some(words.map(String::from).to_vec())
            }
            "plugin" => plugin_removal(said),
            _ => None,
        }
    }

    fn skill_folders(&self, at: Where<'_>) -> Vec<PathBuf> {
        vec![at.claude.home.join("skills")]
    }

    /// Its own, its plugins' and the repository's in the folder it reads; not those of the
    /// folders several agents share.
    fn reads_skills(&self, origin: &str) -> bool {
        matches!(origin, ORIGIN | PLUGINS | REPO_CLAUDE)
    }

    /// Its `settings.json`, if the `env` there turns updates off: Claude Code sets those variables
    /// for itself as it starts. The main account's, whose program every account runs.
    fn holds_updates(&self, paths: &Paths) -> Option<PathBuf> {
        let file = paths.claude_home().join("settings.json");
        let text = std::fs::read_to_string(&file).ok()?;
        let settings: Value = serde_json::from_str(&text).ok()?;
        let env = settings.get("env")?;
        let set = |name: &&str| match env.get(name) {
            Some(Value::String(value)) => is_on(value),
            Some(value) => is_on(&value.to_string()),
            None => false,
        };
        let names = known(self.id()).ok()?.updates_off;
        names.iter().any(set).then_some(file)
    }
}

/// Every server of its configuration, the repository's whether or not the user approved it: for
/// its name and to be shown, never to be handed to an agent.
fn configured(at: Where<'_>) -> Vec<Written> {
    mcp::claude_code_servers(&at.claude.config, at.repo, at.worktree)
}

/// The servers of its configuration that it starts without asking, which an agent may be handed.
fn approved(at: Where<'_>) -> Vec<McpServer> {
    mcp::claude_code_servers_to_share(at.claude, at.repo, at.worktree)
}

/// A server as a front end shows it: as written, and what it is given in secret by its names
/// alone.
fn view_of(server: &Written) -> McpServerView {
    let (kind, target, secrets) = match server.transport() {
        McpTransport::Stdio { command, args, env } => {
            let words = std::iter::once(command).chain(args);
            let line: Vec<String> = words.map(|word| quoted(word)).collect();
            ("stdio", line.join(" "), env)
        }
        McpTransport::Http { url, headers } => ("http", url.clone(), headers),
    };
    McpServerView {
        name: server.name().to_string(),
        origin: ORIGIN.to_string(),
        kind: kind.to_string(),
        target,
        secrets: secrets.keys().cloned().collect(),
        enabled: true,
        status: None,
    }
}

/// repolore's command that uninstalls the plugin bringing `said`, if it has the six words of
/// `claude plugin uninstall <id> --scope <scope>`, for the plugin the registration is named
/// after (`plugin:<plugin>:<server>`). Its exact shape is for `builtin_mcp.rs`'s `remover` to
/// hold.
fn plugin_removal(said: &Registration) -> Option<Vec<String>> {
    let argv = said.remove_command()?;
    let [_, _, _, id, _, _] = argv.as_slice() else {
        return None;
    };
    let plugin = id.split('@').next().unwrap_or_default();
    let named = said.name.starts_with(&format!("plugin:{plugin}:"));
    named.then_some(argv)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use serde_json::json;

    use super::*;
    use crate::own_config::tests::paths_in;

    fn write(path: &Path, value: &Value) {
        std::fs::create_dir_all(path.parent().expect("has a folder")).expect("creates");
        std::fs::write(path, value.to_string()).expect("writes");
    }

    /// A program and an address, each with a variable that is set and one that is not.
    fn with_variables(whose: &str) -> Value {
        json!({
            format!("{whose} program"): {
                "command": "${HOME}/tool",
                "args": ["--in", "${HOME}", "${SWARMED_NO_SUCH_VARIABLE:-a b}"],
                "env": { "ROOT": "${HOME}" },
            },
            format!("{whose} site"): {
                "type": "http",
                "url": "https://site.test${HOME}/${SWARMED_NO_SUCH_VARIABLE:-a b}",
                "headers": { "X-Root": "${HOME}" },
            },
        })
    }

    #[test]
    fn claude_codes_servers_are_listed_as_its_files_have_them() {
        let dir = tempfile::tempdir().expect("temp dir");
        let paths = paths_in(dir.path());
        let claude = paths.main_claude();
        let (repo, worktree) = (dir.path().join("repo"), dir.path().join("worktree"));
        let config = json!({
            "mcpServers": with_variables("user's"),
            "projects": { repo.to_string_lossy(): { "mcpServers": with_variables("folder's") } },
        });
        write(&claude.config, &config);
        let branch = json!({ "mcpServers": with_variables("branch's") });
        write(&worktree.join(".mcp.json"), &branch);
        let approved = json!({ "enableAllProjectMcpServers": true });
        write(&claude.home.join("settings.json"), &approved);
        let at = Where {
            paths: &paths,
            repo: &repo,
            worktree: Some(&worktree),
            claude: &claude,
        };

        let program = "${HOME}/tool --in ${HOME} \"${SWARMED_NO_SUCH_VARIABLE:-a b}\"";
        let site = "https://site.test${HOME}/${SWARMED_NO_SUCH_VARIABLE:-a b}";
        let listed = ClaudeCode.mcp_views(at);
        let listed: Vec<(&str, &str, &str)> = listed
            .iter()
            .map(|view| (&*view.name, &*view.target, &*view.secrets[0]))
            .collect();
        assert_eq!(
            listed,
            [
                ("branch's program", program, "ROOT"),
                ("branch's site", site, "X-Root"),
                ("folder's program", program, "ROOT"),
                ("folder's site", site, "X-Root"),
                ("user's program", program, "ROOT"),
                ("user's site", site, "X-Root"),
            ]
        );

        // An agent is handed the same ones filled in.
        let home = std::env::var("HOME").expect("HOME is set");
        let program = McpTransport::Stdio {
            command: format!("{home}/tool"),
            args: vec!["--in".into(), home.clone(), "a b".into()],
            env: BTreeMap::from([("ROOT".into(), home.clone())]),
        };
        let site = McpTransport::Http {
            url: format!("https://site.test{home}/a b"),
            headers: BTreeMap::from([("X-Root".into(), home)]),
        };
        let handed: Vec<McpTransport> = ClaudeCode
            .mcp_servers(at)
            .into_iter()
            .map(|server| server.transport)
            .collect();
        let both = [program, site];
        assert_eq!(handed, [both.clone(), both.clone(), both].concat());
    }
}
