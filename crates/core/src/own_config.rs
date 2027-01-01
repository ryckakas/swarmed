//! What Swarmed reads of each agent's own files: one [`OwnConfig`] per agent, in one registry.
//!
//! An agent keeps its own MCP servers and skills in files of its own, which Swarmed reads and
//! never writes: to show them, to give the other agents what this one has, and to give this one
//! nothing it would have twice. Whether the user turned its own updates off is read there too
//! (`agent_upkeep.rs`). Each agent whose files Swarmed reads has one implementation,
//! beside its reader (`mcp_codex.rs`, `mcp_opencode.rs`, `mcp_grok.rs`, `mcp_cursor.rs`),
//! listed in [`own_configs`]. Adding an agent of this kind is one more implementation and one
//! more line there; nothing else looks an agent up by its id for what is in its files.
//!
//! Claude Code is not here: what it has depends on the repository and the worktree, its plugins
//! and what the user approved in it, and it says what became of each server as it starts. It
//! stays the case of its own wherever it is read (`mcp_pool.rs`, `builtin_mcp.rs`,
//! `mcp_own.rs`, `skills.rs`). An agent with no implementation has no files Swarmed reads: it
//! is given every server of the others and reads the skills `skills::reads_by_default` says.
//!
//! What does not belong here is how an agent speaks: its modes, its effort, what it says of
//! usage and sub-agents. That is detected from what it says (`agent/acp.rs`), never looked up
//! by id, so that an agent the user added by hand gets it too.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::mcp::McpServer;
use crate::mcp_own::McpServerView;
use crate::paths::{ClaudeDirs, Paths};
use crate::repolore::Registration;
use crate::{mcp_codex, mcp_cursor, mcp_grok, mcp_opencode, skills};

/// What an agent's files are read for: a session's start, or a list no session asks for
/// ([`Where::nowhere`]). Most agents only need `paths`. Whoever builds one says which Claude
/// Code's files are meant, so that no reader can take the main account's for a session on
/// another (`accounts.rs`).
#[derive(Clone, Copy)]
pub(crate) struct Where<'a> {
    /// Where each agent keeps its own files.
    pub(crate) paths: &'a Paths,
    /// The top of the task's repository, or its worktree where it has none (`sessions.rs`).
    pub(crate) repo: &'a Path,
    /// Where the session works.
    pub(crate) worktree: &'a Path,
    /// Claude Code's files: those of the Claude Code a session starts, or the main account's
    /// where no session asks.
    pub(crate) claude: &'a ClaudeDirs,
}

impl<'a> Where<'a> {
    /// For what no session asks for: no repository and no worktree.
    pub(crate) fn nowhere(paths: &'a Paths, claude: &'a ClaudeDirs) -> Self {
        let none = Path::new("");
        Self {
            paths,
            repo: none,
            worktree: none,
            claude,
        }
    }
}

/// An agent whose own files Swarmed reads: where its MCP servers and its skills are.
pub(crate) trait OwnConfig: Sync {
    /// The agent's id, which front ends also know its servers and skills by.
    fn id(&self) -> &'static str;

    /// The agent's name, as it is shown.
    fn name(&self) -> &'static str;

    /// The place its servers are kept, as a sentence names it ("Codex's config.toml").
    fn mcp_place(&self) -> &'static str;

