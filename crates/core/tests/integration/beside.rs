//! A session an agent starts with `beside`, shown beside the starter's where the user sees it:
//! only published, on the starter's id, and never stored.

use std::sync::Arc;

use serde_json::{Value, json};
use swarmed_core::agent::AgentEvent;
use swarmed_core::{Core, NewTaskOptions, Session, SessionEvent, SessionOptions, hooks};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::broadcast::Receiver;

use crate::common::{self, core_with_project, fixture, next};

/// A core in the window, with one task and its first session, serving the session tools.
async fn window(fx: &common::Fixture) -> (Arc<Core>, Session) {
    let mut core = core_with_project(fx).await;
    core.set_stays();
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let core = Arc::new(core);
    core.serve_session_tools().expect("serves");
    let starter = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    (core, starter)
}

/// What the tool server answers session `from`'s call of `tool` with `arguments`.
async fn call(core: &Arc<Core>, from: i64, tool: &str, arguments: Value) -> Value {
    // Serving already, it says where.
    let socket = core.serve_session_tools().expect("serves");
    let request = json!({ "session": from, "tool": tool, "arguments": arguments });
    let mut stream = UnixStream::connect(&socket).await.expect("connects");
    stream
        .write_all(format!("{request}\n").as_bytes())
        .await
        .expect("writes");
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .await
        .expect("reads");
    let reply: Value = serde_json::from_str(&line).expect("json");
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}

/// The one session of task `task` that is not `but`.
fn started_in(core: &Core, task: &str, but: i64) -> Session {
    let sessions = core.sessions("demo", task).expect("lists");
    let mut others = sessions.into_iter().filter(|session| session.id != but);
    others.next().expect("one was started")
}

/// Everything published until session `id`'s first turn ended: by then, whatever its start
/// published has long been heard.
async fn until_its_turn_ended(bus: &mut Receiver<SessionEvent>, id: i64) -> Vec<SessionEvent> {
    let mut heard = vec![];
    loop {
        let published = next(bus).await;
        let done =
            published.session_id == id && matches!(published.event, AgentEvent::TurnDone { .. });
        heard.push(published);
        if done {
            return heard;
        }
    }
}

/// The sessions `heard` asked to show beside another, with the session each was published on.
fn shown_beside(heard: &[SessionEvent]) -> Vec<(i64, i64)> {
    let beside = |published: &SessionEvent| match published.event {
        AgentEvent::Beside { session_id } => Some((published.session_id, session_id)),
        _ => None,
    };
    heard.iter().filter_map(beside).collect()
}

/// Whether anything session `id` keeps is an [`AgentEvent::Beside`].
fn keeps_beside(core: &Core, id: i64) -> bool {
    let events = core.session_events(id).expect("reads");
    events
        .iter()
        .any(|event| matches!(event, AgentEvent::Beside { .. }))
}

#[tokio::test]
async fn a_session_spawned_beside_is_shown_beside_its_starter_and_never_stored() {
    let fx = fixture();
    let (core, starter) = window(&fx).await;
    let mut bus = core.subscribe();

    let asked = json!({ "prompt": "Review it.", "beside": true });
    call(&core, starter.id, "spawn_session", asked).await;
    let child = started_in(&core, "one", starter.id);
    let heard = until_its_turn_ended(&mut bus, child.id).await;

    // Once, on the starter's id, naming the new session.
    assert_eq!(shown_beside(&heard), vec![(starter.id, child.id)]);
    let published = heard
        .iter()
        .find(|published| matches!(published.event, AgentEvent::Beside { .. }))
        .expect("heard");
    // It changes nothing of how the starter stands.
    assert_eq!((published.status, published.unread), (None, None));
    // The shape the window reads.
    let shape = serde_json::to_value(&published.event).expect("serialises");
    assert_eq!(shape, json!({ "type": "beside", "session_id": child.id }));
    // Never stored, in either session.
    assert!(!keeps_beside(&core, starter.id));
    assert!(!keeps_beside(&core, child.id));
}

#[tokio::test]
async fn a_session_spawned_without_beside_is_shown_nowhere_new() {
    let fx = fixture();
    let (core, starter) = window(&fx).await;
    let mut bus = core.subscribe();

    for (title, asked) in [
        (
            "Left out",
            json!({ "prompt": "Review it.", "title": "Left out" }),
        ),
        (
            "Said no",
            json!({ "prompt": "Review it.", "title": "Said no", "beside": false }),
        ),
    ] {
        call(&core, starter.id, "spawn_session", asked).await;
        let sessions = core.sessions("demo", "one").expect("lists");
        let child = sessions
            .into_iter()
            .find(|session| session.title == title)
            .expect("started");
        let heard = until_its_turn_ended(&mut bus, child.id).await;
        assert_eq!(shown_beside(&heard), vec![], "{title}");
    }
}

#[tokio::test]
async fn a_task_started_beside_shows_its_session_beside_its_starter_and_never_stores_it() {
    let fx = fixture();
    let (core, starter) = window(&fx).await;
    let mut bus = core.subscribe();

    let asked = json!({ "name": "watched", "prompt": "Do the work.", "beside": true });
    call(&core, starter.id, "start_task", asked).await;
    let child = started_in(&core, "watched", starter.id);
    let heard = until_its_turn_ended(&mut bus, child.id).await;

    assert_eq!(shown_beside(&heard), vec![(starter.id, child.id)]);
    // The window hears of the new task before it is asked to show its session.
    let tree = heard.iter().position(|published| {
        published.session_id == 0 && matches!(published.event, AgentEvent::TreeChanged)
    });
    let beside = heard
        .iter()
        .position(|published| matches!(published.event, AgentEvent::Beside { .. }));
    let (tree, beside) = (tree.expect("told"), beside.expect("asked"));
    assert!(tree < beside, "{tree} {beside}");
    assert!(!keeps_beside(&core, starter.id));
    assert!(!keeps_beside(&core, child.id));
}

#[tokio::test]
async fn a_task_started_without_beside_shows_its_session_nowhere_new() {
    let fx = fixture();
    let (core, starter) = window(&fx).await;
    let mut bus = core.subscribe();

    let asked = json!({ "name": "unwatched", "prompt": "Do the work." });
    call(&core, starter.id, "start_task", asked).await;
    let child = started_in(&core, "unwatched", starter.id);
    let heard = until_its_turn_ended(&mut bus, child.id).await;
    assert_eq!(shown_beside(&heard), vec![]);
}
