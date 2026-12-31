//! An agent whose process ends by itself, against the real backends with scripts in place of the
//! agents. From the moment its end is heard the session has no agent any more, so that whatever is
//! sent next starts another one and is answered. And its end is heard whatever it left behind: a
//! server it started has its output open for as long as it runs.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use swarmed_core::agent::{AcpBackend, AgentEvent, Auth, ClaudeBackend, InAuto, RemoteState};
use swarmed_core::{
    AgentInfo, Attached, Core, Delivery, NewTaskOptions, SessionEvent, SessionOptions,
    SessionStatus, hooks,
};
use tokio::sync::broadcast::Receiver;

use crate::common::{self, fixture, next, turn};

/// Stands in for Claude Code. It answers each message in one turn that names its process, and
/// ends by itself where the message says so: `die`, then when, then how. Before that it reads
/// all that Swarmed asks of its own as a turn starts and ends: a question on its way to an agent
/// that has just gone fails to be written, by which Swarmed could notice the end. An agent that
/// goes while nothing is on its way has no such luck.
const CLAUDE: &str = r#"#!/bin/sh
say() { printf '%s\n' "$1"; }
text() {
    say "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"$1\"}]}}"
}
read_up_to() {
    while IFS= read -r asked; do
        case "$asked" in
        *"\"request_id\":\"$1\""*) return ;;
        esac
    done
}
ends() {
    read_up_to swarmed-context
    [ "$2" = "after its result" ] && read_up_to swarmed-settings
    case "$1" in
    *"by signal"*) kill -KILL $$ ;;
    *"with 143"*) exit 143 ;;
    esac
}
while IFS= read -r line; do
    case "$line" in
    *'"request_id":"swarmed-remote-control"'*)
        say '{"type":"control_response","response":{"subtype":"success","request_id":"swarmed-remote-control","response":{"session_url":"https://claude.ai/code/remote-1","bridge_session_id":"remote-1"}}}'
        ;;
    *'"type":"control_response"'*)
        text "told of a decision"
        ;;
    *'"type":"user"'*)
        say '{"type":"system","subtype":"init","session_id":"conversation-1","model":"made-up"}'
        text "process $$"
        case "$line" in
        *"die asking"*)
            say '{"type":"control_request","request_id":"ask-1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"ls"}}}'
            ends "$line"
            ;;
        *"die in the turn"*) ends "$line" ;;
        esac
        say '{"type":"result","subtype":"success","is_error":false,"result":"done"}'
        case "$line" in
        *"die after the turn"*) ends "$line" "after its result" ;;
        esac
        ;;
    esac
done
"#;

/// When the agent ends by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    /// Its turn is over: the session stands idle.
    Idle,
    InTurn,
    /// In its turn, with a permission request open.
    Asking,
}

/// How the agent's process ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum How {
    /// By a signal, which leaves no exit code.
    Signal,
    /// With exit code 143.
    Code,
}

const EVERY_END: [(When, How); 4] = [
    (When::Idle, How::Signal),
    (When::Idle, How::Code),
    (When::InTurn, How::Signal),
    (When::InTurn, How::Code),
];

/// The message that has the script end so.
fn last_message(when: When, how: How) -> String {
    let when = match when {
        When::Idle => "after the turn",
        When::InTurn => "in the turn",
        When::Asking => "asking",
    };
    let how = match how {
        How::Signal => "by signal",
        How::Code => "with 143",
    };
    format!("die {when} {how}")
}

/// A core on the script, with a task.
struct Bench {
    fx: common::Fixture,
    core: Core,
    program: PathBuf,
}

impl Bench {
    async fn new() -> Self {
        let fx = fixture();
        let program = fx.repo.with_file_name("claude");
        common::executable(&program, CLAUDE);
        let core = core_on(&fx, &program);
        core.project_add(&fx.repo, None).await.expect("test setup");
        core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
            .await
            .expect("test setup");
        Self { fx, core, program }
    }