    /// Every server in its configuration, switched on or off, as a front end shows it.
    fn mcp_views(&self, at: Where<'_>) -> Vec<McpServerView>;

    /// The names of every server it has, switched on or off: none is given it again.
    fn mcp_names(&self, at: Where<'_>) -> BTreeSet<String> {
        let views = self.mcp_views(at);
        views.into_iter().map(|view| view.name).collect()
    }

    /// The servers it has switched on, as another agent is given them.
    fn mcp_servers(&self, at: Where<'_>) -> Vec<McpServer>;

    /// The command that takes out the server repolore's doctor lists as `said`, if it has one
    /// Swarmed may run. `builtin_mcp.rs` still runs only the shapes its `remover` knows.
    fn mcp_removal(&self, _said: &Registration) -> Option<Vec<String>> {
        None
    }

    /// The folders it keeps its skills in.
    fn skill_folders(&self, at: Where<'_>) -> Vec<PathBuf>;

    /// Whether it reads the skills of `origin` by itself, so that it need not be offered them.
    fn reads_skills(&self, origin: &str) -> bool {
        skills::reads_by_default(self.id(), origin)
    }

    /// The file in which the user turned its own updates off, if they did: Swarmed then leaves its
    /// program alone too (`agent_upkeep.rs`). `None` for an agent whose files have no such switch.
    fn holds_updates(&self, _paths: &Paths) -> Option<PathBuf> {
        None
    }

    /// The model its configuration has it run on when it is given none, if it names one: that is
    /// its default, and Swarmed picks none for it (`agents.rs`).
    fn model_named(&self, _paths: &Paths) -> Option<String> {
        None
    }
}

/// Every agent whose own files Swarmed reads. The order is the pool's: where two of them name a
/// server alike, the one earlier here has it.
static OWN_CONFIGS: &[&dyn OwnConfig] = &[
    &mcp_codex::Codex,
    &mcp_opencode::OpenCode,
    &mcp_grok::Grok,
    &mcp_cursor::Cursor,
];

/// Every agent whose own files Swarmed reads, in the pool's order.
pub(crate) fn own_configs() -> &'static [&'static dyn OwnConfig] {
    OWN_CONFIGS
}

/// The agent `id`, if Swarmed reads its own files.
pub(crate) fn own_config(id: &str) -> Option<&'static dyn OwnConfig> {
    own_configs()
        .iter()
        .copied()
        .find(|config| config.id() == id)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::agents::CLAUDE;

    #[test]
    fn each_agent_is_registered_once_and_under_no_origin_taken_otherwise() {
        let ids: Vec<&str> = own_configs().iter().map(|config| config.id()).collect();
        let unique: BTreeSet<&str> = ids.iter().copied().collect();
        assert_eq!(unique.len(), ids.len(), "{ids:?}");
        // Claude Code's and the shared skills folder's are no agent's of this kind.
        assert!(!ids.contains(&CLAUDE), "{ids:?}");
        assert!(!ids.contains(&skills::AGENTS), "{ids:?}");
        for id in ids {
            assert_eq!(own_config(id).map(OwnConfig::id), Some(id));
        }
        assert!(own_config(CLAUDE).is_none());
    }

    /// Every path Swarmed uses, in `dir`.
    pub(crate) fn paths_in(dir: &Path) -> Paths {
        Paths {
            data_dir: dir.to_path_buf(),
            worktrees_root: dir.join("worktrees"),
            claude_config: dir.join("claude.json"),
            codex_config: dir.join("codex.toml"),
            opencode_config_dir: dir.join("opencode"),
            grok_config: dir.join("grok.toml"),
            cursor_mcp: dir.join("cursor.json"),
            chrome_caches: None,
        }
    }

    #[test]
    fn updates_turned_off_in_an_agents_own_file_are_seen() {
        let dir = tempfile::tempdir().expect("temp dir");
        let paths = paths_in(dir.path());
        std::fs::create_dir(&paths.opencode_config_dir).expect("folder");
        let opencode = paths.opencode_config_dir.join("opencode.jsonc");
        let grok = paths.grok_config.clone();
        for config in own_configs() {
            assert_eq!(config.holds_updates(&paths), None, "{}", config.id());
        }
        for (id, file, text, held) in [
            (
                "opencode",
                &opencode,
                r#"{ "autoupdate": false } // mine"#,
                true,
            ),
            ("opencode", &opencode, r#"{ "autoupdate": "notify" }"#, true),
            ("opencode", &opencode, r#"{ "autoupdate": true }"#, false),
            ("opencode", &opencode, r#"{ "update": "disable" }"#, true),
            ("opencode", &opencode, r#"{ "update": "notify" }"#, true),
            // The newer name counts where both are there.
            (
                "opencode",
                &opencode,
                r#"{ "update": "auto", "autoupdate": false }"#,
                false,
            ),
            ("opencode", &opencode, r#"{ "model": "x" }"#, false),
            ("grok", &grok, "[cli]\nauto_update = false\n", true),
            ("grok", &grok, "[cli]\nauto_update = true\n", false),
            ("grok", &grok, "[cli]\nchannel = \"stable\"\n", false),
            ("grok", &grok, "not toml", false),
        ] {
            std::fs::write(file, text).expect("written");
            let config = own_config(id).expect("read by Swarmed");
            let expected = held.then(|| file.clone());
            assert_eq!(config.holds_updates(&paths), expected, "{text}");
        }
    }
}
