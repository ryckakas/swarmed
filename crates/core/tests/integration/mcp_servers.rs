//! Whose MCP servers a session is given (`mcp_pool.rs`) and how all of them are listed
//! (`mcp_own.rs`), with every agent's made-up configuration in the fixture's own folder.

use std::path::Path;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use swarmed_core::agent::{
    AgentBackend, AgentEvent, AgentHandle, Auth, FakeBackend, McpServerInfo, SessionSpec,
};
use swarmed_core::mcp::McpTransport;
use swarmed_core::{
    AgentInfo, Capabilities, Core, McpServerInput, McpServerView, NewTaskOptions, REPOLORE,
    SessionOptions, hooks,
};
use tokio::sync::mpsc;

use crate::common::{self, Fixture, fixture, turn};

/// The scripted agent, keeping the servers its latest start was given, by name and by what they
/// run, and saying of the servers in `reports` what became of them as it starts.
#[derive(Debug, Default)]
struct Recording {
    agent: FakeBackend,
    given: Mutex<Vec<(String, String)>>,
    reports: Vec<(&'static str, &'static str)>,
}

impl AgentBackend for Recording {
    fn start(&self, spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        let runs = |transport: &McpTransport| match transport {
            McpTransport::Stdio { command, .. } => command.clone(),
            McpTransport::Http { url, .. } => url.clone(),
        };
        let servers = spec.mcp_servers.iter();
        let servers = servers.map(|server| (server.name.clone(), runs(&server.transport)));
        if let Ok(mut given) = self.given.lock() {
            *given = servers.collect();
        }
        let mut handle = self.agent.start(spec)?;
        let (said, events) = mpsc::unbounded_channel();
        let heard = std::mem::replace(&mut handle.events, events);
        let passing = tokio::spawn(reporting(heard, said, self.reports.clone()));
        handle.tasks.push(passing.abort_handle());
        Ok(handle)
    }
}

/// Passes on what the agent says `heard`, with `reports` among the servers it starts with.
async fn reporting(
    mut heard: mpsc::UnboundedReceiver<AgentEvent>,
    said: mpsc::UnboundedSender<AgentEvent>,
    reports: Vec<(&'static str, &'static str)>,
) {
    while let Some(mut event) = heard.recv().await {
        if let AgentEvent::Init { mcp_servers, .. } = &mut event {
            let info = |(name, status): &(&str, &str)| McpServerInfo {
                name: (*name).to_string(),
                status: (*status).to_string(),
            };
            mcp_servers.extend(reports.iter().map(info));
        }
        if said.send(event).is_err() {
            return;
        }
    }
}

/// A core with task `one`, on which Claude Code is `claude` and the agent `id` is `other`.
async fn core_on(
    fx: &Fixture,
    claude: &Arc<Recording>,
    (id, other): (&str, &Arc<Recording>),
) -> Core {
    let (claude, other) = (Arc::clone(claude), Arc::clone(other));
    let mut core = Core::with_backend(fx.paths.clone(), claude).expect("opens");
    let info = AgentInfo {
        id: id.into(),
        name: id.into(),
        models: vec![],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: None,
        capabilities: Capabilities::default(),
        usage: None,
    };
    core.add_agent(info, other);
    core.project_add(&fx.repo, None).await.expect("adds");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core
}

/// Starts a session on `agent` in task `one`.
fn started(core: &Core, agent: Option<&str>) -> i64 {
    let options = SessionOptions {
        agent: agent.map(String::from),
        ..SessionOptions::default()
    };
    let session = core.session_new("demo", "one", &options).expect("creates");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    session.id
}

/// What a session on `agent`, whose starts `recording` keeps, is given: each server's name and
/// what it runs.
fn given(core: &Core, agent: Option<&str>, recording: &Recording) -> Vec<(String, String)> {
    let id = started(core, agent);
    core.session_stop(id);
    recording.given.lock().expect("not poisoned").clone()
}

fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = |(name, runs): &(&str, &str)| (name.to_string(), runs.to_string());
    pairs.iter().map(owned).collect()
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("has a folder")).expect("creates");
    std::fs::write(path, text).expect("writes");
}

/// The servers `names` as Codex and Grok Build keep them, each running `command`.
fn tables(names: &[&str], command: &str) -> String {
    let table = |name: &&str| format!("[mcp_servers.{name}]\ncommand = \"{command}\"\n");
    names.iter().map(table).collect()
}

/// The servers `names` as Claude Code and Cursor keep them, each running `command`.
fn entries(names: &[&str], command: &str) -> Value {
    let entry = |name: &&str| ((*name).to_string(), json!({ "command": command }));
    Value::Object(names.iter().map(entry).collect())
}