    fn session(&self) -> i64 {
        let session = self
            .core
            .session_new("demo", "one", &SessionOptions::default());
        session.expect("test setup").id
    }

    /// A session whose agent has just been heard to end so, the process it had, and the stream
    /// of events right after that. Nothing is awaited in between.
    async fn dead(&self, when: When, how: How) -> (i64, String, Receiver<SessionEvent>) {
        let id = self.session();
        let mut bus = self.core.subscribe();
        self.core
            .session_start(id, Auth::default())
            .expect("starts");
        self.core
            .session_send(id, &last_message(when, how))
            .expect("sends");
        let (events, code) = until_exit(&mut bus, id).await;
        assert_eq!(code, (how == How::Code).then_some(143), "{events:?}");
        let over = events
            .iter()
            .any(|event| matches!(event, AgentEvent::TurnDone { .. }));
        assert_eq!(over, when == When::Idle, "{events:?}");
        (id, process(&events), bus)
    }

    fn status(&self, id: i64) -> SessionStatus {
        self.core.session(id).expect("exists").status
    }
}

fn core_on(fx: &common::Fixture, program: &Path) -> Core {
    let backend = ClaudeBackend {
        program: program.to_path_buf(),
    };
    Core::with_backend(fx.paths.clone(), Arc::new(backend)).expect("opens")
}

/// The session's events up to its agent's end, and the exit code.
async fn until_exit(bus: &mut Receiver<SessionEvent>, id: i64) -> (Vec<AgentEvent>, Option<i32>) {
    let mut events = vec![];
    loop {
        let published = next(bus).await;
        if published.session_id != id {
            continue;
        }
        if let AgentEvent::Exited { code, .. } = published.event {
            return (events, code);
        }
        events.push(published.event);
    }
}

/// The process that answered, by what the script said in the turn.
fn process(events: &[AgentEvent]) -> String {
    let said = events.iter().find_map(|event| match event {
        AgentEvent::Text { text } => text.strip_prefix("process "),
        _ => None,
    });
    said.unwrap_or_else(|| panic!("nothing answered: {events:?}"))
        .to_string()
}

