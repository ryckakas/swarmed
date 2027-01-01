//! Cursor's own MCP servers and skills, read from its files, never changed.
//!
//! Cursor keeps the user's servers in `~/.cursor/mcp.json`, JSON with comments, under
//! `mcpServers`: a program with `command`, `args` and `env`, or an address with `url` and
//! `headers`. Each may say how it is reached in `type` (`stdio`, `http` or `sse`), and leaves it
//! out when `command` or `url` says so. The servers are read twice: to be shown, as written,
//! where what a server is given in secret (environment values, headers) is named and never read
//! out; and to be handed to the other agents, where the values go with the server and nowhere
//! else. One reached over server-sent events (`sse`) is shown with the addresses but handed to
//! no other agent, which Swarmed has no way to give it to; nor is an entry Swarmed cannot read.
//!
//! What is handed on is filled in as Cursor's CLI fills it: `${env:NAME}`, `${NAME}` and
//! `${NAME:-default}` from the environment, and `${userHome}` with the home folder, as Cursor's
//! editor has it. Where Cursor leaves one it cannot fill as written, Swarmed hands that server
//! to no other agent: a variable set only in the user's shell is not in the environment of
//! Swarmed started from the Dock, and another agent would send `${env:TOKEN}` as it stands.
//! Nor is a server with an `envFile` handed on: Swarmed does not read that file, and the server
//! would start without what it sets. Both are still shown.
//!
//! A project's `.cursor/mcp.json` is the branch author's and is not read. Cursor keeps the
//! servers the user switched off per project, which Swarmed cannot match to a task's worktree:
//! every server in the file counts as on.
//!
//! Its skills are in `skills` beside that file. Cursor CLI 2026.11.22 looks for skills in
//! `.cursor/skills`, `.claude/skills`, `.codex/skills`, `.grok/skills` and `.agents/skills`,
//! both in the user's home folder and in the repository it works in; all but its own and the
//! shared folder behind one setting for other agents' files, the one under which it lists
//! Claude Code's skills as its own commands. So it is offered none of Claude Code's, Codex's,
//! Grok Build's, the shared folder's or the repository's. It leaves out a few of Codex's own
//! skills by name (`skill-creator` and the like), which it is not offered either.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::agents::CLAUDE;
use crate::mcp::{McpServer, McpTransport};
use crate::mcp_opencode::plain_json;
use crate::mcp_own::{McpServerView, quoted};
use crate::own_config::{OwnConfig, Where};
use crate::skills::{AGENTS, REPO_AGENTS, REPO_CLAUDE};
use crate::{mcp_codex, mcp_grok};

/// What a front end knows Cursor's servers and skills by.
pub(crate) const ORIGIN: &str = "cursor";

/// Cursor, whose servers are in its `mcp.json` and whose skills are beside it.
pub(crate) struct Cursor;

impl OwnConfig for Cursor {
    fn id(&self) -> &'static str {
        ORIGIN
    }

    fn name(&self) -> &'static str {
        "Cursor"
    }

    fn mcp_place(&self) -> &'static str {
        "Cursor's mcp.json"
    }

    fn mcp_views(&self, at: Where<'_>) -> Vec<McpServerView> {
        cursor_views(&at.paths.cursor_mcp)
    }

    fn mcp_servers(&self, at: Where<'_>) -> Vec<McpServer> {
        cursor_servers(&at.paths.cursor_mcp)
    }

    fn skill_folders(&self, at: Where<'_>) -> Vec<PathBuf> {
        let cursor = at
            .paths
            .cursor_mcp
            .parent()
            .unwrap_or_else(|| Path::new(""));
        vec![cursor.join("skills")]
    }

    /// Its own, and Claude Code's, Codex's, Grok Build's and the shared folders', the user's
    /// and the repository's: it looks in all of them. Not Claude Code's plugins'.
    fn reads_skills(&self, origin: &str) -> bool {
        let (codex, grok) = (mcp_codex::ORIGIN, mcp_grok::ORIGIN);
        [
            ORIGIN,
            CLAUDE,
            codex,
            grok,
            REPO_CLAUDE,
            AGENTS,
            REPO_AGENTS,
        ]
        .contains(&origin)
    }
}

/// How Cursor reaches a server.
enum Reach {
    /// A program it starts, spoken to over its standard input and output.
    Program,
    /// An address, over streamable HTTP.
    Address,
    /// An address, over server-sent events.
    Events,
    /// Nothing Swarmed can read.
    Unknown,
}

