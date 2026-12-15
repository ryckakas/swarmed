//! One pool of MCP servers for every agent.
//!
//! Each agent keeps a list of its own and knows nothing of the others'. Swarmed reads them
//! all when a session starts and gives the session's agent the ones it lacks, so a server
//! set up in one agent works in all of them. Nothing is copied into an agent's files, and a
//! server added to one is there for the next session of any.
//!
//! An agent is never given a server by a name it already has, switched on or off: it would
//! refuse the second, and one the user switched off there is off for a reason.
//!
//! Claude Code's servers are read from the files of the account it runs on (`accounts.rs`): a
//! Claude Code session's from its own account's, so that it is given nothing by a name it
//! has. Sessions of other agents take Claude Code's servers from the main account's, the
//! user's own sign-in.

use std::collections::{BTreeMap, BTreeSet};

use std::path::Path;

use crate::agents::CLAUDE;
use crate::mcp::{self, McpServer};
use crate::mcp_plugins;
use crate::own_config::{own_config, own_configs};
use crate::paths::{ClaudeDirs, Paths};

/// The servers of one agent, by the id that agent goes by.
pub(crate) type Source = (&'static str, Vec<McpServer>);

/// What a session on `agent` is given out of `sources`: every server of another agent whose
/// name is not among those the agent `has`. Where two agents name a server alike, the one
/// earlier in `sources` has it.
pub(crate) fn pooled(agent: &str, sources: Vec<Source>, has: &BTreeSet<String>) -> Vec<McpServer> {
    let mut by_name: BTreeMap<String, McpServer> = BTreeMap::new();
    let others = sources.into_iter().filter(|(origin, _)| *origin != agent);
    for server in others.flat_map(|(_, servers)| servers) {
        if !has.contains(&server.name) {
            by_name.entry(server.name.clone()).or_insert(server);
        }
    }
    by_name.into_values().collect()
}

impl Paths {
    /// What a session on `agent` in `worktree` of the repository at `repo` is given of the
    /// other agents' servers, each read from its agent's own configuration as it is now:
    /// Claude Code's from its files in `claude`, the session's account's for a Claude Code
    /// session and the main account's for any other.
    pub(crate) fn shared_mcp_servers(
        &self,
        agent: &str,
        (repo, worktree): (&Path, &Path),
        claude: &ClaudeDirs,
    ) -> Vec<McpServer> {
        // Claude Code reads the repository's `.mcp.json` itself and asks the user about it.
        // What it has counts whole, so that it is given no second server of a name; what
        // the others are given of it is only what the user approved there.
        let configured = if agent == CLAUDE {
            mcp::claude_code_servers(&claude.config, repo, worktree)
        } else {
            mcp::claude_code_servers_to_share(claude, repo, worktree)
        };
        let claude = claude_code_servers(claude, configured);
        let name = |server: &McpServer| server.name.clone();
        let has = if agent == CLAUDE {
            claude.iter().map(name).collect()
        } else {
            own_config(agent).map_or_else(BTreeSet::new, |config| config.mcp_names(self))
        };
        let others = own_configs().iter();
        let others = others.map(|config| (config.id(), config.mcp_servers(self)));
        let sources = std::iter::once((CLAUDE, claude)).chain(others).collect();
        pooled(agent, sources, &has)
    }
}

/// Claude Code's own servers for a session in `worktree` of the repository at `repo`, read
/// from its files in `claude`, by the names it starts them under: the user's, those of the
/// repository's it was allowed to start, and its plugins'. One it would ask about first is
/// not among them: handed over under its name, it would start without that question.
pub(crate) fn claude_code_own_servers(
    claude: &ClaudeDirs,
    repo: &Path,
    worktree: &Path,
) -> Vec<McpServer> {
    let mut own = mcp::claude_code_servers_to_share(claude, repo, worktree);
    own.extend(mcp_plugins::plugin_servers_as_claude_code_names_them(
        &claude.home,
    ));
    own
}

/// Claude Code's servers: the ones its plugins in `claude` bring, and the ones `configured`,
/// which go before a plugin's of the same name.
fn claude_code_servers(claude: &ClaudeDirs, configured: Vec<McpServer>) -> Vec<McpServer> {
    let mut servers = mcp_plugins::plugin_servers(&claude.home);
    servers.retain(|plugin| configured.iter().all(|server| server.name != plugin.name));
    servers.extend(configured);
    servers
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::McpTransport;

    fn server(name: &str, command: &str) -> McpServer {
        McpServer {
            name: name.to_string(),
            transport: McpTransport::Stdio {
                command: command.to_string(),
                args: vec![],
                env: BTreeMap::new(),
            },
        }
    }

    fn sources() -> Vec<Source> {
        vec![
            (
                "claude",
                vec![server("docs", "claude"), server("both", "claude")],
            ),
            (
                "codex",
                vec![server("tracker", "codex"), server("both", "codex")],
            ),
            ("opencode", vec![server("files", "opencode")]),
        ]
    }

    fn given(agent: &str, has: &[&str]) -> Vec<(String, String)> {
        let has = has.iter().map(ToString::to_string).collect();
        let command = |server: McpServer| match server.transport {
            McpTransport::Stdio { command, .. } => (server.name, command),
            McpTransport::Http { url, .. } => (server.name, url),
        };
        pooled(agent, sources(), &has)
            .into_iter()
            .map(command)
            .collect()
    }

    fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        let owned = |(name, command): &(&str, &str)| (name.to_string(), command.to_string());
        pairs.iter().map(owned).collect()
    }

    #[test]
    fn an_agent_with_none_of_its_own_gets_them_all_and_the_first_of_a_name() {
        assert_eq!(
            given("antigravity", &[]),
            pairs(&[
                ("both", "claude"),
                ("docs", "claude"),
                ("files", "opencode"),
                ("tracker", "codex")
            ])
        );
    }

    #[test]
    fn an_agent_gets_what_the_others_have_and_it_lacks() {
        // Codex has `both` and `tracker` itself, and one more that it switched off.
        assert_eq!(
            given("codex", &["both", "tracker", "files"]),
            pairs(&[("docs", "claude")])
        );
        assert_eq!(
            given("claude", &["docs", "both"]),
            pairs(&[("files", "opencode"), ("tracker", "codex")])
        );
    }

    fn paths_in(dir: &Path) -> Paths {
        Paths {
            data_dir: dir.join("data"),
            worktrees_root: dir.join("worktrees"),
            claude_config: dir.join("claude.json"),
            codex_config: dir.join("codex.toml"),
            opencode_config_dir: dir.join("opencode"),
            grok_config: dir.join("grok/config.toml"),
            cursor_mcp: dir.join("cursor/mcp.json"),
            chrome_caches: None,
        }
    }

    #[test]
    fn grok_is_given_claude_codes_servers_and_none_it_has_itself() {
        let dir = tempfile::tempdir().expect("temp dir");
        let paths = paths_in(dir.path());
        let claude = serde_json::json!({ "mcpServers": {
            "playwright": { "command": "npx", "args": ["@playwright/mcp"] },
            "docs": { "command": "claude-docs" },
        }});
        std::fs::write(&paths.claude_config, claude.to_string()).expect("writes");
        // Grok has `docs` itself, switched off, and one more of its own.
        let grok = "[mcp_servers.docs]\ncommand = \"grok-docs\"\nenabled = false\n\n\
                    [mcp_servers.search]\nurl = \"https://example.com/mcp\"\n";
        std::fs::create_dir_all(dir.path().join("grok")).expect("dir");
        std::fs::write(&paths.grok_config, grok).expect("writes");
        let (repo, worktree) = (dir.path().join("repo"), dir.path().join("worktree"));
        let names = |agent: &str| -> Vec<String> {
            let servers = paths.shared_mcp_servers(agent, (&repo, &worktree), &paths.main_claude());
            servers.into_iter().map(|server| server.name).collect()
        };
        // Claude Code's servers reach it from the pool, but for the name it has.
        assert_eq!(names("grok"), ["playwright"]);
        // What Grok has switched on goes to the others.
        assert_eq!(names("claude"), ["search"]);
        assert_eq!(names("codex"), ["docs", "playwright", "search"]);
    }

    #[test]
    fn cursor_is_given_none_it_has_itself_and_the_others_get_cursors() {
        let dir = tempfile::tempdir().expect("temp dir");
        let paths = paths_in(dir.path());
        let claude = serde_json::json!({ "mcpServers": {
            "playwright": { "command": "npx", "args": ["@playwright/mcp"] },
            "docs": { "command": "claude-docs" },
        }});
        std::fs::write(&paths.claude_config, claude.to_string()).expect("writes");
        // Cursor has `docs` too, an address without a type, and one over server-sent events.
        let cursor = serde_json::json!({ "mcpServers": {
            "docs": { "command": "cursor-docs" },
            "tracker": { "url": "https://example.com/mcp" },
            "events": { "type": "sse", "url": "https://example.com/sse" },
        }});
        std::fs::create_dir_all(dir.path().join("cursor")).expect("dir");
        std::fs::write(&paths.cursor_mcp, cursor.to_string()).expect("writes");
        let (repo, worktree) = (dir.path().join("repo"), dir.path().join("worktree"));
        let given = |agent: &str| -> Vec<(String, String)> {
            let servers = paths.shared_mcp_servers(agent, (&repo, &worktree), &paths.main_claude());
            let target = |server: McpServer| match server.transport {
                McpTransport::Stdio { command, .. } => (server.name, command),
                McpTransport::Http { url, .. } => (server.name, url),
            };
            servers.into_iter().map(target).collect()
        };
        // Claude Code's reach it, but for the name it has.
        assert_eq!(given("cursor"), pairs(&[("playwright", "npx")]));
        // What Cursor has goes to the others, but for the one they could not be given.
        assert_eq!(
            given("claude"),
            pairs(&[("tracker", "https://example.com/mcp")])
        );
        // Where both name a server alike, Claude Code's is the one handed on.
        assert_eq!(
            given("grok"),
            pairs(&[
                ("docs", "claude-docs"),
                ("playwright", "npx"),
                ("tracker", "https://example.com/mcp"),
            ])
        );
    }
}
