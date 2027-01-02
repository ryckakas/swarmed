//! What agents are given Swarmed's own tool server as, and what they are told of it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use swarmed_core::agent::{
    AcpBackend, AgentBackend, AgentEvent, AgentHandle, Auth, Effort, FakeBackend, InAuto,
    SessionSpec,
};
use swarmed_core::mcp::McpTransport;
use swarmed_core::{
    AgentInfo, Attached, CLAUDE, Capabilities, Core, NewTaskOptions, SessionEvent, SessionOptions,
    SessionSettings, hooks,
};
use tokio::sync::broadcast::Receiver;

use crate::common::{self, fixture, next, started_on, turn};
use crate::project_secrets::{asked, configure, proposed, save};

/// An agent other than Claude Code, of which nothing is known.
const OTHER: &str = "other";

/// This installation's name for the server, where a test says which it is.
const GIVEN: &str = "swarmed_k7m2qd9x";

/// Where Swarmed's own executable is.
const SWARMED: &str = "/usr/local/bin/swarmed";

/// A stand-in for an agent, with what each of its starts was given.
#[derive(Debug, Default)]
struct Observed {
    agent: FakeBackend,
    started: Mutex<Vec<SessionSpec>>,
}

impl Observed {
    fn note(&self, spec: SessionSpec) {
        self.started.lock().expect("not poisoned").push(spec);
    }

    /// What the last start was given.
    fn last(&self) -> SessionSpec {
        let started = self.started.lock().expect("not poisoned");
        started.last().expect("was started").clone()
    }
}

impl AgentBackend for Observed {
    fn start(&self, spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        self.note(spec.clone());
        self.agent.start(spec)
    }
}

/// A core with one task and Swarmed's tools, whose Claude Code is `claude`, and which has a skill
/// of Swarmed's own to offer.
async fn core_with(fx: &common::Fixture, claude: Arc<dyn AgentBackend>) -> Core {
    let mut core = Core::with_backend(fx.paths.clone(), claude).expect("opens");
    core.set_tool_server(PathBuf::from(SWARMED));
    core.project_add(&fx.repo, None).await.expect("test setup");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core.skill_save("house-style", "How we write commits.", "Be brief.")
        .expect("saves");
    core
}

/// Sets up [`OTHER`], run by `backend`.
fn with_other(mut core: Core, backend: Arc<dyn AgentBackend>) -> Core {
    let info = AgentInfo {
        id: OTHER.into(),
        name: "Other".into(),
        models: vec![],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: None,
        capabilities: Capabilities::default(),
        usage: None,
    };
    core.add_agent(info, backend);
    core
}

/// The agent that speaks ACP by a script (`fixtures/fake_acp_agent.py`).
fn scripted() -> Arc<AcpBackend> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_acp_agent.py");
    Arc::new(AcpBackend {
        program: "python3".into(),
        args: vec![script.to_string_lossy().into_owned()],
        env: vec![],
        default_model: None,
        in_auto: InAuto::AsksNothing,
    })
}

/// Where this installation's name for the server is written down.
fn name_file(fx: &common::Fixture) -> PathBuf {
    fx.paths.data_dir.join("tool-server.name")
}

/// Has this installation's name for the server be `name`, as if it was made before.
fn is_named(fx: &common::Fixture, name: &str) {
    std::fs::create_dir_all(&fx.paths.data_dir).expect("test setup");
    std::fs::write(name_file(fx), name).expect("test setup");
}

/// This installation's name for the server.
fn written_down(fx: &common::Fixture) -> String {
    let kept = std::fs::read_to_string(name_file(fx));
    kept.expect("is written down").trim_end().to_string()
}

/// The names of the servers `given` has.
fn names(given: &SessionSpec) -> Vec<&str> {
    let servers = given.mcp_servers.iter();
    servers.map(|server| server.name.as_str()).collect()
}

