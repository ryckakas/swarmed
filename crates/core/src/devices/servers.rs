//! The user's own simulator servers, pointed at the task's simulator (#716).
//!
//! As `browser/servers.rs` does for the browser: a server is recognised by what it runs, never
//! by the name the user gave it, and told the simulator as it takes one. Nothing else about it
//! changes.
//!
//! - **`XcodeBuildMCP`** (`xcodebuildmcp`, by npm or a program of that name), renamed
//!   `MobileBuildMCP` (`mobilebuildmcp`) in 2.7.1, takes a default simulator for its session
//!   from its variables, used wherever a call names none: `XCODEBUILDMCP_SIMULATOR_ID` from
//!   2.3.0, `MOBILEBUILDMCP_SIMULATOR_ID` since the rename. Both are given: which one a release
//!   reads cannot be told from what it runs, and one it does not read changes nothing. Left as
//!   it is when its variables already choose a simulator, by id or by name. Its variables come
//!   last of its defaults (its documentation: `session_set_defaults`, then the repository's
//!   `.xcodebuildmcp/config.yaml`, `.mobilebuildmcp/config.yaml` since the rename, then the
//!   environment): a simulator chosen in the repository's file, whose `sessionDefaults` it
//!   reads as it starts, or with `session_set_defaults`, comes before the task's. Swarmed
//!   reads nothing of the repository's file; its guidance tells the agent to give the server
//!   the task's simulator with `session_set_defaults` then, without `persist`, which would
//!   write it into the repository (`agents.rs`).
//! - **Left as they are**: a server reached over HTTP (it runs apart, and cannot be given a
//!   variable), and every other kind. ios-simulator-mcp takes the booted simulator itself
//!   wherever a call names none, and never reads `IDB_UDID` (only `idb` does, and it is always
//!   handed `--udid`); mobile-mcp and appium-mcp choose a device at each call. Swarmed's
//!   guidance tells the agent to name the task's device to them (`agents.rs`).

use crate::mcp::{McpServer, McpTransport};

/// What `XcodeBuildMCP`'s program and package are called, before and since its rename.
const XCODEBUILDMCP: [&str; 2] = ["xcodebuildmcp", "mobilebuildmcp"];

/// The variables that give `XcodeBuildMCP` its session's simulator by id, before and since its
/// rename.
const SIMULATOR_ID: [&str; 2] = ["XCODEBUILDMCP_SIMULATOR_ID", "MOBILEBUILDMCP_SIMULATOR_ID"];

/// The variables that give it its session's simulator by name, which it takes too.
const SIMULATOR_NAME: [&str; 2] = [
    "XCODEBUILDMCP_SIMULATOR_NAME",
    "MOBILEBUILDMCP_SIMULATOR_NAME",
];

/// Whether `server` runs `XcodeBuildMCP`: a word of its command names its package, with or
/// without a version, or its program, or a folder of its, such as a clone of its repository.
pub(crate) fn is_xcodebuildmcp(server: &McpServer) -> bool {
    let McpTransport::Stdio { command, args, .. } = &server.transport else {
        return false;
    };
    std::iter::once(command).chain(args).any(|word| {
        word.split('/').any(|part| {
            let name = part.split('@').next().unwrap_or(part).to_ascii_lowercase();
            XCODEBUILDMCP.contains(&name.as_str())
        })
    })
}

/// `server` pointed at the simulator `udid`; `None` if it is no simulator server Swarmed
/// knows, or one left as it is.
pub(crate) fn pointed(server: &McpServer, udid: &str) -> Option<McpServer> {
    let McpTransport::Stdio { command, args, env } = &server.transport else {
        return None;
    };
    let chosen = SIMULATOR_ID.iter().chain(&SIMULATOR_NAME);
    if !is_xcodebuildmcp(server) || chosen.into_iter().any(|name| env.contains_key(*name)) {
        return None;
    }
    let mut env = env.clone();
    for name in SIMULATOR_ID {
        env.insert(name.to_string(), udid.to_string());
    }
    Some(McpServer {
        name: server.name.clone(),
        transport: McpTransport::Stdio {
            command: command.clone(),
            args: args.clone(),
            env,
        },
    })
}

