//! The look at a repository's files before an agent starts there: names of MCP servers that begin
//! with `swarmed` are kept for Swarmed's own tools (`server_name.rs`).
//!
//! An agent sets up MCP servers from files of the repository it works in. Each of them that
//! `agent_setup.rs` lists for the agent (`Known::repo_servers`) is read as the session starts, and
//! where one sets up a server whose name begins so, in capitals or not, the session does not start
//! and the error says which file does ([`Error::ServerNameKept`]). None is listed for Claude Code,
//! nor for an agent the user set up by hand. The user's own files are not looked at.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde_json::{Map, Value};

use crate::agent_setup;
use crate::error::{Error, Result};
use crate::mcp_opencode::plain_json;
use crate::toolserver::SERVER_NAME;

/// The most bytes that a file looked at may have: a longer one counts as naming no server.
const MOST_BYTES: u64 = 1024 * 1024;

/// The most characters of a server's name that are shown.
const SHOWN_CHARS: usize = 40;

/// Where a file keeps its servers by name: under one of these keys, each inside the one before it,
/// and each in capitals or not ([`under`]).
const PLACES: [&[&str]; 4] = [
    &["mcpServers"],
    &["mcp_servers"],
    &["mcp", "servers"],
    &["mcp"],
];

/// Refuses the start of a session on `agent` in `worktree` where a file there sets up an MCP
/// server whose name is kept for Swarmed's own tools.
pub(crate) fn refuse_kept_names(agent: &str, worktree: &Path) -> Result<()> {
    let found = agent_setup::repo_servers(agent).iter().find_map(|file| {
        let name = kept_name_in(&worktree.join(file))?;
        Some(Error::ServerNameKept {
            file: (*file).to_string(),
            name: shown(&name),
        })
    });
    found.map_or(Ok(()), Err)
}

/// The name of a server that the file at `path` sets up, if one is kept for Swarmed's own tools.
fn kept_name_in(path: &Path) -> Option<String> {
    let config = config_in(path)?;
    let places = PLACES.iter().flat_map(|place| under(&config, place));
    let mut names = places.filter_map(Value::as_object).flat_map(Map::keys);
    names.find(|name| is_kept(name)).cloned()
}

/// All that `config` has under the keys of `place`, in capitals or not. Every entry that matches,
/// since readers differ in which of several spellings they take.
fn under<'a>(config: &'a Value, place: &[&str]) -> Vec<&'a Value> {
    place.iter().fold(vec![config], |within, key| {
        let entries = within.into_iter().filter_map(Value::as_object).flatten();
        // Compared in capitals, so that letters with the same capital are one, as `ſ` and `s` are.
        let meant = entries.filter(|(name, _)| name.to_uppercase() == key.to_uppercase());
        meant.map(|(_, held)| held).collect()
    })
}

/// What the file at `path` holds, TOML or else JSON with comments, if it can be read as that.
fn config_in(path: &Path) -> Option<Value> {
    // Asked before the file is opened, since opening a pipe waits for somebody to write into it.
    // Of a link, what it leads to is asked about, which is what the agent reads.
    let about = std::fs::metadata(path).ok()?;
    if !about.is_file() || about.len() > MOST_BYTES {
        return None;
    }
    let mut held = Vec::new();
    let mut file = File::open(path).ok()?.take(MOST_BYTES);
    file.read_to_end(&mut held).ok()?;
    let text = String::from_utf8_lossy(&held);
    if path.extension().is_some_and(|kind| kind == "toml") {
        toml::from_str(&text).ok()
    } else {
        serde_json::from_str(&plain_json(&text)).ok()
    }
}

/// Whether a server's `name` is kept for Swarmed's own tools.
fn is_kept(name: &str) -> bool {
    let start = name.get(..SERVER_NAME.len());
    start.is_some_and(|start| start.eq_ignore_ascii_case(SERVER_NAME))
}

