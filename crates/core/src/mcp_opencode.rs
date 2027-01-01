//! OpenCode's own MCP servers and skills, read from its configuration, never changed.
//!
//! OpenCode keeps its servers in `opencode.json` or `opencode.jsonc` in its configuration
//! directory, under `mcp.servers`, or straight under `mcp` in files written for its earlier
//! versions, and its skills in `skill` or `skills` beside them. Only the user's own file is
//! read, not those of single projects. The servers are read twice: to be shown, where what a
//! server is given in secret (environment values, headers) is named and never read out; and to
//! be handed to the other agents, where the values go with the server and nowhere else.
//!
//! The same file says which model OpenCode runs on when it is given none (`model`), which
//! decides whether Swarmed picks one for it.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use std::collections::BTreeMap;

use crate::mcp::{McpServer, McpTransport};
use crate::mcp_own::{McpServerView, quoted};
use crate::own_config::{OwnConfig, Where};
use crate::paths::Paths;

/// What a front end knows OpenCode's servers by.
pub(crate) const ORIGIN: &str = "opencode";

/// OpenCode, whose servers and skills are in its configuration directory.
pub(crate) struct OpenCode;

impl OwnConfig for OpenCode {
    fn id(&self) -> &'static str {
        ORIGIN
    }

    fn name(&self) -> &'static str {
        "OpenCode"
    }

    fn mcp_place(&self) -> &'static str {
        "OpenCode's configuration"
    }

    fn mcp_views(&self, at: Where<'_>) -> Vec<McpServerView> {
        opencode_views(&at.paths.opencode_config_dir)
    }

    fn mcp_servers(&self, at: Where<'_>) -> Vec<McpServer> {
        opencode_servers(&at.paths.opencode_config_dir)
    }

    fn skill_folders(&self, at: Where<'_>) -> Vec<PathBuf> {
        let dir = &at.paths.opencode_config_dir;
        vec![dir.join("skill"), dir.join("skills")]
    }

    /// `update`, or, without one, `autoupdate`, its earlier name, as OpenCode 2.3 reads them: it is
    /// held by `disable` and by `notify`, with which OpenCode only says that there is a newer one.
    fn holds_updates(&self, paths: &Paths) -> Option<PathBuf> {
        let (file, config) = config_in(&paths.opencode_config_dir)?;
        let held = match (config.get("update"), config.get("autoupdate")) {
            (Some(update), _) => matches!(update.as_str(), Some("disable" | "notify")),
            (None, Some(before)) => {
                before.as_bool() == Some(false) || before.as_str() == Some("notify")
            }
            (None, None) => false,
        };
        held.then_some(file)
    }
}

/// The servers in OpenCode's configuration directory `dir`, by name. None if there is no
/// configuration or it cannot be read: this is a look at somebody else's file.
pub(crate) fn opencode_views(dir: &Path) -> Vec<McpServerView> {
    let servers = entries(dir);
    let view = |(name, entry): (&String, &Value)| Some(view_of(name, entry.as_object()?));
    let mut views: Vec<McpServerView> = servers.iter().filter_map(view).collect();
    views.sort_by(|a, b| a.name.cmp(&b.name));
    views
}

/// The servers in OpenCode's configuration directory `dir` that are switched on, as another
/// agent can be given them.
pub(crate) fn opencode_servers(dir: &Path) -> Vec<McpServer> {
    let servers = entries(dir);
    let server = |(name, entry): (&String, &Value)| server_of(name, entry.as_object()?);
    let mut servers: Vec<McpServer> = servers.iter().filter_map(server).collect();
    servers.sort_by(|a, b| a.name.cmp(&b.name));
    servers
}

/// The model the configuration in `dir` has OpenCode run on when it is given none, if it
/// names one. Without one OpenCode runs on the newest model it knows of.
pub(crate) fn opencode_model(dir: &Path) -> Option<String> {
    let config = config(dir);
    let model = config.get("model").and_then(Value::as_str)?.trim();
    (!model.is_empty()).then(|| model.to_string())
}

/// The configuration in `dir`, or nothing if there is none or it cannot be read.
fn config(dir: &Path) -> Value {
    config_in(dir).map_or(Value::Null, |(_, config)| config)
}

