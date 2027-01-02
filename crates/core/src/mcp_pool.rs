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
//! What an agent has by name is not what others are given of it ([`OwnConfig`]): a server the
//! user has not approved in it counts as had, and is nobody's to hand on.
//!
//! Claude Code's servers are read from the files of the account it runs on (`accounts.rs`): a
//! Claude Code session's from its own account's, so that it is given nothing by a name it
//! has. Sessions of other agents take Claude Code's servers from the main account's, the
//! user's own sign-in. Whoever starts the session says which ([`Where`]).
//!
//! An agent that takes a server handed to it in place of its own can also be handed back some of
//! its own, pointed at the task's browser or simulator ([`hand_back`]).
//!
//! [`OwnConfig`]: crate::own_config::OwnConfig

use std::collections::{BTreeMap, BTreeSet};

use crate::mcp::McpServer;
use crate::own_config::{Where, own_config, own_configs};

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

/// What a session on `agent` is given of the other agents' servers, each read from its agent's
/// own configuration as it is now. One whose files Swarmed does not read counts as having none.
pub(crate) fn shared_mcp_servers(agent: &str, at: Where<'_>) -> Vec<McpServer> {
    let has = own_config(agent).map_or_else(BTreeSet::new, |config| config.mcp_names(at));
    // Its own are left out of the pool, so they are not read for it either.
    let others = own_configs().iter().filter(|config| config.id() != agent);
    let sources = others.map(|config| (config.id(), config.mcp_servers(at)));
    pooled(agent, sources.collect(), &has)
}

/// Adds to `servers`, which a session on `agent` is given, those of the agent's own it may be
/// handed back ([`OwnConfig::mcp_handed_back`](crate::own_config::OwnConfig::mcp_handed_back))
/// and `wanted` takes, to take the place of its own. One of a name `servers` has already is left.
pub(crate) fn hand_back(
    agent: &str,
    at: Where<'_>,
    wanted: impl Fn(&McpServer) -> bool,
    servers: &mut Vec<McpServer>,
) {
    let own = own_config(agent).map_or_else(Vec::new, |config| config.mcp_handed_back(at));
    let taken = |server: &McpServer| servers.iter().any(|known| known.name == server.name);
    let own: Vec<McpServer> = own
        .into_iter()
        .filter(|server| wanted(server) && !taken(server))
        .collect();
    servers.extend(own);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::mcp::McpTransport;
    use crate::paths::Paths;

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

    /// What a session on `agent` is given, in a repository with no servers of its own.
    fn shared(paths: &Paths, agent: &str) -> Vec<McpServer> {
        let claude = paths.main_claude();
        shared_mcp_servers(
            agent,
            Where {
                paths,
                repo: &paths.data_dir.join("repo"),
                worktree: Some(&paths.data_dir.join("worktree")),
                claude: &claude,
            },
        )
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
        let names = |agent: &str| -> Vec<String> {
            let servers = shared(&paths, agent);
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
        let given = |agent: &str| -> Vec<(String, String)> {
            let servers = shared(&paths, agent);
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
