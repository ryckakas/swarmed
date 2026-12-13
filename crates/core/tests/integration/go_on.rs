//! Going on with a session whose agent stopped with an error, against the scripted fake agent:
//! its agent started again and sent the continue message, marked as Swarmed's; refused for a
//! session that did not stop with an error, a closed one, and one another Swarmed runs.

use std::sync::Arc;
use std::time::Duration;

use swarmed_core::agent::{AgentEvent, Auth, FakeBackend};
use swarmed_core::{
    CONTINUE_MESSAGE, Core, Error, NewTaskOptions, SessionOptions, SessionStatus, hooks,
};

use crate::common::{self, core_with_project, fixture, next, turn};

async fn core_with_task(fx: &common::Fixture) -> Core {
    let core = core_with_project(fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core
}

/// A session of the task with its agent running.
fn started(core: &Core) -> i64 {
    let session = core.session_new("demo", "one", &SessionOptions::default());
    let id = session.expect("test setup").id;
    core.session_start(id, Auth::default()).expect("starts");
    id
}

/// Has the session's agent exit with an error, and waits until it has gone.
async fn crashed(core: &Core, id: i64) {
    let mut bus = core.subscribe();
    core.session_send(id, "crash").expect("sends");
    loop {
        let published = next(&mut bus).await;
        let exited = matches!(published.event, AgentEvent::Exited { .. });
        if published.session_id == id && exited {
            break;
        }
    }
    for _ in 0..500 {
        if !core.running_sessions().contains(&id) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the agent of session {id} is still running");
}

fn status(core: &Core, id: i64) -> SessionStatus {
    core.session(id).expect("exists").status
}

/// The conversation's id, as the agent's first start reported it.
fn first_conversation(events: &[AgentEvent]) -> Option<&str> {
    events.iter().find_map(|event| match event {
        AgentEvent::Init {
            agent_session_id, ..
        } => Some(agent_session_id.as_str()),
        _ => None,
    })
}

#[tokio::test]
async fn a_session_that_stopped_with_an_error_goes_on_when_asked() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let id = started(&core);
    crashed(&core, id).await;
    assert_eq!(status(&core, id), SessionStatus::Errored);
    let before = core.session_events(id).expect("reads");
    let conversation = first_conversation(&before).expect("started").to_string();

    let mut bus = core.subscribe();
    core.session_go_on(id, Auth::default()).expect("goes on");
    let events = turn(&mut bus, id).await;

    // Sent as Swarmed's, never as typed.
    let sent = AgentEvent::UserMessage {
        text: CONTINUE_MESSAGE.to_string(),
        remote: false,
        outside: false,
        at_reset: false,
        after_error: true,
        from_session: None,
        scheduled: None,
        watched: None,
        pull_fix: None,
    };
    assert!(events.contains(&sent), "{events:?}");
    assert!(events.contains(&AgentEvent::Text {
        text: format!("echo: {CONTINUE_MESSAGE}")
    }));
    // The agent started again carries on the same conversation.
    assert_eq!(
        first_conversation(&events),
        Some(conversation.as_str()),
        "{events:?}"
    );
    assert_eq!(status(&core, id), SessionStatus::Idle);
}

#[tokio::test]
async fn going_on_is_refused_unless_the_session_stopped_with_an_error() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let id = started(&core);
    let mut bus = core.subscribe();
    core.session_send(id, "hello").expect("sends");
    turn(&mut bus, id).await;

    let refused = core.session_go_on(id, Auth::default());
    assert!(
        matches!(refused, Err(Error::NotErrored(of)) if of == id),
        "{refused:?}"
    );

    // A second press finds the first one's turn under way.
    crashed(&core, id).await;
    core.session_go_on(id, Auth::default()).expect("goes on");
    let again = core.session_go_on(id, Auth::default());
    assert!(matches!(again, Err(Error::NotErrored(_))), "{again:?}");
    turn(&mut bus, id).await;

    // A closed session is reopened first.
    crashed(&core, id).await;
    core.session_close(id, false).expect("closes");
    let closed = core.session_go_on(id, Auth::default());
    assert!(matches!(closed, Err(Error::SessionClosed(_))), "{closed:?}");
}

#[tokio::test]
async fn going_on_is_refused_while_another_swarmed_runs_the_session() {
    let fx = fixture();
    let here = core_with_task(&fx).await;
    let id = started(&here);
    crashed(&here, id).await;
    let there =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    there
        .session_start(id, Auth::default())
        .expect("starts there");

    let refused = here.session_go_on(id, Auth::default());
    assert!(
        matches!(refused, Err(Error::RunsElsewhere(of)) if of == id),
        "{refused:?}"
    );
    // Nothing was sent: it stands as it stopped.
    assert_eq!(status(&here, id), SessionStatus::Errored);
}
