//! Codex's own MCP servers and skills, read from its configuration, never changed.
//!
//! Codex keeps its servers under `[mcp_servers.<name>]` in `~/.codex/config.toml`, and its
//! skills in `skills` beside that file. The servers are read twice: to be shown, where what a
//! server is given in secret (environment values, headers) is named and never read out; and to
//! be handed to the other agents, where the values go with the server and nowhere else.
//!
//! Other agents keep their servers in a TOML file of the same shape, with their headers under
//! keys of their own: [`McpToml`] reads any of them.

use std::path::{Path, PathBuf};

use toml::{Table, Value};

use std::collections::BTreeMap;

use crate::mcp::{McpServer, McpTransport};
use crate::mcp_own::{McpServerView, quoted};
use crate::own_config::{OwnConfig, Where};
use crate::repolore::Registration;

/// What a front end knows Codex's servers by.
pub(crate) const ORIGIN: &str = "codex";

/// Where Codex's configuration keeps what a server sends over HTTP.
const CODEX_TOML: McpToml = McpToml {
    origin: ORIGIN,
    headers: "http_headers",
    env_headers: Some("env_http_headers"),
    bearer_token_env: Some("bearer_token_env_var"),
};

/// Codex, whose servers are in its `config.toml` and whose skills are beside it.
pub(crate) struct Codex;

impl OwnConfig for Codex {
    fn id(&self) -> &'static str {
        ORIGIN
    }

    fn name(&self) -> &'static str {
        "Codex"
    }

    fn mcp_place(&self) -> &'static str {
        "Codex's config.toml"
    }

    fn mcp_views(&self, at: Where<'_>) -> Vec<McpServerView> {
        codex_views(&at.paths.codex_config)
    }

    fn mcp_servers(&self, at: Where<'_>) -> Vec<McpServer> {
        codex_servers(&at.paths.codex_config)
    }

    /// Only the user's own: a project's belongs to its folder, where the command would not run.
    fn mcp_removal(&self, said: &Registration) -> Option<Vec<String>> {
        let words = ["codex", "mcp", "remove", said.name.as_str()];
        (said.scope == "user").then(|| words.map(String::from).to_vec())
    }

    fn skill_folders(&self, at: Where<'_>) -> Vec<PathBuf> {
        let codex = at
            .paths
            .codex_config
            .parent()
            .unwrap_or_else(|| Path::new(""));
        vec![codex.join("skills")]
    }
}

/// The servers in Codex's configuration at `path`, by name. None if there is no such file or
/// it cannot be read: this is a look at somebody else's file, not something to fail over.
pub(crate) fn codex_views(path: &Path) -> Vec<McpServerView> {
    CODEX_TOML.views(path)
}

/// The servers in Codex's configuration at `path` that are switched on, as another agent
/// can be given them.
pub(crate) fn codex_servers(path: &Path) -> Vec<McpServer> {
    CODEX_TOML.servers(path)
}

/// A configuration file in Codex's shape: each server under `[mcp_servers.<name>]`, with
/// `command`, `args` and `env` for a program or `url` for an address, and `enabled = false`
/// for one switched off. Only where its headers are kept differs from agent to agent.
pub(crate) struct McpToml {
    /// What a front end knows the agent's servers by.
    pub(crate) origin: &'static str,
    /// The table of headers written out, by header.
    pub(crate) headers: &'static str,
    /// The table of headers whose values are read from environment variables, by header, if
    /// the agent has one.
    pub(crate) env_headers: Option<&'static str>,
    /// The key naming the variable a bearer token is read from, if the agent has one.
    pub(crate) bearer_token_env: Option<&'static str>,
}

impl McpToml {
    /// The servers in the configuration at `path`, by name. None if there is no such file or
    /// it cannot be read: this is a look at somebody else's file, not something to fail over.
    pub(crate) fn views(&self, path: &Path) -> Vec<McpServerView> {
        let config = read(path);
        let servers = config.get("mcp_servers").and_then(Value::as_table);
        let view = |(name, entry): (&String, &Value)| Some(self.view_of(name, entry.as_table()?));
        servers.map_or_else(Vec::new, |servers| {
            servers.iter().filter_map(view).collect()
        })
    }