/// Gives each of the agents whose files Swarmed reads the servers of a chain: the first has one
/// link of it, and each after it one more. Claude Code has a plugin with two servers, one of which
/// doubles its own, and Codex has one by every name that Claude Code has from somewhere else.
fn a_chain_of_doubles(fx: &Fixture) {
    let chain = ["first", "second", "third", "fourth", "fifth"];
    let claude = json!({ "mcpServers": entries(&chain[..1], "claude") });
    write(&fx.paths.claude_config, &claude.to_string());
    let plugin = entries(&["first", "plugged"], "plugin");
    common::claude_plugin(&common::claude_home(fx), "design", &plugin);

    let codex = ["first", "second", "plugged", "team", "stranger"];
    write(&fx.paths.codex_config, &tables(&codex, "codex"));
    let local = |name: &&str| {
        let entry = json!({ "type": "local", "command": ["opencode"] });
        ((*name).to_string(), entry)
    };
    let opencode: serde_json::Map<String, Value> = chain[..3].iter().map(local).collect();
    let file = fx.paths.opencode_config_dir.join("opencode.json");
    write(&file, &json!({ "mcp": opencode }).to_string());
    write(&fx.paths.grok_config, &tables(&chain[..4], "grok"));
    let cursor = json!({ "mcpServers": entries(&chain, "cursor") });
    write(&fx.paths.cursor_mcp, &cursor.to_string());
}

#[tokio::test]
async fn a_server_of_several_agents_is_the_firsts_and_an_unapproved_one_is_nobodys_to_hand_on() {
    let fx = fixture();
    a_chain_of_doubles(&fx);
    let (claude, other) = (
        Arc::new(Recording::default()),
        Arc::new(Recording::default()),
    );
    let core = core_on(&fx, &claude, ("other", &other)).await;
    let worktree = core.task("demo", "one").expect("there").1.worktree_path;
    let branch = entries(&["team", "stranger"], "branch");
    common::branch_servers(&worktree, &branch, &["team"]);

    // An agent with no files of its own gets them all: of a name that several have, the one of
    // the first of them. What the user did not approve of the branch's is not handed on, and the
    // name is free for Codex's.
    assert_eq!(
        given(&core, Some("other"), &other),
        pairs(&[
            ("fifth", "cursor"),
            ("first", "claude"),
            ("fourth", "grok"),
            ("plugged", "plugin"),
            ("second", "codex"),
            ("stranger", "codex"),
            ("team", "branch"),
            ("third", "opencode"),
        ])
    );
    // Claude Code reads the branch's file itself and asks about what is in it: a name there is
    // taken, approved or not, and so is its plugin's.
    assert_eq!(
        given(&core, None, &claude),
        pairs(&[
            ("fifth", "cursor"),
            ("fourth", "grok"),
            ("second", "codex"),
            ("third", "opencode"),
        ])
    );
}

/// Each server of the list on a line: whose it is, its name, how it is reached and where, the
/// names of its secrets, whether it is on, and what was last said of it.
fn lines(views: &[McpServerView]) -> Vec<String> {
    let line = |view: &McpServerView| {
        format!(
            "{} {} | {} {} | {} | {} | {}",
            view.origin,
            view.name,
            view.kind,
            view.target,
            view.secrets.join(","),
            if view.enabled { "on" } else { "off" },
            view.status.as_deref().unwrap_or("nothing said"),
        )
    };
    views.iter().map(line).collect()
}

/// Gives every agent whose files Swarmed reads servers of its own, and sets two up in Swarmed:
/// `tracker`, and `both`, which Claude Code has as well. Every secret's value is `hidden`.
fn servers_everywhere(fx: &Fixture, core: &Core) {
    let claude = json!({ "mcpServers": {
        "files": { "command": "npx", "args": ["files"], "env": { "ROOT": "hidden" } },
        "docs": { "type": "http", "url": "https://docs.test/mcp", "headers": { "X-Key": "hidden" } },
        "quiet": { "command": "quiet" },
        "both": { "command": "claudes-both" },
    }});
    write(&fx.paths.claude_config, &claude.to_string());
    let plugin = json!({ "canvas": { "command": "canvas", "env": { "INK": "hidden" } } });
    common::claude_plugin(&common::claude_home(fx), "design", &plugin);
    let codex = "[mcp_servers.lookup]\ncommand = \"lookup\"\nenv = { ROOT = \"hidden\" }\n\
                 [mcp_servers.old]\ncommand = \"old\"\nenabled = false\n";
    write(&fx.paths.codex_config, codex);
    let opencode = json!({ "mcp": { "notes": { "type": "local", "command": ["notes"] } } });
    let file = fx.paths.opencode_config_dir.join("opencode.json");
    write(&file, &opencode.to_string());
    write(&fx.paths.grok_config, &tables(&["search"], "search"));
    let cursor = json!({ "mcpServers": entries(&["board"], "board") });
    write(&fx.paths.cursor_mcp, &cursor.to_string());
    for name in ["tracker", "both"] {
        let server = McpServerInput {
            name: name.into(),
            command: format!("npx {name}"),
            url: String::new(),
            secrets: vec![("TOKEN".into(), Some("hidden".into()))],
            enabled: true,
        };
        core.mcp_save(&server).expect("saves");
    }
}