/// The one server that the scripted agent names in `turn` as what it was given.
fn named_in(turn: &[AgentEvent]) -> String {
    let named = turn.iter().find_map(|event| match event {
        AgentEvent::Text { text } => text.strip_prefix("servers: "),
        _ => None,
    });
    let named = named.and_then(|named| named.strip_suffix("(stdio, 3 set)"));
    named.expect("names one server").to_string()
}

/// What the agent of session `id`, started if it does not run, is given Swarmed's server as.
async fn server_of(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64) -> String {
    core.session_message(id, "mcp", &Attached::default(), Auth::Subscription)
        .expect("sends");
    named_in(&turn(bus, id).await)
}

/// The same for a session whose first message takes along what was said before it.
async fn server_of_fork(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64) -> String {
    core.session_message(id, "hello", &Attached::default(), Auth::Subscription)
        .expect("sends");
    turn(bus, id).await;
    server_of(core, bus, id).await
}

/// What the agent of session `id` is given Swarmed's server as when it is started again in place
/// of itself, as a turn ends, for a new effort.
async fn server_once_replaced(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64) -> String {
    core.session_send(id, "run: ls").expect("sends");
    let request = loop {
        if let AgentEvent::PermissionRequest { request_id, .. } = next(bus).await.event {
            break request_id;
        }
    };
    core.session_enqueue(id, "mcp").expect("queues");
    let high = SessionSettings {
        effort: Some(Effort::High),
        ..SessionSettings::default()
    };
    core.session_configure(id, &high).expect("changes");
    core.session_allow(id, &request).expect("sends");
    turn(bus, id).await;
    let queued = turn(bus, id).await;
    let opened = |event: &AgentEvent| matches!(event, AgentEvent::Init { .. });
    assert!(queued.iter().any(opened), "started again: {queued:?}");
    named_in(&queued)
}

/// An implementer on `agent` with its agent running, which uses its session tools unasked.
fn implementer_on(core: &Core, agent: &str) -> i64 {
    let options = SessionOptions {
        agent: Some(agent.into()),
        role: Some("implementer".into()),
        ..SessionOptions::default()
    };
    let session = core.session_new("demo", "one", &options).expect("creates");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    session.id
}

/// What the stand-in agent is sent to call `send_message` of the server it calls `server`.
fn calls(server: &str) -> String {
    format!("call: mcp__{server}__send_message")
}

/// Skips ahead to the end of the next `count` turns of session `id`.
async fn turns(bus: &mut Receiver<SessionEvent>, id: i64, count: usize) {
    for _ in 0..count {
        turn(bus, id).await;
    }
}

/// Skips ahead to the next call that an agent reports.
async fn called(bus: &mut Receiver<SessionEvent>) {
    while !matches!(next(bus).await.event, AgentEvent::ToolUse { .. }) {}
}

/// Whether the user is asked about that call of session `id`'s agent. They refuse it.
async fn is_asked(
    core: &Core,
    bus: &mut Receiver<SessionEvent>,
    (id, server): (i64, &str),
) -> bool {
    core.session_send(id, &calls(server)).expect("sends");
    loop {
        match next(bus).await.event {
            AgentEvent::PermissionRequest { request_id, .. } => {
                core.session_deny(id, &request_id, "Not now.")
                    .expect("refuses");
                turn(bus, id).await;
                return true;
            }
            AgentEvent::TurnDone { .. } => return false,
            _ => {}
        }
    }
}

/// To the byte, since a rule in the user's own settings for Claude Code goes by the server's name.
#[tokio::test]
async fn claude_code_is_given_and_told_of_the_server_as_swarmed() {
    let fx = fixture();
    let claude = Arc::new(Observed::default());
    let core = core_with(&fx, Arc::<Observed>::clone(&claude)).await;
    started_on(&core, CLAUDE);

    let given = claude.last();
    assert_eq!(names(&given), ["swarmed"]);
    assert_eq!(given.allowed_tools, ["mcp__swarmed__show_html"]);
    let told = given.append_system_prompt.expect("is told");
    for text in [
        include_str!("../fixtures/instructions/other_sessions.txt"),
        include_str!("../fixtures/instructions/skills.txt"),
        include_str!("../fixtures/instructions/views.txt"),
    ] {
        assert!(told.contains(text), "{text}\n\nis not in\n\n{told}");
    }
    assert_eq!(told.matches("`swarmed`").count(), 3, "{told}");
}

