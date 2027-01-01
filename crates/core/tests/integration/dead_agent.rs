//! An agent whose process ends by itself, against the real backends with scripts in place of the
//! agents. From the moment its end is heard the session has no agent any more, so that whatever is
//! sent next starts another one and is answered. And its end is heard whatever it left behind: a
//! server it started has its output open for as long as it runs. A message it never took in waits
//! in the queue again, for the user to send: nothing starts an agent for it over and over. However
//! it ended, by an exit code or a signal, its session stopped with an error and says so.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use swarmed_core::agent::{AcpBackend, AgentEvent, Auth, ClaudeBackend, InAuto, RemoteState};
use swarmed_core::{
    AgentInfo, Attached, CONTINUE_MESSAGE, Core, Delivery, Error, NewSchedule, NewTaskOptions,
    NoticeKind, RunKind, ScheduleRule, ScheduleTarget, SessionEvent, SessionOptions, SessionStatus,
    hooks,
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

/// An ACP agent that does the same.
const ACP: &str = r#"#!/bin/sh
say() { printf '%s\n' "$1"; }
answer() { say "{\"jsonrpc\":\"2.0\",\"id\":$1,\"result\":$2}"; }
ends() {
    case "$1" in
    *"$2 by signal"*) kill -KILL $$ ;;
    *"$2 with 143"*) exit 143 ;;
    esac
}
while IFS= read -r line; do
    id=${line#*'"id":'}
    id=${id%%[,\}]*}
    case "$line" in
    *'"method":"initialize"'*)
        answer "$id" '{"protocolVersion":1,"agentCapabilities":{"loadSession":true}}'
        ;;
    *'"method":"session/new"'*) answer "$id" '{"sessionId":"conversation-1"}' ;;
    *'"method":"session/load"'*) answer "$id" '{}' ;;
    *'"method":"session/prompt"'*)
        say '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"conversation-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"process '$$'"}}}}'
        ends "$line" "die in the turn"
        answer "$id" '{"stopReason":"end_turn"}'
        ends "$line" "die after the turn"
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
    /// What its sessions run on.
    agent: Agent,
}

impl Bench {
    async fn new() -> Self {
        Self::on(Agent::Claude).await
    }

    async fn on(agent: Agent) -> Self {
        let fx = fixture();
        let program = fx.repo.with_file_name("agent");
        let script = match agent {
            Agent::Claude => CLAUDE,
            Agent::Acp => ACP,
        };
        common::executable(&program, script);
        let mut core = core_on(&fx, &program);
        if agent == Agent::Acp {
            core.add_agent(acp_info(), Arc::new(acp_backend(&program)));
        }
        core.project_add(&fx.repo, None).await.expect("test setup");
        core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
            .await
            .expect("test setup");
        Self {
            fx,
            core,
            program,
            agent,
        }
    }

    fn session(&self) -> i64 {
        let session = self.core.session_new("demo", "one", &self.agent.options());
        session.expect("test setup").id
    }

    /// A session whose agent has just been heard to end so, the process it had, and the stream
    /// of events right after that. Nothing is awaited in between.
    async fn dead(&self, when: When, how: How) -> (i64, String, Receiver<SessionEvent>) {
        let (id, dead, _, bus) = self.died(when, how).await;
        (id, dead, bus)
    }

