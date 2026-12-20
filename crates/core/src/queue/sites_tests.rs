//! A site question open after a turn holds back no message (#712): what waits in the queue
//! goes once the last question closes, unless the turn failed, a peer's message goes at once,
//! and sending a message now stops no turn. Against the scripted agent, with the questions
//! noted as the task's browser notes them (`browser/hold.rs`).

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::broadcast::Receiver;

use crate::agent::{AgentEvent, Auth, FakeBackend, SiteAnswer};
use crate::sessions::{SessionOptions, SessionStatus};
use crate::{Core, Delivery, NewTaskOptions, Paths, SessionEvent, hooks};

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .status()
        .expect("runs git");
    assert!(status.success(), "git {args:?}");
}

/// A core on the scripted agent, with a repository `demo` and its task `one`.
async fn core_with_task(dir: &Path) -> Core {
    let root = dir.canonicalize().expect("resolves");
    let repo = root.join("demo");
    std::fs::create_dir(&repo).expect("makes");
    git(&repo, &["init", "--quiet", "-b", "main"]);
    std::fs::write(repo.join("README.md"), "demo\n").expect("writes");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "init"]);
    let paths = Paths {
        data_dir: root.join("data"),
        worktrees_root: root.join("worktrees"),
        claude_config: root.join("claude.json"),
        codex_config: root.join("codex.toml"),
        opencode_config_dir: root.join("opencode"),
        grok_config: root.join("grok/config.toml"),
        cursor_mcp: root.join("cursor/mcp.json"),
        chrome_caches: None,
    };
    let core = Core::with_backend(paths, Arc::new(FakeBackend::default())).expect("opens");
    core.project_add(&repo, None).await.expect("adds");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes");
    core
}

/// A new session of task `one`, its agent running.
fn started(core: &Core) -> i64 {
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    session.id
}

/// Waits for an event of session `id` that `pick` picks, failing instead of hanging.
async fn heard(
    bus: &mut Receiver<SessionEvent>,
    id: i64,
    pick: impl Fn(&AgentEvent) -> bool,
) -> SessionEvent {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let published = tokio::time::timeout_at(deadline, bus.recv())
            .await
            .expect("the event came")
            .expect("the event stream is open");
        if published.session_id == id && pick(&published.event) {
            return published;
        }
    }
}

/// Whether `event` ends a turn.
fn turn_over(event: &AgentEvent) -> bool {
    matches!(event, AgentEvent::TurnDone { .. })
}

/// Whether `event` is the message `text` going to the agent.
fn sent(event: &AgentEvent, text: &str) -> bool {
    matches!(event, AgentEvent::UserMessage { text: said, .. } if said == text)
}

fn site_asked(id: &str) -> AgentEvent {
    AgentEvent::SiteAsked {
        request_id: id.into(),
        host: "example.com".into(),
        url: "https://example.com/".into(),
        tab: "T1".into(),
        local: false,
    }
}

fn site_answered(id: &str) -> AgentEvent {
    AgentEvent::SiteAnswered {
        request_id: id.into(),
        answer: SiteAnswer::Once,
    }
}

/// Session `id`'s status as its row has it.
fn status(core: &Core, id: i64) -> SessionStatus {
    core.session(id).expect("reads").status
}

/// Has session `id`'s agent ask about a site in the middle of a turn, then has that turn end,
/// the question still open: the session waits on the user, its agent on nothing.
async fn asked_then_turn_over(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64) {
    core.session_send(id, "slow").expect("sends");
    core.live
        .note(&core.store, id, site_asked("s"))
        .expect("notes");
    core.session_interrupt(id).expect("stops the turn");
    heard(bus, id, turn_over).await;
    assert_eq!(status(core, id), SessionStatus::Waiting);
}

#[tokio::test]
async fn a_message_queued_while_a_site_question_outlasts_its_turn_goes_once_it_is_answered() {
    let dir = tempfile::tempdir().expect("temp dir");
    let core = core_with_task(dir.path()).await;
    let mut bus = core.subscribe();
    let id = started(&core);
    asked_then_turn_over(&core, &mut bus, id).await;

    // Queued as the window queues while the session shows it waiting: it stays until then.
    core.session_enqueue(id, "after the card").expect("queues");
    assert_eq!(core.session_queue(id).expect("reads").len(), 1);

    core.live
        .note(&core.store, id, site_answered("s"))
        .expect("notes");
    heard(&mut bus, id, |event| sent(event, "after the card")).await;
    heard(&mut bus, id, turn_over).await;
    assert_eq!(core.session_queue(id).expect("reads"), Vec::new());
    assert_eq!(status(&core, id), SessionStatus::Idle);
}

#[tokio::test]
async fn a_message_queued_after_a_failed_turn_stays_the_users_once_the_site_is_answered() {
    let dir = tempfile::tempdir().expect("temp dir");
    let core = core_with_task(dir.path()).await;
    let mut bus = core.subscribe();
    let id = started(&core);
    core.live
        .note(&core.store, id, site_asked("s"))
        .expect("notes");
    core.session_send(id, "fail").expect("sends");
    let ended = heard(&mut bus, id, turn_over).await;
    assert!(matches!(
        ended.event,
        AgentEvent::TurnDone { is_error: true, .. }
    ));
    core.session_enqueue(id, "after the failure")
        .expect("queues");

    core.live
        .note(&core.store, id, site_answered("s"))
        .expect("notes");
    // Time enough for the run to send it, as it does after a turn that ended well.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let waiting = core.session_queue(id).expect("reads");
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].text, "after the failure");
    assert_eq!(status(&core, id), SessionStatus::Idle);
}

#[tokio::test]
async fn a_peers_message_goes_at_once_while_a_site_question_outlasts_the_turn() {
    let dir = tempfile::tempdir().expect("temp dir");
    let core = core_with_task(dir.path()).await;
    let mut bus = core.subscribe();
    let (from, to) = (started(&core), started(&core));
    asked_then_turn_over(&core, &mut bus, to).await;

    let delivery = core.peer_message(from, to, "the report").expect("delivers");
    assert_eq!(delivery, Delivery::Sent);
    heard(&mut bus, to, |event| {
        matches!(event, AgentEvent::UserMessage { text, .. } if text.contains("the report"))
    })
    .await;
    assert_eq!(core.session_queue(to).expect("reads"), Vec::new());
    // The question is still the user's to answer, and the session waits on it.
    heard(&mut bus, to, turn_over).await;
    assert_eq!(status(&core, to), SessionStatus::Waiting);
}

#[tokio::test]
async fn sending_now_while_a_site_question_outlasts_the_turn_stops_no_turn() {
    let dir = tempfile::tempdir().expect("temp dir");
    let core = core_with_task(dir.path()).await;
    let mut bus = core.subscribe();
    let id = started(&core);
    asked_then_turn_over(&core, &mut bus, id).await;
    let queued = core.session_enqueue(id, "right now").expect("queues");

    core.session_send_now(id, queued[0].id, Auth::Subscription)
        .expect("sends");
    // Sent at once: no turn was stopped for it, so none is waited for.
    assert!(!core.live.queues.pressing().contains(&id));
    heard(&mut bus, id, |event| sent(event, "right now")).await;
    assert_eq!(core.session_queue(id).expect("reads"), Vec::new());
}
