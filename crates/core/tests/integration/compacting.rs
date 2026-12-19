//! A session's compact window and compacting at once (`compacting.rs`), against the scripted
//! fake agent.

use std::sync::{Arc, Mutex};

use swarmed_core::agent::{AgentBackend, AgentEvent, AgentHandle, Auth, FakeBackend, SessionSpec};
use swarmed_core::{
    AgentInfo, CompactSent, Core, Error, NewTaskOptions, Session, SessionOptions, SessionSettings,
    hooks,
};
use tokio::sync::mpsc;

use crate::common::{Fixture, core_with_project, fixture, next, turn};

/// The scripted agent, keeping the compact window each start was given, and listing `compact`
/// among its commands where `compacts`, as Claude Code does.
#[derive(Debug, Default)]
struct Recording {
    agent: FakeBackend,
    compacts: bool,
    windows: Mutex<Vec<Option<u64>>>,
}

impl AgentBackend for Recording {
    fn start(&self, spec: SessionSpec) -> swarmed_core::Result<AgentHandle> {
        if let Ok(mut windows) = self.windows.lock() {
            windows.push(spec.compact_window);
        }
        let mut handle = self.agent.start(spec)?;
        if self.compacts {
            let (said, events) = mpsc::unbounded_channel();
            let heard = std::mem::replace(&mut handle.events, events);
            let passing = tokio::spawn(listing_compact(heard, said));
            handle.tasks.push(passing.abort_handle());
        }
        Ok(handle)
    }
}

/// Passes on what the agent says `heard`, with `compact` among the commands it starts with.
async fn listing_compact(
    mut heard: mpsc::UnboundedReceiver<AgentEvent>,
    said: mpsc::UnboundedSender<AgentEvent>,
) {
    while let Some(mut event) = heard.recv().await {
        if let AgentEvent::Init { slash_commands, .. } = &mut event {
            slash_commands.push("compact".to_string());
        }
        if said.send(event).is_err() {
            return;
        }
    }
}

impl Recording {
    /// The compact window of each start so far, the first first.
    fn windows(&self) -> Vec<Option<u64>> {
        self.windows.lock().expect("not poisoned").clone()
    }
}

/// A core on `recording`, with task `one` of `demo` set up.
async fn core_on(fx: &Fixture, recording: &Arc<Recording>) -> Core {
    let held = Arc::clone(recording);
    let backend: Arc<dyn AgentBackend> = held;
    let core = Core::with_backend(fx.paths.clone(), backend).expect("opens");
    core.project_add(&fx.repo, None).await.expect("adds");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core
}

fn new_session(core: &Core) -> Session {
    core.session_new("demo", "one", &SessionOptions::default())
        .expect("test setup")
}

/// `session`'s settings with the compact window `window`.
fn with_window(session: &Session, window: Option<u64>) -> SessionSettings {
    SessionSettings {
        model: session.model.clone(),
        supervision: session.supervision,
        effort: session.effort,
        fast: session.fast,
        compact_window: window,
    }
}

#[tokio::test]
async fn a_compact_window_is_kept_with_the_session_and_one_under_100k_is_refused() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let session = new_session(&core);
    // A new session is on Claude Code's own `auto`.
    assert_eq!(session.compact_window, None);

    let changed = core
        .session_configure(session.id, &with_window(&session, Some(1_000_000)))
        .expect("changes");
    assert_eq!(changed.compact_window, Some(1_000_000));
    let read = core.session(session.id).expect("reads");
    assert_eq!(read.compact_window, Some(1_000_000));
    assert_eq!(core.sessions("demo", "one").expect("lists")[0], read);

    // Too small for Claude Code: refused, and nothing changes.
    let small = core.session_configure(session.id, &with_window(&session, Some(50_000)));
    assert!(
        matches!(small, Err(Error::CompactWindowTooSmall(50_000))),
        "{small:?}"
    );
    let kept = core.session(session.id).expect("reads");
    assert_eq!(kept.compact_window, Some(1_000_000));

    // Back to `auto`.
    let auto = core
        .session_configure(session.id, &with_window(&session, None))
        .expect("changes");
    assert_eq!(auto.compact_window, None);
}

