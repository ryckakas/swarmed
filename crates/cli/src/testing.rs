//! What tests of more than one command need.

use std::path::Path;
use std::sync::Arc;

use swarmed_core::agent::FakeBackend;
use swarmed_core::{Core, Paths};

/// A core on data of its own in `root`, that never asks Tailscale and listens on loopback alone.
pub(crate) fn core_on(root: &Path) -> Core {
    let paths = Paths {
        data_dir: root.join("data"),
        worktrees_root: root.join("worktrees"),
        claude_config: root.join("claude.json"),
        codex_config: root.join("codex.toml"),
        opencode_config_dir: root.join("opencode"),
        grok_config: root.join("grok/config.toml"),
        cursor_mcp: root.join("cursor/mcp.json"),
        chrome_caches: None,
    };
    let mut core = Core::with_backend(paths, Arc::new(FakeBackend::default())).expect("opens");
    core.set_remote_loopback_only();
    core
}