/// Waits for the turn that answers what was just sent, and checks that another process than
/// `dead` answered it.
async fn answered_by_another(bus: &mut Receiver<SessionEvent>, id: i64, dead: &str) {
    let events = turn(bus, id).await;
    assert_ne!(process(&events), dead, "{events:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_that_ended_is_not_running_from_the_moment_its_end_is_heard() {
    for (when, how) in EVERY_END {
        let bench = Bench::new().await;
        let (id, ..) = bench.dead(when, how).await;
        let running = bench.core.running_sessions();
        assert_eq!(running, Vec::<i64>::new(), "{when:?} {how:?}");
        let stands = match how {
            How::Signal => SessionStatus::Idle,
            How::Code => SessionStatus::Errored,
        };
        assert_eq!(bench.status(id), stands, "{when:?} {how:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn another_swarmed_can_start_the_session_from_the_moment_the_end_is_heard() {
    for (when, how) in EVERY_END {
        let bench = Bench::new().await;
        let there = core_on(&bench.fx, &bench.program);
        let (id, dead, _) = bench.dead(when, how).await;
        let started = there.session_start(id, Auth::default());
        assert!(started.is_ok(), "{when:?} {how:?}: {started:?}");
        let mut bus = there.subscribe();
        there.session_send(id, "hello").expect("sends");
        answered_by_another(&mut bus, id, &dead).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn going_on_after_the_end_starts_another_agent() {
    for when in [When::Idle, When::InTurn] {
        let bench = Bench::new().await;
        let (id, dead, mut bus) = bench.dead(when, How::Code).await;
        bench
            .core
            .session_go_on(id, Auth::default())
            .expect("goes on");
        answered_by_another(&mut bus, id, &dead).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_typed_after_the_end_starts_another_agent() {
    for (when, how) in EVERY_END {
        let bench = Bench::new().await;
        let (id, dead, mut bus) = bench.dead(when, how).await;
        bench
            .core
            .session_message(id, "hello", &Attached::default(), Auth::default())
            .expect("sends");
        answered_by_another(&mut bus, id, &dead).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_another_session_leaves_after_the_end_starts_another_agent() {
    for (when, how) in EVERY_END {
        let bench = Bench::new().await;
        let from = bench.session();
        let (id, dead, mut bus) = bench.dead(when, how).await;
        let left = bench.core.peer_message(from, id, "hello").expect("leaves");
        assert_eq!(left, Delivery::Sent, "{when:?} {how:?}");
        answered_by_another(&mut bus, id, &dead).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_queue_sent_after_the_end_starts_another_agent() {
    for (when, how) in EVERY_END {
        let bench = Bench::new().await;
        let (id, dead, mut bus) = bench.dead(when, how).await;
        bench.core.session_enqueue(id, "hello").expect("queues");
        bench
            .core
            .session_resume_queue(id, Auth::default())
            .expect("sends");
        answered_by_another(&mut bus, id, &dead).await;
        assert_eq!(bench.core.session_queue(id).expect("reads"), []);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_permission_request_goes_with_the_agent_that_asked() {
    for how in [How::Signal, How::Code] {
        let bench = Bench::new().await;
        let (id, dead, mut bus) = bench.dead(When::Asking, how).await;
        let stands = bench.status(id);
        assert_ne!(stands, SessionStatus::Waiting, "{how:?}");
        let before = bench.core.session_events(id).expect("reads");
        let asked = |event: &AgentEvent| matches!(event, AgentEvent::PermissionRequest { .. });
        assert!(before.iter().any(asked), "{before:?}");

        // Whether it is refused or passed over is no matter: it changes nothing.
        bench.core.session_allow(id, "ask-1").ok();
        assert_eq!(bench.core.session_events(id).expect("reads"), before);
        assert_eq!(bench.status(id), stands, "{how:?}");

        // Nor does it reach the agent that comes after, which never asked.
        bench
            .core
            .session_start(id, Auth::default())
            .expect("starts");
        bench.core.session_allow(id, "ask-1").expect("passed over");
        bench.core.session_send(id, "hello").expect("sends");
        let events = turn(&mut bus, id).await;
        assert_ne!(process(&events), dead, "{events:?}");
        let told = AgentEvent::Text {
            text: "told of a decision".to_string(),
        };
        assert!(!events.contains(&told), "{events:?}");
    }
}

/// How Remote Control stood, each time it changed, as the session recorded it, with the session
/// on claude.ai it was of.
fn remote_control(core: &Core, id: i64) -> Vec<(RemoteState, Option<String>)> {
    let events = core.session_events(id).expect("reads");
    let states = events.into_iter().filter_map(|event| match event {
        AgentEvent::RemoteControl {
            state, remote_id, ..
        } => Some((state, remote_id)),
        _ => None,
    });
    states.collect()
}

/// Waits until the session's Remote Control is on.
async fn until_on(bus: &mut Receiver<SessionEvent>, id: i64) {
    loop {
        let published = next(bus).await;
        let on = matches!(
            published.event,
            AgentEvent::RemoteControl {
                state: RemoteState::On,
                ..
            }
        );
        if published.session_id == id && on {
            return;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_control_is_paused_by_the_end_and_asked_for_again_by_the_next_agent() {
    for (when, how) in EVERY_END {
        let bench = Bench::new().await;
        let id = bench.session();
        let mut bus = bench.core.subscribe();
        bench
            .core
            .session_remote_control(id, true, Auth::Subscription)
            .expect("turns it on");
        until_on(&mut bus, id).await;
        bench
            .core
            .session_send(id, &last_message(when, how))
            .expect("sends");
        until_exit(&mut bus, id).await;
        let there = || Some("remote-1".to_string());
        let paused = [
            (RemoteState::Starting, None),
            (RemoteState::On, there()),
            (RemoteState::Paused, there()),
        ];
        assert_eq!(remote_control(&bench.core, id), paused, "{when:?} {how:?}");

        bench
            .core
            .session_start(id, Auth::Subscription)
            .expect("starts");
        until_on(&mut bus, id).await;
        let again = [(RemoteState::Starting, there()), (RemoteState::On, there())];
        let recorded = remote_control(&bench.core, id);
        assert_eq!(recorded[..3], paused, "{when:?} {how:?}");
        assert_eq!(recorded[3..], again, "{when:?} {how:?}");
    }
}

/// What both agents below are made of: `ends` does what the message says. An agent that leaves
/// something behind starts it with the one output it names, and notes its process in `child`. It
/// says a last word once there is a file `go`, and notes that it could, in `alive`.
const LEAVING: &str = r#"#!/bin/sh
here=${0%/*}
say() { printf '%s\n' "$1"; }
until_go() { while [ ! -e "$here/go" ]; do sleep 0.02; done; }
left() {
    until_go
    echo "a last word"
    echo "a last word" >&2
    : >"$here/alive"
    exec sleep 120
}
ends() {
    echo "why it ended" >&2
    case "$1" in
    *"leave stdout held"*) left 2>/dev/null & ;;
    *"leave stderr held"*) left >/dev/null & ;;
    *"close stdout"*)
        exec >&-
        : >"$here/closed"
        until_go
        exit 7
        ;;
    esac
    echo $! >"$here/child"
    exit 143
}
"#;

/// Claude Code, as far as it takes to end in a turn.
const CLAUDE_LEAVING: &str = r#"
while IFS= read -r line; do
    case "$line" in
    *'"type":"user"'*) ends "$line" ;;
    esac
done
"#;

/// An ACP agent, as far as it takes to end in a turn.
const ACP_LEAVING: &str = r#"
answer() { say "{\"jsonrpc\":\"2.0\",\"id\":$1,\"result\":$2}"; }
while IFS= read -r line; do
    id=${line#*'"id":'}
    id=${id%%[,\}]*}
    case "$line" in
    *'"method":"initialize"'*) answer "$id" '{"protocolVersion":1,"agentCapabilities":{}}' ;;
    *'"method":"session/new"'*) answer "$id" '{"sessionId":"conversation-1"}' ;;
    *'"method":"session/prompt"'*) ends "$line" ;;
    esac
done
"#;

/// The agents that run as a process of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Agent {
    Claude,
    Acp,
}

/// A session on one of the agents made of [`LEAVING`], in a core of its own.
struct Leaving {
    /// What the agent left behind. Before the folder that says what that is.
    _left: Left,
    fx: common::Fixture,
    core: Core,
    id: i64,
}

/// What an agent left behind, by the file that names its process: ended with this.
struct Left(PathBuf);

impl Drop for Left {
    fn drop(&mut self) {
        // No file: the agent never got as far as leaving anything.
        let Ok(process) = std::fs::read_to_string(&self.0) else {
            return;
        };
        let ended = std::process::Command::new("kill")
            .arg(process.trim())
            .status();
        ended.expect("runs");
    }
}

impl Leaving {
    async fn on(agent: Agent) -> Self {
        let fx = fixture();
        let program = fx.repo.with_file_name("agent");
        let speaks = match agent {
            Agent::Claude => CLAUDE_LEAVING,
            Agent::Acp => ACP_LEAVING,
        };
        common::executable(&program, &format!("{LEAVING}{speaks}"));
        let mut core = core_on(&fx, &program);
        if agent == Agent::Acp {
            core.add_agent(acp_info(), Arc::new(acp_backend(&program)));
        }
        core.project_add(&fx.repo, None).await.expect("test setup");
        core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
            .await
            .expect("test setup");
        let options = SessionOptions {
            agent: (agent == Agent::Acp).then(|| acp_info().id),
            ..SessionOptions::default()
        };
        let session = core.session_new("demo", "one", &options);
        let id = session.expect("test setup").id;
        core.session_start(id, Auth::default()).expect("starts");
        Self {
            _left: Left(fx.repo.with_file_name("child")),
            fx,
            core,
            id,
        }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.fx.repo.with_file_name(name)
    }

    /// Waits until a script has made the file `name`.
    async fn until_made(&self, name: &str) {
        let made = tokio::time::timeout(Duration::from_secs(5), made(&self.file(name))).await;
        made.unwrap_or_else(|_| panic!("there is no {name}"));
    }
}

async fn made(file: &Path) {
    while !file.exists() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn acp_info() -> AgentInfo {
    AgentInfo {
        id: "scripted".into(),
        name: "Scripted".into(),
        models: vec![],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: None,
        hears_mid_turn: false,
        sends_to_background: false,
        usage: None,
    }
}

fn acp_backend(program: &Path) -> AcpBackend {
    AcpBackend {
        program: program.to_path_buf(),
        args: vec![],
        env: vec![],
        default_model: None,
        in_auto: InAuto::AsksNothing,
    }
}

/// The exit code and what was said on stderr, once the session's agent is heard to have ended.
async fn how_it_ended(bus: &mut Receiver<SessionEvent>, id: i64) -> (Option<i32>, String) {
    loop {
        let published = next(bus).await;
        if let AgentEvent::Exited { code, stderr } = published.event
            && published.session_id == id
        {
            return (code, stderr);
        }
    }
}

/// An agent that ended while what it left behind holds its `output` open is heard to have ended,
/// with all it said, and what it left goes on.
async fn ends_though_held(agent: Agent, output: &str) {
    let leaving = Leaving::on(agent).await;
    let mut bus = leaving.core.subscribe();
    leaving
        .core
        .session_send(leaving.id, &format!("leave {output} held"))
        .expect("sends");
    let (code, stderr) = how_it_ended(&mut bus, leaving.id).await;
    assert_eq!((code, stderr.trim()), (Some(143), "why it ended"));
    assert_eq!(leaving.core.running_sessions(), Vec::<i64>::new());
    // Not even writing to that output ends it.
    std::fs::write(leaving.file("go"), "").expect("writes");
    leaving.until_made("alive").await;
}

#[tokio::test]
async fn a_claude_code_that_ended_is_heard_though_a_child_holds_its_stdout() {
    ends_though_held(Agent::Claude, "stdout").await;
}

#[tokio::test]
async fn a_claude_code_that_ended_is_heard_though_a_child_holds_its_stderr() {
    ends_though_held(Agent::Claude, "stderr").await;
}

#[tokio::test]
async fn an_acp_agent_that_ended_is_heard_though_a_child_holds_its_stdout() {
    ends_though_held(Agent::Acp, "stdout").await;
}

#[tokio::test]
async fn an_acp_agent_that_ended_is_heard_though_a_child_holds_its_stderr() {
    ends_though_held(Agent::Acp, "stderr").await;
}

#[tokio::test]
async fn an_agent_that_closes_its_output_and_lives_on_has_not_ended() {
    for agent in [Agent::Claude, Agent::Acp] {
        let leaving = Leaving::on(agent).await;
        let mut bus = leaving.core.subscribe();
        leaving
            .core
            .session_send(leaving.id, "close stdout")
            .expect("sends");
        leaving.until_made("closed").await;
        assert_eq!(leaving.core.running_sessions(), [leaving.id], "{agent:?}");
        std::fs::write(leaving.file("go"), "").expect("writes");
        // The code it ends with after that, so nothing was taken for its end before.
        let (code, _) = how_it_ended(&mut bus, leaving.id).await;
        assert_eq!(code, Some(7), "{agent:?}");
    }
}