/// How `entry` is reached: as its `type` says, or, without one, as `command` or `url` does.
fn reach_of(entry: &Map<String, Value>) -> Reach {
    let has = |key: &str| entry.get(key).is_some_and(Value::is_string);
    // Without a type, a command makes it a program, as it does for Cursor, else an address.
    let untyped = if has("command") { "stdio" } else { "http" };
    match entry.get("type").map_or(Some(untyped), Value::as_str) {
        Some("stdio") if has("command") => Reach::Program,
        Some("http") if has("url") => Reach::Address,
        Some("sse") if has("url") => Reach::Events,
        _ => Reach::Unknown,
    }
}

/// Every server in Cursor's `mcp.json` at `path`, by name. None if there is no such file or it
/// cannot be read: this is a look at somebody else's file, not something to fail over.
pub(crate) fn cursor_views(path: &Path) -> Vec<McpServerView> {
    let servers = entries(path);
    let mut views: Vec<McpServerView> = servers.iter().map(view_of).collect();
    views.sort_by(|a, b| a.name.cmp(&b.name));
    views
}

/// The servers in Cursor's `mcp.json` at `path` that another agent can be given.
pub(crate) fn cursor_servers(path: &Path) -> Vec<McpServer> {
    let servers = entries(path);
    let server = |(name, entry): (&String, &Value)| server_of(name, entry.as_object()?);
    let mut servers: Vec<McpServer> = servers.iter().filter_map(server).collect();
    servers.sort_by(|a, b| a.name.cmp(&b.name));
    servers
}

/// What the file at `path` holds for each server, by name.
fn entries(path: &Path) -> Map<String, Value> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let config: Value = serde_json::from_str(&plain_json(&text)).unwrap_or_default();
    let servers = config.get("mcpServers").and_then(Value::as_object);
    servers.cloned().unwrap_or_default()
}

/// The server `name` as another agent is given it, filled in; none if it cannot be handed on
/// whole.
fn server_of(name: &str, entry: &Map<String, Value>) -> Option<McpServer> {
    if entry.contains_key("envFile") {
        return None;
    }
    let text = |key: &str| filled(entry.get(key)?.as_str()?);
    let transport = match reach_of(entry) {
        Reach::Program => McpTransport::Stdio {
            command: text("command")?,
            args: strings(entry.get("args"))
                .into_iter()
                .map(filled)
                .collect::<Option<_>>()?,
            env: pairs(entry.get("env"))?,
        },
        Reach::Address => McpTransport::Http {
            url: text("url")?,
            headers: pairs(entry.get("headers"))?,
        },
        Reach::Events | Reach::Unknown => return None,
    };
    Some(McpServer {
        name: name.to_string(),
        transport,
    })
}

fn strings(value: Option<&Value>) -> Vec<&str> {
    let values = value.and_then(Value::as_array).into_iter().flatten();
    values.filter_map(Value::as_str).collect()
}

/// The text entries of the table `value`, each filled in; none if one cannot be.
fn pairs(value: Option<&Value>) -> Option<BTreeMap<String, String>> {
    let entries = value.and_then(Value::as_object).into_iter().flatten();
    let texts = entries.filter_map(|(key, value)| Some((key, value.as_str()?)));
    texts
        .map(|(key, text)| Some((key.clone(), filled(text)?)))
        .collect()
}