/// Points every simulator server of `servers` at the simulator `udid`, and names them.
pub(crate) fn point_all(servers: &mut [McpServer], udid: &str) -> Vec<String> {
    let mut names = Vec::new();
    for server in servers {
        let Some(pointed) = pointed(server, udid) else {
            continue;
        };
        names.push(pointed.name.clone());
        *server = pointed;
    }
    names
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    const UDID: &str = "6D1A0C4E-2B9F-4E36-9C7D-0A1B2C3D4E5F";

    fn stdio(command: &str, args: &[&str]) -> McpServer {
        McpServer {
            name: "xcode".into(),
            transport: McpTransport::Stdio {
                command: command.into(),
                args: args.iter().map(ToString::to_string).collect(),
                env: BTreeMap::new(),
            },
        }
    }

    fn with_variable(mut server: McpServer, name: &str, value: &str) -> McpServer {
        if let McpTransport::Stdio { env, .. } = &mut server.transport {
            env.insert(name.into(), value.into());
        }
        server
    }

    fn env_of(server: Option<McpServer>) -> Option<BTreeMap<String, String>> {
        match server?.transport {
            McpTransport::Stdio { env, .. } => Some(env),
            McpTransport::Http { .. } => None,
        }
    }

    #[test]
    fn xcodebuildmcp_is_known_by_what_it_runs_before_and_since_its_rename() {
        let known = [
            stdio("npx", &["-y", "xcodebuildmcp@latest", "mcp"]),
            stdio("npx", &["-y", "xcodebuildmcp", "mcp"]),
            stdio("pnpm", &["dlx", "mobilebuildmcp@2.7.1", "mcp"]),
            stdio("/opt/homebrew/bin/xcodebuildmcp", &["mcp"]),
            stdio("mobilebuildmcp", &["mcp"]),
            stdio(
                "node",
                &[
                    "/usr/local/lib/node_modules/xcodebuildmcp/build/cli.js",
                    "mcp",
                ],
            ),
            stdio("node", &["/Users/me/src/XcodeBuildMCP/build/cli.js", "mcp"]),
        ];
        for server in &known {
            assert!(is_xcodebuildmcp(server), "{server:?}");
        }
        // Named like one, running something else: the name the user gave it says nothing.
        let others = [
            stdio("npx", &["-y", "ios-simulator-mcp"]),
            stdio("npx", &["-y", "@mobilenext/mobile-mcp@latest"]),
            stdio("npx", &["appium-mcp"]),
            stdio("xcodebuildmcp-doctor", &[]),
            stdio("xcodebuild", &["-list"]),
        ];
        for server in &others {
            assert!(!is_xcodebuildmcp(server), "{server:?}");
        }
        let http = McpServer {
            name: "xcodebuildmcp".into(),
            transport: McpTransport::Http {
                url: "http://localhost:8080/mcp".into(),
                headers: BTreeMap::new(),
            },
        };
        assert!(!is_xcodebuildmcp(&http));
        assert_eq!(pointed(&http, UDID), None);
    }

    #[test]
    fn xcodebuildmcp_is_given_the_simulator_under_both_its_names_and_keeps_the_rest() {
        let server = with_variable(
            stdio("npx", &["-y", "xcodebuildmcp@latest", "mcp"]),
            "XCODEBUILDMCP_SCHEME",
            "App",
        );
        let pointed = pointed(&server, UDID);
        let McpTransport::Stdio { command, args, .. } =
            &pointed.as_ref().expect("pointed").transport
        else {
            panic!("still run as a program");
        };
        assert_eq!(command, "npx");
        assert_eq!(args, &["-y", "xcodebuildmcp@latest", "mcp"]);
        let env = env_of(pointed).expect("pointed");
        let expected: BTreeMap<String, String> = [
            ("MOBILEBUILDMCP_SIMULATOR_ID", UDID),
            ("XCODEBUILDMCP_SCHEME", "App"),
            ("XCODEBUILDMCP_SIMULATOR_ID", UDID),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
        assert_eq!(env, expected);
    }

    #[test]
    fn a_server_whose_variables_already_choose_a_simulator_is_left_as_it_is() {
        for name in SIMULATOR_ID.iter().chain(&SIMULATOR_NAME) {
            let server = with_variable(stdio("mobilebuildmcp", &["mcp"]), name, "iPhone 17");
            assert_eq!(pointed(&server, UDID), None, "{name}");
        }
        let ios_simulator = stdio("npx", &["-y", "ios-simulator-mcp"]);
        assert_eq!(pointed(&ios_simulator, UDID), None);
    }

    #[test]
    fn only_the_simulator_servers_of_a_list_are_pointed_and_named() {
        let mut servers = vec![
            stdio("npx", &["-y", "xcodebuildmcp@latest", "mcp"]),
            McpServer {
                name: "playwright".into(),
                ..stdio("npx", &["@playwright/mcp@latest"])
            },
        ];
        let before = servers[1].clone();
        assert_eq!(point_all(&mut servers, UDID), ["xcode"]);
        assert_eq!(servers[1], before);
        let env = env_of(Some(servers[0].clone())).expect("pointed");
        assert_eq!(
            env.get("XCODEBUILDMCP_SIMULATOR_ID").map(String::as_str),
            Some(UDID)
        );
    }
}