/// The configuration in `dir`, with the file it is in; `None` if there is none.
fn config_in(dir: &Path) -> Option<(PathBuf, Value)> {
    let read = |name: &str| {
        let file = dir.join(name);
        let text = std::fs::read_to_string(&file).ok()?;
        Some((file, text))
    };
    let (file, text) = read("opencode.json").or_else(|| read("opencode.jsonc"))?;
    let config = serde_json::from_str(&plain_json(&text)).unwrap_or_default();
    Some((file, config))
}

/// What the configuration in `dir` holds for each server, by name.
fn entries(dir: &Path) -> Map<String, Value> {
    let config = config(dir);
    let Some(mcp) = config.get("mcp").and_then(Value::as_object) else {
        return Map::new();
    };
    let servers = mcp.get("servers").and_then(Value::as_object).unwrap_or(mcp);
    servers.clone()
}

fn is_on(entry: &Map<String, Value>) -> bool {
    let flag = |key: &str| entry.get(key).and_then(Value::as_bool);
    flag("enabled") != Some(false) && flag("disabled") != Some(true)
}

fn server_of(name: &str, entry: &Map<String, Value>) -> Option<McpServer> {
    if !is_on(entry) {
        return None;
    }
    let words = entry.get("command").and_then(Value::as_array);
    let mut words = words.into_iter().flatten().filter_map(Value::as_str);
    let url = entry.get("url").and_then(Value::as_str);
    let transport = match (words.next(), url) {
        (Some(command), _) => McpTransport::Stdio {
            command: filled(command),
            args: words.map(filled).collect(),
            env: pairs(entry.get("environment")),
        },
        (None, Some(url)) => McpTransport::Http {
            url: filled(url),
            headers: pairs(entry.get("headers")),
        },
        (None, None) => return None,
    };
    Some(McpServer {
        name: name.to_string(),
        transport,
    })
}

fn pairs(value: Option<&Value>) -> BTreeMap<String, String> {
    let entries = value.and_then(Value::as_object).into_iter().flatten();
    entries
        .filter_map(|(key, value)| Some((key.clone(), filled(value.as_str()?))))
        .collect()
}

/// `text` with each `{env:NAME}` replaced by that variable's value, as OpenCode does in its
/// configuration. A variable that is not set becomes empty.
fn filled(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{env:") {
        let Some(length) = rest[start..].find('}') else {
            break;
        };
        out.push_str(&rest[..start]);
        let name = &rest[start + 5..start + length];
        out.push_str(&std::env::var(name).unwrap_or_default());
        rest = &rest[start + length + 1..];
    }
    out.push_str(rest);
    out
}

fn view_of(name: &str, entry: &Map<String, Value>) -> McpServerView {
    let words = entry.get("command").and_then(Value::as_array);
    let url = entry.get("url").and_then(Value::as_str);
    let (kind, target) = match (words, url) {
        (Some(words), _) => ("stdio", command_line(words)),
        (None, Some(url)) => ("http", url.to_string()),
        (None, None) => ("", String::new()),
    };
    McpServerView {
        name: name.to_string(),
        origin: ORIGIN.to_string(),
        kind: kind.to_string(),
        target,
        secrets: secret_names(entry),
        enabled: is_on(entry),
        status: None,
    }
}

/// The program and its arguments on one line.
fn command_line(words: &[Value]) -> String {
    let words = words.iter().filter_map(Value::as_str);
    words.map(quoted).collect::<Vec<_>>().join(" ")
}

/// The names of the server's environment variables and headers. Never the values.
fn secret_names(entry: &Map<String, Value>) -> Vec<String> {
    let keys = |table: &str| {
        let table = entry.get(table).and_then(Value::as_object);
        table.into_iter().flat_map(|table| table.keys().cloned())
    };
    keys("environment").chain(keys("headers")).collect()
}

/// `text` without what JSON with comments allows on top of JSON: `//` and `/* */` comments,
/// and a comma before a closing bracket. What stands inside strings is left alone. Cursor's
/// `mcp.json` is also read through it (`mcp_cursor.rs`).
pub(crate) fn plain_json(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        match (c, rest.peek().copied()) {
            ('"', _) => copy_string(&mut rest, &mut plain),
            ('/', Some('/')) => drop(rest.by_ref().find(|c| *c == '\n')),
            ('/', Some('*')) => skip_block(&mut rest),
            _ => plain.push(c),
        }
    }
    without_trailing_commas(&plain)
}