    /// The servers in the configuration at `path` that are switched on, as another agent can
    /// be given them.
    pub(crate) fn servers(&self, path: &Path) -> Vec<McpServer> {
        let config = read(path);
        let servers = config.get("mcp_servers").and_then(Value::as_table);
        let server = |(name, entry): (&String, &Value)| self.server_of(name, entry.as_table()?);
        servers.map_or_else(Vec::new, |servers| {
            servers.iter().filter_map(server).collect()
        })
    }

    fn server_of(&self, name: &str, entry: &Table) -> Option<McpServer> {
        if entry.get("enabled").and_then(Value::as_bool) == Some(false) {
            return None;
        }
        let text = |key: &str| entry.get(key).and_then(Value::as_str);
        let transport = match (text("command"), text("url")) {
            (Some(command), _) => McpTransport::Stdio {
                command: command.to_string(),
                args: strings(entry.get("args")),
                env: pairs(entry.get("env")),
            },
            (None, Some(url)) => McpTransport::Http {
                url: url.to_string(),
                headers: self.headers_of(entry),
            },
            (None, None) => return None,
        };
        Some(McpServer {
            name: name.to_string(),
            transport,
        })
    }

    /// The headers the agent would send: the ones written out, the ones it reads from
    /// variables, and the token it reads from one. A variable that is not set gives no header.
    fn headers_of(&self, entry: &Table) -> BTreeMap<String, String> {
        let mut headers = pairs(entry.get(self.headers));
        let from_env = self.env_headers.map(|key| pairs(entry.get(key)));
        for (header, variable) in from_env.unwrap_or_default() {
            headers.extend(std::env::var(variable).ok().map(|value| (header, value)));
        }
        let token = self.bearer_token_env.and_then(|key| entry.get(key));
        let token = token.and_then(Value::as_str);
        let token = token.and_then(|variable| std::env::var(variable).ok());
        headers.extend(token.map(|token| ("Authorization".to_string(), format!("Bearer {token}"))));
        headers
    }

    fn view_of(&self, name: &str, entry: &Table) -> McpServerView {
        let text = |key: &str| entry.get(key).and_then(Value::as_str);
        let (kind, target) = match (text("command"), text("url")) {
            (Some(command), _) => ("stdio", command_line(command, entry.get("args"))),
            (None, Some(url)) => ("http", url.to_string()),
            (None, None) => ("", String::new()),
        };
        McpServerView {
            name: name.to_string(),
            origin: self.origin.to_string(),
            kind: kind.to_string(),
            target,
            secrets: self.secret_names(entry),
            enabled: entry.get("enabled").and_then(Value::as_bool) != Some(false),
            status: None,
        }
    }

    /// The names of what the server is given in secret: its environment variables, its
    /// headers, and the variable its token is read from. Never the values.
    fn secret_names(&self, entry: &Table) -> Vec<String> {
        let keys = |table: &str| {
            let table = entry.get(table).and_then(Value::as_table);
            table.into_iter().flat_map(|table| table.keys().cloned())
        };
        let token = self.bearer_token_env.and_then(|key| entry.get(key));
        let token = token.and_then(Value::as_str);
        keys("env")
            .chain(keys(self.headers))
            .chain(token.map(String::from))
            .collect()
    }
}

/// The configuration at `path`, or an empty one if there is none or it cannot be read.
fn read(path: &Path) -> Table {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    toml::from_str(&text).unwrap_or_default()
}

fn strings(value: Option<&Value>) -> Vec<String> {
    let values = value.and_then(Value::as_array).into_iter().flatten();
    values.filter_map(Value::as_str).map(String::from).collect()
}