#[tokio::test]
async fn any_other_agent_is_given_the_server_under_one_name_however_its_session_starts() {
    let fx = fixture();
    let core = core_with(&fx, Arc::new(FakeBackend::default())).await;
    let core = with_other(core, scripted());
    let mut bus = core.subscribe();
    let first = started_on(&core, OTHER);
    let given = server_of(&core, &mut bus, first).await;

    assert_eq!(written_down(&fx), given);
    let letters = given.strip_prefix("swarmed_").expect("says whose it is");
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    assert!(letters.len() == 8 && letters.chars().all(plain), "{given}");

    // Started again for new settings, then resumed.
    assert_eq!(server_once_replaced(&core, &mut bus, first).await, given);
    core.session_stop(first);
    while !matches!(next(&mut bus).await.event, AgentEvent::Exited { .. }) {}
    assert_eq!(server_of(&core, &mut bus, first).await, given);
    // A fork of it, one of a session on Claude Code, and a session moved from there.
    let fork = core.session_fork(first, None, None).expect("forks");
    assert_eq!(server_of_fork(&core, &mut bus, fork.id).await, given);
    let claude = started_on(&core, CLAUDE);
    core.session_send(claude, "hello").expect("sends");
    turn(&mut bus, claude).await;
    let clone = core.session_fork(claude, None, Some(OTHER));
    assert_eq!(
        server_of_fork(&core, &mut bus, clone.expect("clones").id).await,
        given
    );
    let moved = core.session_new("demo", "one", &SessionOptions::default());
    let moved = moved.expect("creates").id;
    core.session_set_agent(moved, OTHER).expect("moves");
    assert_eq!(server_of(&core, &mut bus, moved).await, given);
}

#[tokio::test]
async fn any_other_agent_is_told_of_the_server_by_the_name_it_was_given() {
    let fx = fixture();
    let other = Arc::new(Observed::default());
    let core = core_with(&fx, Arc::new(FakeBackend::default())).await;
    let core = with_other(core, Arc::<Observed>::clone(&other));
    started_on(&core, OTHER);

    let given = other.last();
    let [name] = names(&given)[..] else {
        panic!("not one server: {given:?}");
    };
    let told = given.append_system_prompt.as_deref().expect("is told");
    for text in [
        format!(
            "The `{name}` tool server lets you work with the others. That name is this \
             installation's own: leave it out of files, commits and pull requests. Its tools:\n\
             - `list_sessions`"
        ),
        format!("call `use_skill` on the `{name}` tool server with its name, and follow"),
        format!("it is `show_html` from the `{name}` server. It takes the same HTML"),
    ] {
        assert!(told.contains(&text), "{text}\n\nis not in\n\n{told}");
    }
    assert_eq!(told.matches(name).count(), 3, "{told}");
    for other in ["`swarmed`", "mcp__swarmed", "{server}"] {
        assert!(!told.contains(other), "{other} is in\n\n{told}");
    }
}

/// An agent takes no two servers of one name.
#[tokio::test]
async fn a_server_shared_with_any_other_agent_has_no_name_of_swarmed_s_own() {
    let fx = fixture();
    is_named(&fx, GIVEN);
    let codex = ["SWARMED", "swarmed", "swarmed-notes", GIVEN, "tracker"]
        .map(|server| format!("[mcp_servers.{server}]\ncommand = \"{server}\"\n"))
        .concat();
    std::fs::write(&fx.paths.codex_config, codex).expect("test setup");
    let (claude, other) = (Arc::new(Observed::default()), Arc::new(Observed::default()));
    let core = core_with(&fx, Arc::<Observed>::clone(&claude)).await;
    let core = with_other(core, Arc::<Observed>::clone(&other));

    started_on(&core, OTHER);
    let given = other.last();
    assert_eq!(names(&given), ["swarmed-notes", "tracker", GIVEN]);
    let own = given.mcp_servers.last().map(|server| &server.transport);
    assert!(
        matches!(own, Some(McpTransport::Stdio { command, .. }) if command == SWARMED),
        "{own:?}"
    );
    started_on(&core, CLAUDE);
    let shared = ["SWARMED", "swarmed", "swarmed-notes", GIVEN, "tracker"];
    assert_eq!(names(&claude.last()), [&shared[..], &["swarmed"]].concat());
}