#[tokio::test]
async fn a_new_window_starts_the_agent_again_once_its_turn_is_over_and_auto_passes_none() {
    let fx = fixture();
    let recording = Arc::new(Recording::default());
    let core = core_on(&fx, &recording).await;
    let mut bus = core.subscribe();
    let session = new_session(&core);
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    core.session_send(session.id, "first").expect("sends");
    turn(&mut bus, session.id).await;
    // On `auto` it is started with no window.
    assert_eq!(recording.windows(), [None]);

    // Between turns: the agent is stopped at once, and starts with the window next time.
    core.session_configure(session.id, &with_window(&session, Some(1_000_000)))
        .expect("changes");
    assert!(matches!(
        next(&mut bus).await.event,
        AgentEvent::Exited { .. }
    ));
    assert_eq!(core.running_sessions(), [0_i64; 0]);
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    core.session_send(session.id, "again").expect("sends");
    let again = turn(&mut bus, session.id).await;
    assert!(
        again
            .iter()
            .any(|event| matches!(event, AgentEvent::Text { text } if text == "echo: again")),
        "{again:?}"
    );
    assert_eq!(recording.windows(), [None, Some(1_000_000)]);

    // During a turn: it is stopped when the turn is over, not before.
    core.session_send(session.id, "slow").expect("sends");
    core.session_configure(session.id, &with_window(&session, Some(400_000)))
        .expect("changes");
    assert_eq!(core.running_sessions(), [session.id]);
    core.session_interrupt(session.id).expect("interrupts");
    turn(&mut bus, session.id).await;
    assert!(matches!(
        next(&mut bus).await.event,
        AgentEvent::Exited { .. }
    ));
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    assert_eq!(recording.windows(), [None, Some(1_000_000), Some(400_000)]);

    // The same window again changes nothing that needs a start.
    core.session_configure(session.id, &with_window(&session, Some(400_000)))
        .expect("changes");
    assert_eq!(core.running_sessions(), [session.id]);
    assert_eq!(recording.windows().len(), 3);
}

#[tokio::test]
async fn a_fork_keeps_the_window_and_another_agent_goes_back_to_auto() {
    let fx = fixture();
    let mut core = core_with_project(&fx).await;
    let other = AgentInfo {
        id: "other".into(),
        name: "Other".into(),
        models: vec![],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: None,
        hears_mid_turn: false,
        sends_to_background: false,
        usage: None,
    };
    core.add_agent(other, Arc::new(FakeBackend::default()));
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let source = new_session(&core);
    core.session_configure(source.id, &with_window(&source, Some(1_000_000)))
        .expect("changes");

    // On the same agent, the fork compacts where its source does.
    let fork = core.session_fork(source.id, None, None).expect("forks");
    assert_eq!(fork.compact_window, Some(1_000_000));
    assert_eq!(
        core.session(fork.id).expect("reads").compact_window,
        Some(1_000_000)
    );
    // On another, the window was Claude Code's.
    let elsewhere = core
        .session_fork(source.id, None, Some("other"))
        .expect("forks");
    assert_eq!(elsewhere.compact_window, None);

    // A session put on another agent goes back to `auto`, and stays there coming back.
    let moved = core.session_set_agent(fork.id, "other").expect("moves");
    assert_eq!(moved.compact_window, None);
    let back = core.session_set_agent(fork.id, "claude").expect("moves");
    assert_eq!(back.compact_window, None);
}

#[tokio::test]
async fn compact_now_goes_as_a_typed_compact_and_waits_while_the_session_is_busy() {
    let fx = fixture();
    let recording = Arc::new(Recording {
        compacts: true,
        ..Recording::default()
    });
    let core = core_on(&fx, &recording).await;
    let mut bus = core.subscribe();
    let session = new_session(&core);
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    core.session_send(session.id, "first").expect("sends");
    turn(&mut bus, session.id).await;

    // Idle: sent at once, as the user's own `/compact` with what to keep, trimmed.
    let sent = core
        .session_compact(session.id, Some("  the plan  "), Auth::Subscription)
        .expect("compacts");
    assert_eq!(sent, CompactSent::Now);
    let compacted = turn(&mut bus, session.id).await;
    assert!(
        matches!(
            compacted.first(),
            Some(AgentEvent::UserMessage { text, from_session: None, .. })
                if text == "/compact the plan"
        ),
        "{compacted:?}"
    );

    // Busy: it waits in the queue, bare, and goes once the turn is over.
    core.session_send(session.id, "slow").expect("sends");
    while !matches!(next(&mut bus).await.event, AgentEvent::UserMessage { .. }) {}
    let queued = core
        .session_compact(session.id, Some("   "), Auth::Subscription)
        .expect("queues");
    assert_eq!(queued, CompactSent::Queued);
    let waiting = core.session_queue(session.id).expect("reads");
    let texts: Vec<&str> = waiting
        .iter()
        .map(|message| message.text.as_str())
        .collect();
    assert_eq!(texts, ["/compact"]);
    core.session_interrupt(session.id).expect("interrupts");
    turn(&mut bus, session.id).await;
    let after = turn(&mut bus, session.id).await;
    assert!(
        matches!(
            after.first(),
            Some(AgentEvent::UserMessage { text, .. }) if text == "/compact"
        ),
        "{after:?}"
    );
}

#[tokio::test]
async fn compact_now_is_refused_where_the_agent_lists_no_compact() {
    let fx = fixture();
    let recording = Arc::new(Recording::default());
    let core = core_on(&fx, &recording).await;
    let mut bus = core.subscribe();
    let session = new_session(&core);
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    core.session_send(session.id, "first").expect("sends");
    turn(&mut bus, session.id).await;

    let refused = core.session_compact(session.id, None, Auth::Subscription);
    assert!(
        matches!(&refused, Err(Error::NoCompact(agent)) if agent == "claude"),
        "{refused:?}"
    );
    assert_eq!(core.session_queue(session.id).expect("reads"), vec![]);
    let unknown = core.session_compact(404, None, Auth::Subscription);
    assert!(matches!(unknown, Err(Error::SessionNotFound(404))));
}