fn pairs(value: Option<&Value>) -> BTreeMap<String, String> {
    let table = value.and_then(Value::as_table).into_iter().flatten();
    table
        .filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_string())))
        .collect()
}

/// The program and its arguments on one line.
fn command_line(command: &str, args: Option<&Value>) -> String {
    let args = args.and_then(Value::as_array).into_iter().flatten();
    let words = std::iter::once(command).chain(args.filter_map(Value::as_str));
    words.map(quoted).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_servers_are_listed_with_names_of_secrets_and_never_their_values() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("config.toml");
        let config = r#"
model = "gpt-a"

[mcp_servers.tracker]
command = "/usr/local/bin/npx"
args = ["-y", "@acme/tracker mcp"]
[mcp_servers.tracker.env]
TRACKER_TOKEN = "sk-secret"
[mcp_servers.tracker.tools.search]
approval = "never"

[mcp_servers.docs]
url = "https://example.com/mcp"
bearer_token_env_var = "DOCS_TOKEN"
enabled = false
[mcp_servers.docs.http_headers]
X-Team = "sk-header"
"#;
        std::fs::write(&path, config).expect("writes");
        let views = codex_views(&path);
        let names: Vec<&str> = views.iter().map(|view| view.name.as_str()).collect();
        assert_eq!(names, ["docs", "tracker"]);
        let (docs, tracker) = (&views[0], &views[1]);
        assert_eq!((docs.kind.as_str(), docs.enabled), ("http", false));
        assert_eq!(docs.target, "https://example.com/mcp");
        assert_eq!(docs.secrets, ["X-Team", "DOCS_TOKEN"]);
        assert_eq!((tracker.kind.as_str(), tracker.enabled), ("stdio", true));
        assert_eq!(
            tracker.target,
            "/usr/local/bin/npx -y \"@acme/tracker mcp\""
        );
        assert_eq!(tracker.secrets, ["TRACKER_TOKEN"]);
        assert!(views.iter().all(|view| view.origin == "codex"));
        assert!(!format!("{views:?}").contains("sk-"));
    }

    #[test]
    fn the_servers_switched_on_are_read_whole_for_other_agents() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("config.toml");
        let config = r#"
[mcp_servers.tracker]
command = "npx"
args = ["-y", "tracker"]
[mcp_servers.tracker.env]
TRACKER_TOKEN = "sk-secret"

[mcp_servers.docs]
url = "https://example.com/mcp"
bearer_token_env_var = "SWARMED_NO_SUCH_VARIABLE"
[mcp_servers.docs.http_headers]
X-Team = "sk-header"

[mcp_servers.off]
command = "off"
enabled = false
"#;
        std::fs::write(&path, config).expect("writes");
        let servers = codex_servers(&path);
        let names: Vec<&str> = servers.iter().map(|server| server.name.as_str()).collect();
        assert_eq!(names, ["docs", "tracker"]);
        let one = |key: &str, value: &str| BTreeMap::from([(key.to_string(), value.to_string())]);
        let docs = McpTransport::Http {
            url: "https://example.com/mcp".into(),
            // The token's variable is not set, so there is no header for it.
            headers: one("X-Team", "sk-header"),
        };
        let tracker = McpTransport::Stdio {
            command: "npx".into(),
            args: vec!["-y".into(), "tracker".into()],
            env: one("TRACKER_TOKEN", "sk-secret"),
        };
        assert_eq!(servers[0].transport, docs);
        assert_eq!(servers[1].transport, tracker);
        // Handed on, and still never printed.
        assert!(!format!("{servers:?}").contains("sk-"));
    }

    #[test]
    fn no_file_or_a_broken_one_is_no_servers() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert_eq!(codex_views(&dir.path().join("none.toml")), vec![]);
        let broken = dir.path().join("config.toml");
        std::fs::write(&broken, "[mcp_servers").expect("writes");
        assert_eq!(codex_views(&broken), vec![]);
    }
}
