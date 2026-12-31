//! A Claude Code whose process ends by itself, against the real backend with a script in place of
//! Claude Code: from the moment its end is heard the session has no agent any more, so that whatever
//! is sent next starts another one and is answered.

use std::path::PathBuf;
use std::sync::Arc;

use swarmed_core::agent::{AgentEvent, Auth, ClaudeBackend, RemoteState};
use swarmed_core::{
    Attached, Core, Delivery, NewTaskOptions, SessionEvent, SessionOptions, SessionStatus, hooks,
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

fn core_on(fx: &common::Fixture, program: &std::path::Path) -> Core {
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