/// What Claude Code says of its servers as it starts: of those in its configuration, of its
/// plugin's under the name it gives it, of a connector of the user's account that no file has, and
/// of what Swarmed gave it. `canvas` is a name that its plugin has too, and no other agent.
const CLAUDE_SAYS: [(&str, &str); 9] = [
    ("files", "connected"),
    ("docs", "failed"),
    ("both", "failed"),
    ("plugin:design:canvas", "connected"),
    ("canvas", "connected"),
    ("claude.ai Linear", "needs-auth"),
    ("lookup", "connected"),
    ("tracker", "connected"),
    ("swarmed", "connected"),
];

#[tokio::test]
async fn every_server_is_listed_once_under_whose_it_is_with_what_claude_code_said_of_it() {
    let fx = fixture();
    let claude = Arc::new(Recording {
        reports: CLAUDE_SAYS.to_vec(),
        ..Recording::default()
    });
    // Codex says something of servers too, as an agent that speaks ACP does: only of what Swarmed
    // gave it, which says nothing of anybody's own.
    let codex = Arc::new(Recording {
        reports: vec![("files", "passed"), ("old", "passed"), ("given", "passed")],
        ..Recording::default()
    });
    let core = core_on(&fx, &claude, ("codex", &codex)).await;
    servers_everywhere(&fx, &core);
    for agent in [None, Some("codex")] {
        let mut bus = core.subscribe();
        let id = started(&core, agent);
        core.session_send(id, "hello").expect("sends");
        turn(&mut bus, id).await;
    }

    let listed = core.mcp_servers().expect("lists");
    assert_eq!(
        lines(&listed),
        [
            // The ones set up in Swarmed, whoever else has one of the name.
            "swarmed both | stdio npx both | TOKEN | on | failed",
            "swarmed tracker | stdio npx tracker | TOKEN | on | connected",
            // Claude Code's, the ones that work first. What it only reported is there with no more
            // than that, also under a name its plugin has; what it was given is under whose it is.
            "claude canvas |   |  | on | connected",
            "claude files | stdio npx files | ROOT | on | connected",
            "claude plugin:design:canvas |   |  | on | connected",
            "claude quiet | stdio quiet |  | on | nothing said",
            "claude claude.ai Linear |   |  | on | needs-auth",
            "claude docs | http https://docs.test/mcp | X-Key | on | failed",
            // Nobody says of these what became of them.
            "codex lookup | stdio lookup | ROOT | on | nothing said",
            "codex old | stdio old |  | off | nothing said",
            "opencode notes | stdio notes |  | on | nothing said",
            "grok search | stdio search |  | on | nothing said",
            "cursor board | stdio board |  | on | nothing said",
        ]
    );
    let told = serde_json::to_string(&listed).expect("serializes");
    assert!(!told.contains("hidden") && !format!("{listed:?}").contains("hidden"));
}

#[tokio::test]
async fn a_repolore_claude_code_only_reported_is_the_built_in_while_that_is_turned_on() {
    let fx = fixture();
    let claude = Arc::new(Recording {
        reports: vec![(REPOLORE, "connected")],
        ..Recording::default()
    });
    let core = core_on(&fx, &claude, ("other", &Arc::default())).await;
    let mut bus = core.subscribe();
    let id = started(&core, None);
    core.session_send(id, "hello").expect("sends");
    turn(&mut bus, id).await;
    let reported = "claude repolore |   |  | on | connected";
    assert_eq!(lines(&core.mcp_servers().expect("lists")), [reported]);

    // Turned on, it is shown with the built-ins instead.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    let on = "INSERT INTO builtin_mcp (name, turned_on) VALUES (?1, 1)";
    db.execute(on, [REPOLORE]).expect("writes");
    assert_eq!(core.mcp_servers().expect("lists"), []);
}

#[tokio::test]
async fn a_server_of_a_repository_that_claude_code_reported_is_listed_once_with_what_it_said() {
    let fx = fixture();
    let claude = Arc::new(Recording {
        reports: vec![("team", "connected")],
        ..Recording::default()
    });
    let core = core_on(&fx, &claude, ("other", &Arc::default())).await;
    let worktree = core.task("demo", "one").expect("there").1.worktree_path;
    common::branch_servers(&worktree, &entries(&["team"], "branch"), &["team"]);
    let mut bus = core.subscribe();
    let id = started(&core, None);
    core.session_send(id, "hello").expect("sends");
    turn(&mut bus, id).await;
    assert_eq!(
        lines(&core.mcp_servers().expect("lists")),
        ["claude team |   |  | on | connected"]
    );
}