/// Copies a string that has just been opened, up to and with the quote that closes it.
fn copy_string(rest: &mut impl Iterator<Item = char>, plain: &mut String) {
    plain.push('"');
    let mut escaped = false;
    for c in rest {
        plain.push(c);
        if c == '"' && !escaped {
            return;
        }
        escaped = c == '\\' && !escaped;
    }
}

/// Passes over a block comment whose `/` has been read.
fn skip_block(rest: &mut impl Iterator<Item = char>) {
    let mut star = false;
    for c in rest {
        if star && c == '/' {
            return;
        }
        star = c == '*';
    }
}

/// Removes each comma that only blank space separates from a closing bracket. Run on text
/// whose comments are gone; a comma inside a string is never followed by a bare bracket only
/// when the string closes first, so strings are tracked here too.
fn without_trailing_commas(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        if c == '"' {
            copy_string(&mut rest, &mut plain);
            continue;
        }
        let mut ahead = rest.clone().skip_while(|next| next.is_whitespace());
        let closes = matches!(ahead.next(), Some('}' | ']'));
        if c != ',' || !closes {
            plain.push(c);
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opencode_servers_are_read_from_json_with_comments() {
        let dir = tempfile::tempdir().expect("temp dir");
        let config = r#"{
  // The user's own servers.
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "tracker": {
        "type": "local",
        "command": ["npx", "-y", "@acme/tracker mcp"], /* quoted when shown */
        "environment": { "TRACKER_TOKEN": "sk-secret", },
      },
      "docs": {
        "type": "remote",
        "url": "https://example.com/mcp?a=1,}//not-a-comment",
        "headers": { "Authorization": "Bearer sk-header" },
        "enabled": false,
      },
    },
  },
}"#;
        std::fs::write(dir.path().join("opencode.jsonc"), config).expect("writes");
        let views = opencode_views(dir.path());
        let names: Vec<&str> = views.iter().map(|view| view.name.as_str()).collect();
        assert_eq!(names, ["docs", "tracker"]);
        let (docs, tracker) = (&views[0], &views[1]);
        assert_eq!((docs.kind.as_str(), docs.enabled), ("http", false));
        assert_eq!(docs.target, "https://example.com/mcp?a=1,}//not-a-comment");
        assert_eq!(docs.secrets, ["Authorization"]);
        assert_eq!(tracker.target, "npx -y \"@acme/tracker mcp\"");
        assert_eq!(tracker.secrets, ["TRACKER_TOKEN"]);
        assert!(views.iter().all(|view| view.origin == "opencode"));
        assert!(!format!("{views:?}").contains("sk-"));

        // For other agents only the one switched on, whole, and still never printed.
        let servers = opencode_servers(dir.path());
        let expected = McpTransport::Stdio {
            command: "npx".into(),
            args: vec!["-y".into(), "@acme/tracker mcp".into()],
            env: BTreeMap::from([("TRACKER_TOKEN".to_string(), "sk-secret".to_string())]),
        };
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].name, "tracker");
        assert_eq!(servers[0].transport, expected);
        assert!(!format!("{servers:?}").contains("sk-"));
        let home = std::env::var("HOME").unwrap_or_default();
        assert_eq!(
            filled("{env:HOME}/x {env:SWARMED_NO_SUCH_VARIABLE}."),
            format!("{home}/x .")
        );
        assert_eq!(filled("plain {env:unclosed"), "plain {env:unclosed");
    }

    #[test]
    fn the_earlier_layout_is_read_too_and_no_file_is_no_servers() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert_eq!(opencode_views(dir.path()), vec![]);
        let config = r#"{ "mcp": { "old": { "type": "local", "command": ["old-mcp"] } } }"#;
        std::fs::write(dir.path().join("opencode.json"), config).expect("writes");
        let views = opencode_views(dir.path());
        assert_eq!(views.len(), 1);
        assert_eq!(
            (views[0].name.as_str(), views[0].target.as_str()),
            ("old", "old-mcp")
        );
        std::fs::write(dir.path().join("opencode.json"), "{ not json").expect("writes");
        assert_eq!(opencode_views(dir.path()), vec![]);
    }
}