/// `text` with each `${...}` filled in as Cursor does it; none if one cannot be. A `${` that
/// is never closed is no variable, to Cursor either, and stays.
fn filled(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("${") {
        let Some(length) = rest[start..].find('}') else {
            break;
        };
        out.push_str(&rest[..start]);
        out.push_str(&value_of(&rest[start + 2..start + length])?);
        rest = &rest[start + length + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// What `${inner}` stands for: `env:NAME` and `NAME` the variable, `NAME:-default` the
/// variable or else the default, and `userHome` the home folder.
fn value_of(inner: &str) -> Option<String> {
    if let Some(name) = inner.strip_prefix("env:") {
        return variable(name);
    }
    let (name, default) = inner
        .split_once(":-")
        .map_or((inner, None), |(name, default)| (name, Some(default)));
    let home = || std::env::home_dir().map(|home| home.to_string_lossy().into_owned());
    let home_folder = (name == "userHome").then(home).flatten();
    variable(name)
        .or(home_folder)
        .or_else(|| default.map(String::from))
}

/// The environment variable `name`, if it is set and `name` is one a variable can have.
fn variable(name: &str) -> Option<String> {
    let fits = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let leads = |c: char| !c.is_ascii_digit();
    if !name.starts_with(leads) || !name.chars().all(fits) {
        return None;
    }
    std::env::var(name).ok()
}

/// How a front end shows the server `name`, from its entry as written: never a value of its
/// environment or headers, and nothing filled in. One Swarmed cannot read is shown too.
fn view_of((name, entry): (&String, &Value)) -> McpServerView {
    let empty = Map::new();
    let entry = entry.as_object().unwrap_or(&empty);
    let text = |key: &str| entry.get(key).and_then(Value::as_str).unwrap_or_default();
    let (kind, target) = match reach_of(entry) {
        Reach::Program => ("stdio", command_line(text("command"), entry.get("args"))),
        // Server-sent events are an address too: the kinds a front end tells apart are two.
        Reach::Address | Reach::Events => ("http", text("url").to_string()),
        Reach::Unknown => ("", String::new()),
    };
    McpServerView {
        name: name.clone(),
        origin: ORIGIN.to_string(),
        kind: kind.to_string(),
        target,
        secrets: secret_names(entry),
        enabled: true,
        status: None,
    }
}

/// The program and its arguments on one line.
fn command_line(command: &str, args: Option<&Value>) -> String {
    let words = std::iter::once(command).chain(strings(args));
    words.map(quoted).collect::<Vec<_>>().join(" ")
}

/// The names of the server's environment variables and headers. Never the values.
fn secret_names(entry: &Map<String, Value>) -> Vec<String> {
    let keys = |table: &str| {
        let table = entry.get(table).and_then(Value::as_object);
        table.into_iter().flat_map(|table| table.keys().cloned())
    };
    keys("env").chain(keys("headers")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::Paths;
    use crate::repolore::Registration;

    fn paths(dir: &Path) -> Paths {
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

    fn write(paths: &Paths, config: &Value) {
        let dir = paths.cursor_mcp.parent().expect("a folder");
        std::fs::create_dir_all(dir).expect("dir");
        std::fs::write(&paths.cursor_mcp, config.to_string()).expect("writes");
    }

    #[test]
    fn every_server_is_shown_as_written_and_never_with_its_values() {
        let dir = tempfile::tempdir().expect("temp dir");
        let paths = paths(dir.path());
        let claude = paths.main_claude();
        let at = Where::nowhere(&paths, &claude);
        write(
            &paths,
            &serde_json::json!({ "mcpServers": {
                "tracker": {
                    "command": "npx",
                    "args": ["-y", "@acme/tracker mcp", "${env:TRACKER_HOME}"],
                    "env": { "TRACKER_TOKEN": "sk-secret" },
                },
                "docs": { "url": "https://example.com/mcp", "headers": { "X-Key": "sk-header" } },
                "events": { "type": "sse", "url": "https://example.com/sse" },
                "odd": { "type": "ws", "url": "wss://example.com" },
                "broken": 7,
            }}),
        );
        let views = Cursor.mcp_views(at);
        let shown: Vec<(&str, &str, &str)> = views
            .iter()
            .map(|view| (view.name.as_str(), view.kind.as_str(), view.target.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("broken", "", ""),
                ("docs", "http", "https://example.com/mcp"),
                ("events", "http", "https://example.com/sse"),
                ("odd", "", ""),
                (
                    "tracker",
                    "stdio",
                    "npx -y \"@acme/tracker mcp\" ${env:TRACKER_HOME}"
                ),
            ]
        );
        assert_eq!(views[1].secrets, ["X-Key"]);
        assert_eq!(views[4].secrets, ["TRACKER_TOKEN"]);
        // Cursor's switched-off list is per project: every one counts as on.
        assert!(
            views
                .iter()
                .all(|view| view.enabled && view.origin == "cursor")
        );
        assert!(!format!("{views:?}").contains("sk-"));
        let names: Vec<String> = Cursor.mcp_names(at).into_iter().collect();
        assert_eq!(names, ["broken", "docs", "events", "odd", "tracker"]);
    }

    #[test]
    fn a_program_and_an_address_without_a_type_are_handed_on_and_the_rest_are_not() {
        let dir = tempfile::tempdir().expect("temp dir");
        let paths = paths(dir.path());
        let claude = paths.main_claude();
        let at = Where::nowhere(&paths, &claude);
        write(
            &paths,
            &serde_json::json!({ "mcpServers": {
                "tracker": {
                    "type": "stdio",
                    "command": "npx",
                    "args": ["-y", "tracker"],
                    "env": { "TRACKER_TOKEN": "sk-secret" },
                },
                "docs": { "url": "https://example.com/mcp", "headers": { "X-Key": "sk-header" } },
                "typed": { "type": "http", "url": "https://example.com/typed" },
                "events": { "type": "sse", "url": "https://example.com/sse" },
                "mismatched": { "type": "http", "command": "nope" },
                "broken": "not a server",
            }}),
        );
        let servers = Cursor.mcp_servers(at);
        let docs = McpTransport::Http {
            url: "https://example.com/mcp".into(),
            headers: BTreeMap::from([("X-Key".into(), "sk-header".into())]),
        };
        let tracker = McpTransport::Stdio {
            command: "npx".into(),
            args: vec!["-y".into(), "tracker".into()],
            env: BTreeMap::from([("TRACKER_TOKEN".into(), "sk-secret".into())]),
        };
        let names: Vec<&str> = servers.iter().map(|server| server.name.as_str()).collect();
        assert_eq!(names, ["docs", "tracker", "typed"]);
        assert_eq!(servers[0].transport, docs);
        assert_eq!(servers[1].transport, tracker);
        assert!(!format!("{servers:?}").contains("sk-"));
        let said = Registration {
            scope: "user".into(),
            name: "docs".into(),
            ..Registration::default()
        };
        assert_eq!(Cursor.mcp_removal(&said), None);
        assert_eq!(Cursor.skill_folders(at), [dir.path().join("cursor/skills")]);
    }

    #[test]
    fn variables_are_filled_as_cursor_fills_them() {
        let home = std::env::var("HOME").unwrap_or_default();
        let user_home = std::env::home_dir().expect("a home folder");
        let user_home = user_home.to_string_lossy();
        assert_eq!(filled("${env:HOME}/x"), Some(format!("{home}/x")));
        assert_eq!(filled("${HOME}/x"), Some(format!("{home}/x")));
        assert_eq!(
            filled("${userHome}/.tools"),
            Some(format!("{user_home}/.tools"))
        );
        assert_eq!(
            filled("${SWARMED_NO_SUCH_VARIABLE:-fallback} ${unclosed"),
            Some("fallback ${unclosed".to_string())
        );
        // One that cannot be filled, as Cursor would leave it: the text cannot be handed on.
        for text in [
            "${env:SWARMED_NO_SUCH_VARIABLE}",
            "${SWARMED_NO_SUCH_VARIABLE}",
            "${workspaceFolder}/x",
            "${not a name}",
        ] {
            assert_eq!(filled(text), None, "{text}");
        }
    }

    #[test]
    fn a_server_with_a_variable_left_unfilled_or_an_env_file_is_shown_and_not_handed_on() {
        let home = std::env::var("HOME").unwrap_or_default();
        let dir = tempfile::tempdir().expect("temp dir");
        let paths = paths(dir.path());
        let claude = paths.main_claude();
        let at = Where::nowhere(&paths, &claude);
        write(
            &paths,
            &serde_json::json!({ "mcpServers": {
                "docs": {
                    "url": "https://example.com/mcp",
                    "headers": { "Home": "${env:HOME}" },
                },
                "unset": {
                    "url": "https://example.com/mcp",
                    "headers": { "Authorization": "Bearer ${env:SWARMED_NO_SUCH_VARIABLE}" },
                },
                "folder": { "command": "serve", "args": ["${workspaceFolder}"] },
                "from-file": { "command": "serve", "envFile": "/somewhere/.env" },
            }}),
        );
        let views: Vec<String> = Cursor
            .mcp_views(at)
            .into_iter()
            .map(|view| view.name)
            .collect();
        assert_eq!(views, ["docs", "folder", "from-file", "unset"]);
        let servers = Cursor.mcp_servers(at);
        let filled_in = McpTransport::Http {
            url: "https://example.com/mcp".into(),
            headers: BTreeMap::from([("Home".into(), home)]),
        };
        assert_eq!(servers.len(), 1, "{servers:?}");
        assert_eq!(servers[0].transport, filled_in);
    }

    #[test]
    fn a_file_with_comments_is_read_and_one_that_is_not_json_is_no_servers() {
        let dir = tempfile::tempdir().expect("temp dir");
        let paths = paths(dir.path());
        let claude = paths.main_claude();
        let at = Where::nowhere(&paths, &claude);
        assert_eq!(Cursor.mcp_views(at), vec![]);
        std::fs::create_dir_all(dir.path().join("cursor")).expect("dir");
        let commented = r#"{
  // Cursor reads JSON with comments.
  "mcpServers": {
    "docs": { "url": "https://example.com/mcp", /* no type */ },
  },
}"#;
        std::fs::write(&paths.cursor_mcp, commented).expect("writes");
        let servers = Cursor.mcp_servers(at);
        let names: Vec<&str> = servers.iter().map(|server| server.name.as_str()).collect();
        assert_eq!(names, ["docs"]);
        std::fs::write(&paths.cursor_mcp, "{ not json").expect("writes");
        assert_eq!(Cursor.mcp_views(at), vec![]);
        assert_eq!(Cursor.mcp_servers(at), vec![]);
    }

    #[test]
    fn cursor_reads_the_skills_of_claude_code_codex_grok_and_the_shared_folders_itself() {
        for origin in [
            "cursor",
            "claude",
            "codex",
            "grok",
            "repo-claude",
            "agents",
            "repo-agents",
        ] {
            assert!(Cursor.reads_skills(origin), "{origin}");
        }
        for origin in ["plugins", "opencode", "swarmed"] {
            assert!(!Cursor.reads_skills(origin), "{origin}");
        }
    }
}