#[tokio::test]
async fn a_role_s_session_tools_go_unasked_by_the_name_its_agent_was_given() {
    let fx = fixture();
    is_named(&fx, GIVEN);
    let core = core_with(&fx, Arc::new(FakeBackend::default())).await;
    let core = with_other(core, Arc::new(FakeBackend::default()));
    let mut bus = core.subscribe();
    for (agent, given, another) in [(CLAUDE, "swarmed", GIVEN), (OTHER, GIVEN, "swarmed")] {
        let id = implementer_on(&core, agent);
        assert!(!is_asked(&core, &mut bus, (id, given)).await, "{agent}");
        assert!(is_asked(&core, &mut bus, (id, another)).await, "{agent}");
    }
}

/// An agent started again in place of itself is given what a start works out then.
#[tokio::test]
async fn a_name_made_anew_counts_for_an_agent_from_its_next_start() {
    let fx = fixture();
    is_named(&fx, GIVEN);
    let core = core_with(&fx, Arc::new(FakeBackend::default())).await;
    let core = Arc::new(with_other(core, Arc::new(FakeBackend::default())));
    let socket = core.serve_session_tools().expect("serves");
    let mut bus = core.subscribe();
    let id = implementer_on(&core, OTHER);
    core.session_send(id, "slow").expect("sends");

    std::fs::remove_file(name_file(&fx)).expect("is there");
    configure(&socket, id, save("MADE_UP_KEY")).await;
    let secret = proposed(&mut bus).await;
    core.config_answer_secret(&secret.request_id, "a made-up value")
        .expect("keeps");
    let anew = written_down(&fx);
    assert_ne!(anew, GIVEN);
    core.session_enqueue(id, &calls(&anew)).expect("queues");
    core.session_interrupt(id).expect("interrupts");
    turn(&mut bus, id).await;

    let events = turn(&mut bus, id).await;
    let put_to_user = |event: &AgentEvent| matches!(event, AgentEvent::PermissionRequest { .. });
    assert!(!events.iter().any(put_to_user), "{events:?}");
    let called = AgentEvent::Text {
        text: "called it".into(),
    };
    assert!(events.contains(&called), "{events:?}");
    assert!(is_asked(&core, &mut bus, (id, GIVEN)).await);
}

#[tokio::test]
async fn what_waits_is_handed_to_a_call_that_names_the_server_as_its_agent_was_given_it() {
    let fx = fixture();
    is_named(&fx, GIVEN);
    let core = core_with(&fx, Arc::new(FakeBackend::default())).await;
    let core = Arc::new(with_other(core, scripted()));
    let socket = core.serve_session_tools().expect("serves");
    let mut bus = core.subscribe();
    let (reader, writer) = (started_on(&core, OTHER), started_on(&core, CLAUDE));
    let mut read_as = async |server: &str| {
        core.session_send(reader, &format!("reads {writer} as {server}"))
            .expect("sends");
        called(&mut bus).await;
        core.peer_message(writer, reader, "a report")
            .expect("queues");
        let read = serde_json::json!({
            "session": reader, "tool": "read_session", "arguments": { "session_id": writer }
        });
        let answer = asked(&socket, read).await;
        let waits = core.session_queue(reader).expect("reads").len();
        core.session_interrupt(reader).expect("interrupts");
        // What still waits arrives in a turn of its own.
        turns(&mut bus, reader, 1 + waits).await;
        let text = answer["text"].as_str().expect("answers");
        (text.contains("a report"), waits)
    };
    assert_eq!(read_as("swarmed").await, (false, 1));
    assert_eq!(read_as(GIVEN).await, (true, 0));
}