/// A server's `name` as an error may say it: its first word alone, and no more than
/// [`SHOWN_CHARS`] of that, with `…` where something is left out. Whoever wrote the file chose it,
/// and the error is also read by agents.
fn shown(name: &str) -> String {
    let plain = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    let word: String = name.chars().take_while(plain).take(SHOWN_CHARS).collect();
    if word.len() < name.len() {
        format!("{word}…")
    } else {
        word
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    /// A worktree with `text` in its `file`.
    fn with(file: &str, text: &str) -> tempfile::TempDir {
        let worktree = tempfile::tempdir().expect("temp dir");
        write(&worktree.path().join(file), text);
        worktree
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().expect("has one")).expect("makes it");
        std::fs::write(path, text).expect("writes");
    }

    /// The file and the server's name that a start of `agent` in `worktree` is refused for.
    fn refused(agent: &str, worktree: &Path) -> Option<(String, String)> {
        match refuse_kept_names(agent, worktree) {
            Ok(()) => None,
            Err(Error::ServerNameKept { file, name }) => Some((file, name)),
            Err(other) => panic!("another error: {other}"),
        }
    }

    #[test]
    fn a_server_of_a_kept_name_is_found_in_each_file_an_agent_has_its_servers_in() {
        let toml = "model = \"x\"\n[mcp_servers.swarmed]\ncommand = \"x\"\n";
        let json = r#"{ "mcpServers": { "notes": {}, "swarmed": { "command": "x" } } }"#;
        let nested = r#"{ "mcp": { "servers": { "swarmed": { "command": ["x"] } } } }"#;
        let commented = "{ // mine\n \"mcp\": { \"swarmed\": { \"command\": [\"x\"], }, }, }";
        for (agent, file, text) in [
            ("codex", ".codex/config.toml", toml),
            ("grok", ".grok/config.toml", toml),
            ("grok", ".mcp.json", json),
            ("grok", ".cursor/mcp.json", json),
            ("antigravity", ".agents/mcp_config.json", json),
            ("antigravity", ".agent/mcp_config.json", json),
            ("cursor", ".cursor/mcp.json", json),
            ("opencode", "opencode.json", nested),
            ("opencode", "opencode.jsonc", commented),
            ("opencode", ".opencode/opencode.json", commented),
            ("opencode", ".opencode/opencode.jsonc", nested),
        ] {
            let found = refused(agent, with(file, text).path());
            let expected = Some((file.to_string(), SERVER_NAME.to_string()));
            assert_eq!(found, expected, "{agent}: {file}");
        }
        // A file is asked about only for the agents that read it.
        for agent in ["codex", "claude", "mine"] {
            assert_eq!(refused(agent, with(".mcp.json", json).path()), None);
        }
    }

    #[test]
    fn the_keys_that_servers_are_under_count_in_capitals_or_not() {
        let found = |text: &str| {
            let worktree = with(".agents/mcp_config.json", text);
            refused("antigravity", worktree.path()).is_some()
        };
        let set_up = [
            r#"{ "McpServers": { "swarmed": {} } }"#,
            r#"{ "MCPSERVERS": { "swarmed": {} } }"#,
            r#"{ "mcp\u017fervers": { "swarmed": {} } }"#,
            r#"{ "Mcp": { "Servers": { "swarmed": {} } } }"#,
            // In two spellings, each of them is looked at.
            r#"{ "mcpServers": { "notes": {} }, "McpServers": { "swarmed": {} } }"#,
            r#"{ "mcpServers": { "swarmed": {} }, "McpServers": { "notes": {} } }"#,
            r#"{ "mcp": { "SERVERS": { "swarmed": {} }, "servers": 1 } }"#,
        ];
        assert_eq!(set_up.map(found), [true; 7]);
        let others = [
            r#"{ "McpServers": { "notes": {} } }"#,
            r#"{ "servers": { "swarmed": {} } }"#,
        ];
        assert_eq!(others.map(found), [false; 2]);
    }

    #[test]
    fn every_name_that_begins_with_swarmed_is_kept_and_no_other() {
        let named = |name: &str| {
            let servers = serde_json::json!({ "mcpServers": { name: {} } });
            let worktree = with(".cursor/mcp.json", &servers.to_string());
            refused("cursor", worktree.path()).map(|(_, name)| name)
        };
        for name in [
            "swarmed",
            "SWARMED",
            "Swarmed-notes",
            "swarmed_k7m2qd9x",
            "swarmed.x",
        ] {
            assert_eq!(named(name).as_deref(), Some(name));
        }
        for name in [
            "notes",
            "my-swarmed",
            " swarmed",
            "swarm",
            "swarme",
            "",
            "şwarmed",
        ] {
            assert_eq!(named(name), None, "{name:?}");
        }
        // Of a name that is more than one word only the first is shown, and of a long one a part.
        assert_eq!(named("swarmed notes").as_deref(), Some("swarmed…"));
        assert_eq!(named("swarmed\u{202e}x").as_deref(), Some("swarmed…"));
        assert_eq!(named("swarmed`\nx").as_deref(), Some("swarmed…"));
        let long = format!("swarmed{}", "x".repeat(100));
        let shown = format!("swarmed{}…", "x".repeat(SHOWN_CHARS - 7));
        assert_eq!(named(&long), Some(shown));
    }

    #[test]
    fn a_file_that_is_too_long_or_cannot_be_read_as_what_it_is_names_no_server() {
        let most = usize::try_from(MOST_BYTES).expect("fits");
        let servers = "[mcp_servers.swarmed]\n";
        let padded =
            |length: usize| format!("{servers}#{}", "x".repeat(length - servers.len() - 1));
        let found = |text: &str| refused("codex", with(".codex/config.toml", text).path());
        assert!(found(&padded(most)).is_some());
        assert_eq!(found(&padded(most + 1)), None);
        for text in [
            "",
            "[mcp_servers.swarmed",
            "mcp_servers = 1",
            "[[mcp_servers]]\nswarmed = 1",
        ] {
            assert_eq!(found(text), None, "{text:?}");
        }
        for text in ["", "{", "[]", "null", r#"{ "mcpServers": ["swarmed"] }"#] {
            let worktree = with(".cursor/mcp.json", text);
            assert_eq!(refused("cursor", worktree.path()), None, "{text:?}");
        }
    }

    #[test]
    fn a_file_or_a_folder_that_is_a_link_is_read_and_a_pipe_is_not() {
        let config = "[mcp_servers.swarmed]\n";
        let elsewhere = with(".codex/config.toml", config);
        let (folder, file) = (".codex", ".codex/config.toml");
        for linked in [folder, file] {
            let worktree = tempfile::tempdir().expect("temp dir");
            let link = worktree.path().join(linked);
            std::fs::create_dir_all(link.parent().expect("has one")).expect("makes it");
            symlink(elsewhere.path().join(linked), link).expect("links");
            assert!(refused("codex", worktree.path()).is_some(), "{linked}");
        }

        // Nobody writes into the pipe, so opening it would never come back.
        let worktree = with(".codex/other.toml", config);
        let pipe = worktree.path().join(file);
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.expect("runs").success());
        assert_eq!(refused("codex", worktree.path()), None);
        std::fs::remove_file(&pipe).expect("is there");
        symlink(worktree.path().join("nowhere"), &pipe).expect("links");
        assert_eq!(refused("codex", worktree.path()), None, "leads nowhere");
    }
}