    /// As [`Bench::dead`], with the agent's end as it was heard before the stream.
    async fn died(
        &self,
        when: When,
        how: How,
    ) -> (i64, String, SessionEvent, Receiver<SessionEvent>) {
        let id = self.session();
        let mut bus = self.core.subscribe();
        self.core
            .session_start(id, Auth::default())
            .expect("starts");
        self.core
            .session_send(id, &last_message(when, how))
            .expect("sends");
        let (events, end) = until_exit(&mut bus, id).await;
        let by = match end.event {
            AgentEvent::Exited { code, signal, .. } => (code, signal),
            _ => (None, None),
        };
        let expected = match how {
            How::Signal => (None, Some(9)),
            How::Code => (Some(143), None),
        };
        assert_eq!(by, expected, "{events:?}");
        let over = events
            .iter()
            .any(|event| matches!(event, AgentEvent::TurnDone { .. }));
        assert_eq!(over, when == When::Idle, "{events:?}");
        (id, process(&events), end, bus)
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

/// The session's events up to its agent's end, and that end.
async fn until_exit(bus: &mut Receiver<SessionEvent>, id: i64) -> (Vec<AgentEvent>, SessionEvent) {
    let mut events = vec![];
    loop {
        let published = next(bus).await;
        if published.session_id != id {
            continue;
        }
        if matches!(published.event, AgentEvent::Exited { .. }) {
            return (events, published);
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
        let stands = bench.status(id);
        assert_eq!(stands, SessionStatus::Errored, "{when:?} {how:?}");
    }
}

/// What tells the user of an agent killed `when`, and how the session goes on from there.
async fn killed(agent: Agent, when: When) {
    let bench = Bench::on(agent).await;
    let core = &bench.core;
    let (id, dead, end, mut bus) = bench.died(when, How::Signal).await;
    let session = core.session(id).expect("exists");
    let stands = (session.status, session.unread);
    assert_eq!(stands, (SessionStatus::Errored, true), "{agent:?} {when:?}");
    let notice = core.notice_for(&end).expect("reads").map(|it| it.kind);
    assert_eq!(notice, Some(NoticeKind::Failed), "{agent:?} {when:?}");
    let waiting = core.session_waiting(id).expect("reads").events;
    assert_eq!(waiting, [end.event], "{agent:?} {when:?}");

    let next = match when {
        When::Idle => core.session_message(id, "hello", &Attached::default(), Auth::default()),
        When::InTurn | When::Asking => core.session_go_on(id, Auth::default()),
    };
    next.expect("starts another");
    answered_by_another(&mut bus, id, &dead).await;
    assert_eq!(bench.status(id), SessionStatus::Idle, "{agent:?} {when:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_killed_in_its_turn_is_told_of_and_goes_on_when_asked() {
    for agent in [Agent::Claude, Agent::Acp] {
        killed(agent, When::InTurn).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_killed_while_idle_is_told_of_and_the_next_message_starts_another() {
    for agent in [Agent::Claude, Agent::Acp] {
        killed(agent, When::Idle).await;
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
    for (when, how) in EVERY_END {
        let bench = Bench::new().await;
        let (id, dead, mut bus) = bench.dead(when, how).await;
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
        assert_eq!(stands, SessionStatus::Errored, "{how:?}");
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

impl Agent {
    /// What a session on it is made with.
    fn options(self) -> SessionOptions {
        SessionOptions {
            agent: (self == Self::Acp).then(|| acp_info().id),
            ..SessionOptions::default()
        }
    }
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
        let session = core.session_new("demo", "one", &agent.options());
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
        if let AgentEvent::Exited { code, stderr, .. } = published.event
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

/// What both agents below are made of. Each notes its start, and every message it reads, in files
/// named after its own. It ends at once if there is a file `ends-at-start`, and on reading a
/// message if there is one `last-words`, saying what that holds: the next time too only if there
/// is one `ends-always`.
const READING: &str = r#"#!/bin/sh
echo started >>"$0.starts"
[ -e "${0%/*}/ends-at-start" ] && exit 143
say() { printf '%s\n' "$1"; }
reads() {
    printf '%s\n' "$1" >>"$0.read"
    words=${0%/*}/last-words
    [ -e "$words" ] || return 0
    cat "$words"
    [ -e "${0%/*}/ends-always" ] || rm "$words"
    exit 143
}
"#;

/// Claude Code, answering each message in one turn that names its process.
const CLAUDE_READING: &str = r#"
while IFS= read -r line; do
    case "$line" in
    *'"type":"user"'*)
        reads "$line"
        say '{"type":"system","subtype":"init","session_id":"conversation-1","model":"made-up"}'
        say '{"type":"assistant","message":{"content":[{"type":"text","text":"process '$$'"}]}}'
        say '{"type":"result","subtype":"success","is_error":false,"result":"done"}'
        ;;
    esac
done
"#;

/// An ACP agent that does the same.
const ACP_READING: &str = r#"
answer() { say "{\"jsonrpc\":\"2.0\",\"id\":$1,\"result\":$2}"; }
while IFS= read -r line; do
    id=${line#*'"id":'}
    id=${id%%[,\}]*}
    case "$line" in
    *'"method":"initialize"'*)
        answer "$id" '{"protocolVersion":1,"agentCapabilities":{"loadSession":true}}'
        ;;
    *'"method":"session/new"'*) answer "$id" '{"sessionId":"conversation-1"}' ;;
    *'"method":"session/load"'*) answer "$id" '{}' ;;
    *'"method":"session/prompt"'*)
        reads "$line"
        say '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"conversation-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"process '$$'"}}}}'
        answer "$id" '{"stopReason":"end_turn"}'
        ;;
    esac
done
"#;

/// A core that keeps house, with a task and both agents made of [`READING`].
struct Reading {
    fx: common::Fixture,
    core: Arc<Core>,
}

impl Reading {
    async fn new() -> Self {
        let fx = fixture();
        let (claude, acp) = (
            fx.repo.with_file_name("claude"),
            fx.repo.with_file_name("acp"),
        );
        common::executable(&claude, &format!("{READING}{CLAUDE_READING}"));
        common::executable(&acp, &format!("{READING}{ACP_READING}"));
        let mut core = core_on(&fx, &claude);
        core.add_agent(acp_info(), Arc::new(acp_backend(&acp)));
        core.project_add(&fx.repo, None).await.expect("test setup");
        core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
            .await
            .expect("test setup");
        core.arrive().expect("arrives");
        Self {
            fx,
            core: Arc::new(core),
        }
    }

    fn session(&self, agent: Agent) -> i64 {
        let session = self.core.session_new("demo", "one", &agent.options());
        session.expect("test setup").id
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.fx.repo.with_file_name(name), text).expect("writes");
    }

    fn remove(&self, name: &str) {
        std::fs::remove_file(self.fx.repo.with_file_name(name)).expect("removes");
    }

    /// The lines of a file beside the agents, none if it is not there.
    fn lines(&self, name: &str) -> Vec<String> {
        let text = std::fs::read_to_string(self.fx.repo.with_file_name(name)).unwrap_or_default();
        text.lines().map(str::to_string).collect()
    }

    /// How often Claude Code was started.
    fn starts(&self) -> usize {
        self.lines("claude.starts").len()
    }

    /// What waits for the session, and which session left it.
    fn waiting(&self, id: i64) -> Vec<(String, Option<i64>)> {
        let queue = self.core.session_queue(id).expect("reads");
        let waiting = queue.into_iter().map(|it| (it.text, it.from_session));
        waiting.collect()
    }

    fn status(&self, id: i64) -> SessionStatus {
        self.core.session(id).expect("exists").status
    }

    /// Changes a row of the database, as its time coming does.
    fn sets(&self, sql: &str, id: i64) {
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = i64::try_from(since.expect("after 1970").as_secs()).expect("fits");
        let db = rusqlite::Connection::open(self.fx.paths.db_file()).expect("opens");
        let set = db.execute(sql, rusqlite::params![id, now - 1]);
        assert_eq!(set.expect("writes"), 1);
    }

    /// A schedule that is to send `prompt` into session `id` in an hour.
    fn scheduled(&self, id: i64, prompt: &str) -> i64 {
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = i64::try_from(since.expect("after 1970").as_secs()).expect("fits");
        let new = NewSchedule {
            prompt: prompt.to_string(),
            rule: ScheduleRule::Once { at: now + 3600 },
            target: ScheduleTarget::Session { session_id: id },
            images: Vec::new(),
        };
        let all = self.core.schedule_add(&new).expect("adds");
        all.last().expect("kept").id
    }
}

/// Claude Code as a turn begins.
const OPENED: &str = r#"{"type":"system","subtype":"init","session_id":"c-1","model":"made-up"}"#;

/// Claude Code at a command it never says back.
const COMPACTING: &str = r#"{"type":"system","subtype":"status","status":"compacting"}"#;

const SCHEDULE_DUE: &str = "UPDATE schedules SET next_at = ?2 WHERE id = ?1";
const LIMIT_RESET: &str = "UPDATE sessions SET continue_at = ?2 WHERE id = ?1";

/// Waits until the session has no agent any more.
async fn until_gone(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64) {
    while core.running_sessions().contains(&id) {
        next(bus).await;
    }
}

#[tokio::test]
async fn a_message_its_agent_died_on_reading_waits_with_its_sender_and_is_answered_when_sent() {
    for agent in [Agent::Claude, Agent::Acp] {
        let bench = Reading::new().await;
        let (from, id) = (bench.session(Agent::Claude), bench.session(agent));
        bench.write("last-words", "");
        let mut bus = bench.core.subscribe();
        let left = bench.core.peer_message(from, id, "hello");
        assert_eq!(left.expect("leaves"), Delivery::Sent, "{agent:?}");
        until_exit(&mut bus, id).await;
        let waiting = bench.waiting(id);
        assert_eq!((waiting.len(), waiting[0].1), (1, Some(from)), "{agent:?}");
        assert!(waiting[0].0.contains("hello"), "{waiting:?}");
        assert_eq!(bench.status(id), SessionStatus::Errored, "{agent:?}");

        let resumed = bench.core.session_resume_queue(id, Auth::default());
        resumed.expect("sends");
        let events = turn(&mut bus, id).await;
        process(&events);
        assert_eq!(bench.waiting(id), [], "{agent:?}");
    }
}

#[tokio::test]
async fn a_message_its_agent_took_in_before_it_died_does_not_wait_again() {
    // As Claude Code streams an answer: each starts the same, whatever its first piece is.
    let piece = |delta: &str| {
        let start = r#"{"type":"stream_event","event":{"type":"message_start","message":{"usage":{"input_tokens":3,"output_tokens":1}}}}"#;
        format!(
            r#"{start}
{{"type":"stream_event","event":{{"type":"content_block_delta","index":0,"delta":{delta}}}}}"#
        )
    };
    let said_back = r#"{"type":"user","isReplay":true,"message":{"role":"user","content":[{"type":"text","text":"hello"}]}}"#;
    let reply = piece(r#"{"type":"text_delta","text":"On"}"#);
    let thought = piece(r#"{"type":"thinking_delta","thinking":"First, the tests"}"#);
    let acp_thought = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"conversation-1","update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"First, the tests"}}}}"#;
    let signs = [
        (Agent::Claude, "/compact", OPENED),
        (Agent::Claude, "hello", said_back),
        (Agent::Claude, "hello", &reply),
        (Agent::Claude, "hello", &thought),
        (Agent::Claude, "/compact", COMPACTING),
        (Agent::Acp, "hello", acp_thought),
    ];
    for (agent, message, sign) in signs {
        let bench = Reading::new().await;
        let id = bench.session(agent);
        bench.write("last-words", &format!("{sign}\n"));
        let mut bus = bench.core.subscribe();
        bench
            .core
            .session_start(id, Auth::default())
            .expect("starts");
        bench.core.session_send(id, message).expect("sends");
        until_exit(&mut bus, id).await;
        assert_eq!(bench.waiting(id), [], "{sign}");
        let read = format!("{agent:?}.read").to_lowercase();
        assert_eq!(bench.lines(&read).len(), 1, "{sign}");
    }
}

#[tokio::test]
async fn that_its_conversation_opened_does_not_say_an_agent_took_a_message_in() {
    // An ACP agent says so before it is given anything, a command too.
    let opened = format!("{OPENED}\n");
    let said = [
        (Agent::Claude, "hello", opened.as_str()),
        (Agent::Acp, "hello", ""),
        (Agent::Acp, "/compact", ""),
    ];
    for (agent, message, last_words) in said {
        let bench = Reading::new().await;
        let id = bench.session(agent);
        bench.write("last-words", last_words);
        let mut bus = bench.core.subscribe();
        bench
            .core
            .session_start(id, Auth::default())
            .expect("starts");
        bench.core.session_send(id, message).expect("sends");
        until_exit(&mut bus, id).await;
        let waits = [(message.to_string(), None)];
        assert_eq!(bench.waiting(id), waits, "{agent:?}");
    }
}

/// What sends a message to a session and starts its agent for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sender {
    /// The user, writing to it.
    Direct,
    /// The user, sending what waits.
    Queue,
    Schedule,
    LimitReset,
}

/// Has `sender` send a message to session `id`, and says what waits if no agent takes it in.
async fn sent_by(bench: &Reading, sender: Sender, id: i64) -> Result<&'static str, Error> {
    let core = &bench.core;
    match sender {
        Sender::Direct => core
            .session_message(id, "hello", &Attached::default(), Auth::default())
            .map(|()| "hello"),
        Sender::Queue => {
            core.session_enqueue(id, "hello").expect("queues");
            // Refused if the agent has ended by then, and the message still waits.
            core.session_resume_queue(id, Auth::default()).ok();
            Ok("hello")
        }
        Sender::Schedule => {
            let schedule = bench.scheduled(id, "hello");
            bench.sets(SCHEDULE_DUE, schedule);
            assert_eq!(core.schedules_due().await.expect("runs"), Some(schedule));
            Ok("hello")
        }
        Sender::LimitReset => {
            bench.sets(LIMIT_RESET, id);
            core.continue_due().ok();
            Ok(CONTINUE_MESSAGE)
        }
    }
}

/// An agent that ends each time it is started, as `ends` says, is started for a message `sender`
/// sends, and then no more by itself: what it did not take in waits.
async fn started_for_nothing(ends: &str, sender: Sender) {
    let bench = Reading::new().await;
    let id = bench.session(Agent::Claude);
    bench.write("last-words", "");
    bench.write(ends, "");
    let mut bus = bench.core.subscribe();
    let sent = sent_by(&bench, sender, id).await;
    until_gone(&bench.core, &mut bus, id).await;
    // Started once more only for what the user sends now, and only if nothing was recorded.
    let most = if (ends, sender) == ("ends-at-start", Sender::Direct) {
        2
    } else {
        1
    };
    let starts = bench.starts();
    assert!((1..=most).contains(&starts), "{ends} {sender:?}: {starts}");
    let waits: Vec<_> = sent
        .iter()
        .map(|text| ((*text).to_string(), None))
        .collect();
    assert_eq!(bench.waiting(id), waits, "{ends} {sender:?}");
    assert_ne!(bench.status(id), SessionStatus::Working);

    // What looks again and again for something to send finds nothing.
    assert_eq!(bench.core.schedules_due().await.expect("looks"), None);
    assert_eq!(bench.core.continue_due().expect("looks"), None);
    assert_eq!(bench.core.switch_due().expect("looks"), None);
    assert_eq!(bench.core.running_sessions(), Vec::<i64>::new());
    assert_eq!(bench.starts(), starts, "{ends} {sender:?}");
}

#[tokio::test]
async fn an_agent_that_ends_on_every_message_is_not_started_again_and_again() {
    for sender in [
        Sender::Direct,
        Sender::Queue,
        Sender::Schedule,
        Sender::LimitReset,
    ] {
        started_for_nothing("ends-always", sender).await;
    }
}

#[tokio::test]
async fn an_agent_that_ends_at_every_start_is_not_started_again_and_again() {
    for sender in [
        Sender::Direct,
        Sender::Queue,
        Sender::Schedule,
        Sender::LimitReset,
    ] {
        started_for_nothing("ends-at-start", sender).await;
    }
}

#[tokio::test]
async fn schedules_start_no_agent_for_what_one_ended_on_until_the_user_sends_it() {
    let bench = Reading::new().await;
    let id = bench.session(Agent::Claude);
    bench.write("last-words", "");
    bench.write("ends-always", "");
    let mut bus = bench.core.subscribe();
    let prompts = ["first", "second", "third"];
    let kinds = [RunKind::Sent, RunKind::Queued, RunKind::Queued];
    for (prompt, kind) in prompts.into_iter().zip(kinds) {
        let schedule = bench.scheduled(id, prompt);
        bench.sets(SCHEDULE_DUE, schedule);
        let ran = bench.core.schedules_due().await.expect("runs");
        assert_eq!(ran, Some(schedule), "{prompt}");
        until_gone(&bench.core, &mut bus, id).await;
        let kept = bench.core.schedule(schedule).expect("kept");
        assert_eq!(kept.last_kind, Some(kind), "{prompt}");
        assert_eq!(bench.starts(), 1, "{prompt}");
    }
    assert_eq!(bench.waiting(id), prompts.map(|it| (it.to_string(), None)));

    bench.remove("last-words");
    let resumed = bench.core.session_resume_queue(id, Auth::default());
    resumed.expect("sends");
    for _ in prompts {
        turn(&mut bus, id).await;
    }
    assert_eq!((bench.starts(), bench.waiting(id)), (2, vec![]));
}

/// A session with a schedule into it, whose agent ends on the message it is sent, having taken it
/// in: with nothing left to send, what `due` makes due meanwhile is all there is once that is heard.
async fn ended_with(
    due: impl FnOnce(&Reading, i64, i64),
) -> (Reading, i64, i64, Receiver<SessionEvent>) {
    let bench = Reading::new().await;
    let id = bench.session(Agent::Claude);
    let schedule = bench.scheduled(id, "hello");
    bench.write("last-words", &format!("{COMPACTING}\n"));
    let mut bus = bench.core.subscribe();
    let started = bench.core.session_start(id, Auth::default());
    started.expect("starts");
    bench.core.session_send(id, "hello").expect("sends");
    due(&bench, id, schedule);
    until_exit(&mut bus, id).await;
    (bench, id, schedule, bus)
}

/// What was just sent reached another agent, and nothing waits.
async fn reached_another(bench: &Reading, id: i64, bus: &mut Receiver<SessionEvent>) {
    process(&turn(bus, id).await);
    assert_eq!(bench.starts(), 2);
    assert_eq!(bench.waiting(id), []);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_schedule_that_runs_at_the_moment_of_the_end_reaches_another_agent() {
    let due = |bench: &Reading, _, schedule| bench.sets(SCHEDULE_DUE, schedule);
    let (bench, id, schedule, mut bus) = ended_with(due).await;
    let ran = bench.core.schedules_due().await.expect("runs");
    assert_eq!(ran, Some(schedule));
    reached_another(&bench, id, &mut bus).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_limit_that_resets_at_the_moment_of_the_end_reaches_another_agent() {
    let due = |bench: &Reading, id, _| bench.sets(LIMIT_RESET, id);
    let (bench, id, _, mut bus) = ended_with(due).await;
    let continued = bench.core.continue_due().expect("continues");
    assert_eq!(continued, Some(id));
    reached_another(&bench, id, &mut bus).await;
}

#[tokio::test]
async fn going_on_again_after_an_agent_died_on_it_sends_one_message_not_two() {
    let bench = Reading::new().await;
    let id = bench.session(Agent::Claude);
    bench.write("last-words", "");
    bench.write("ends-always", "");
    let mut bus = bench.core.subscribe();
    let typed = bench
        .core
        .session_message(id, "hello", &Attached::default(), Auth::default());
    typed.expect("sends");
    until_exit(&mut bus, id).await;
    let waiting = [CONTINUE_MESSAGE, "hello"].map(|text| (text.to_string(), None));
    for _ in 0..2 {
        bench
            .core
            .session_go_on(id, Auth::default())
            .expect("goes on");
        until_exit(&mut bus, id).await;
        assert_eq!(bench.waiting(id), waiting);
    }

    bench.remove("last-words");
    bench
        .core
        .session_go_on(id, Auth::default())
        .expect("goes on");
    let sent = |events: &[AgentEvent]| {
        let sent = events.iter().filter_map(|event| match event {
            AgentEvent::UserMessage {
                text, after_error, ..
            } => Some((text.clone(), *after_error)),
            _ => None,
        });
        sent.collect::<Vec<_>>()
    };
    let first = turn(&mut bus, id).await;
    assert_eq!(sent(&first), [(CONTINUE_MESSAGE.to_string(), true)]);
    // What waited goes after it, now that a turn ended well.
    let second = turn(&mut bus, id).await;
    assert_eq!(sent(&second), [("hello".to_string(), false)]);
    assert_eq!(bench.waiting(id), []);
}

#[tokio::test]
async fn a_forks_first_message_sent_again_still_carries_the_conversation_once() {
    let bench = Reading::new().await;
    let source = bench.session(Agent::Claude);
    let mut bus = bench.core.subscribe();
    bench
        .core
        .session_start(source, Auth::default())
        .expect("starts");
    bench
        .core
        .session_send(source, "the word is swordfish")
        .expect("sends");
    turn(&mut bus, source).await;

    let fork = bench.core.session_fork(source, None, Some(&acp_info().id));
    let fork = fork.expect("forks").id;
    bench.write("last-words", "");
    bench
        .core
        .session_start(fork, Auth::default())
        .expect("starts");
    bench
        .core
        .session_send(fork, "what was it?")
        .expect("sends");
    until_exit(&mut bus, fork).await;
    assert_eq!(bench.waiting(fork), [("what was it?".to_string(), None)]);
    let resumed = bench.core.session_resume_queue(fork, Auth::default());
    resumed.expect("sends");
    turn(&mut bus, fork).await;
    let read = bench.lines("acp.read");
    assert_eq!(read.len(), 2, "{read:?}");
    for message in read {
        assert_eq!(message.matches("swordfish").count(), 1, "{message}");
        assert_eq!(message.matches("what was it?").count(), 1, "{message}");
    }
}
