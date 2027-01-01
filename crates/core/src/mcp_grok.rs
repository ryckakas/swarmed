//! Grok Build's own MCP servers and skills, read from its configuration, never changed.
//!
//! Grok Build, xAI's agent, keeps its servers under `[mcp_servers.<name>]` in
//! `~/.grok/config.toml`, in Codex's shape with its headers under `headers`, and its skills in
//! `skills` beside that file. It reads the skills of Claude Code, its plugins and the folders
//! several agents share by itself, so it is offered none of those.
//!
//! It also loads, by itself, the servers in Claude Code's `~/.claude.json`, Cursor's
//! `mcp.json`, a repository's `.mcp.json` and its own project `.grok/config.toml`. A server
//! Swarmed hands it under the name of one of those takes that one's place, so the pool's
//! Claude Code and Cursor servers win over its own copies: the browser servers among them
//! pointed at the task's Chrome. What it loads by itself and is not handed again (a
//! repository's `.mcp.json`, `.grok/config.toml`, and those of Cursor's that `mcp_cursor.rs`
//! hands no agent) is its own doing, as its other settings are. Its
//! `GROK_CLAUDE_MCPS_ENABLED=false` would not do instead: it drops the `~/.claude.json` names
//! from what Swarmed hands it as well (tried with Grok Build 1.0.92).

use std::path::{Path, PathBuf};

use crate::mcp::McpServer;
use crate::mcp_claude;
use crate::mcp_codex::McpToml;
use crate::mcp_own::McpServerView;
use crate::own_config::{OwnConfig, Where};
use crate::paths::Paths;
use crate::skills::{AGENTS, PLUGINS, REPO_AGENTS, REPO_CLAUDE};

/// What a front end knows Grok Build's servers and skills by.
pub(crate) const ORIGIN: &str = "grok";

/// Where Grok Build's configuration keeps what a server sends over HTTP: only headers written
/// out.
const GROK_TOML: McpToml = McpToml {
    origin: ORIGIN,
    headers: "headers",
    env_headers: None,
    bearer_token_env: None,
};

/// Grok Build, whose servers are in its `config.toml` and whose skills are beside it.
pub(crate) struct Grok;

impl OwnConfig for Grok {
    fn id(&self) -> &'static str {
        ORIGIN
    }

    fn name(&self) -> &'static str {
        "Grok Build"
    }

    fn mcp_place(&self) -> &'static str {
        "Grok Build's config.toml"
    }

    fn mcp_views(&self, at: Where<'_>) -> Vec<McpServerView> {
        GROK_TOML.views(&at.paths.grok_config)
    }

    fn mcp_servers(&self, at: Where<'_>) -> Vec<McpServer> {
        GROK_TOML.servers(&at.paths.grok_config)
    }

    fn skill_folders(&self, at: Where<'_>) -> Vec<PathBuf> {
        let grok = at
            .paths
            .grok_config
            .parent()
            .unwrap_or_else(|| Path::new(""));
        vec![grok.join("skills")]
    }

    /// Its own, and Claude Code's, its plugins' and the shared folders', the user's and the
    /// repository's: it looks in all of them.
    fn reads_skills(&self, origin: &str) -> bool {
        matches!(
            origin,
            ORIGIN | mcp_claude::ORIGIN | PLUGINS | REPO_CLAUDE | AGENTS | REPO_AGENTS
        )
    }

    /// `auto_update = false` under `[cli]`.
    fn holds_updates(&self, paths: &Paths) -> Option<PathBuf> {
        let text = std::fs::read_to_string(&paths.grok_config).ok()?;
        let config: toml::Table = text.parse().ok()?;
        let updates = config.get("cli")?.get("auto_update")?.as_bool()?;
        (!updates).then(|| paths.grok_config.clone())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::mcp::McpTransport;
    use crate::repolore::Registration;

    #[test]
    fn grok_servers_are_read_with_their_headers_and_shown_without_their_values() {
        let dir = tempfile::tempdir().expect("temp dir");
        let paths = Paths {
            data_dir: dir.path().join("data"),
            worktrees_root: dir.path().join("worktrees"),
            claude_config: dir.path().join("claude.json"),
            codex_config: dir.path().join("codex.toml"),
            opencode_config_dir: dir.path().join("opencode"),
            grok_config: dir.path().join("grok/config.toml"),
            cursor_mcp: dir.path().join("cursor/mcp.json"),
            chrome_caches: None,
        };
        let claude = paths.main_claude();
        let at = Where::nowhere(&paths, &claude);
        let config = r#"
model = "grok-4.7"

[mcp_servers.tracker]
command = "npx"
args = ["-y", "tracker"]
[mcp_servers.tracker.env]
TRACKER_TOKEN = "sk-secret"

[mcp_servers.docs]
url = "https://example.com/mcp"
[mcp_servers.docs.headers]
Authorization = "Bearer sk-header"

[mcp_servers.off]
command = "off"
enabled = false
"#;
        std::fs::create_dir_all(dir.path().join("grok")).expect("dir");
        std::fs::write(&paths.grok_config, config).expect("writes");

        let views = Grok.mcp_views(at);
        let shown: Vec<(&str, &str, bool)> = views
            .iter()
            .map(|view| (view.name.as_str(), view.kind.as_str(), view.enabled))
            .collect();
        assert_eq!(
            shown,
            [
                ("docs", "http", true),
                ("off", "stdio", false),
                ("tracker", "stdio", true)
            ]
        );
        assert_eq!(views[0].secrets, ["Authorization"]);
        assert!(views.iter().all(|view| view.origin == "grok"));
        assert!(!format!("{views:?}").contains("sk-"));
        let names: Vec<String> = Grok.mcp_names(at).into_iter().collect();
        assert_eq!(names, ["docs", "off", "tracker"]);

        let servers = Grok.mcp_servers(at);
        let docs = McpTransport::Http {
            url: "https://example.com/mcp".into(),
            headers: BTreeMap::from([("Authorization".into(), "Bearer sk-header".into())]),
        };
        assert_eq!(servers.len(), 2);
        assert_eq!(servers[0].transport, docs);
        assert!(!format!("{servers:?}").contains("sk-"));
        assert_eq!(Grok.skill_folders(at), [dir.path().join("grok/skills")]);
        let said = Registration {
            scope: "user".into(),
            name: "docs".into(),
            ..Registration::default()
        };
        assert_eq!(Grok.mcp_removal(&said), None);
    }

    #[test]
    fn grok_reads_the_skills_of_claude_code_and_the_shared_folders_itself() {
        for origin in [
            "grok",
            "claude",
            "plugins",
            "repo-claude",
            "agents",
            "repo-agents",
        ] {
            assert!(Grok.reads_skills(origin), "{origin}");
        }
        for origin in ["codex", "opencode", "swarmed"] {
            assert!(!Grok.reads_skills(origin), "{origin}");
        }
    }
}
