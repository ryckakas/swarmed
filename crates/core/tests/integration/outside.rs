//! Taking in a conversation started outside Swarmed (`outside.rs`): Claude Code's, read from
//! recorded transcripts under the fixture's home, and an ACP agent's, from the scripted agent
//! (`fixtures/fake_acp_agent.py`).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use serde_json::json;
use swarmed_core::agent::{AcpBackend, AgentEvent, Auth, FakeBackend};
use swarmed_core::{
    AgentInfo, CLAUDE, Core, Coverage, Error, NewTaskOptions, OutsideSession, hooks,
};

use crate::common::{self, core_with_project, fixture, turn};

/// The id of the recorded conversation that is compacted halfway.
const COMPACTED: &str = "8b4d62f1-1e2c-4d9f-8a3b-2c3d4e5f6071";
/// The id of the recorded conversation with a rewind.
const REWIND: &str = "7a3c51e0-0d1b-4c8e-9f2a-1b2c3d4e5f60";
/// Where the recorded conversations ran, which the tests put a real folder in place of.
const RECORDED_CWD: &str = "/Users/someone/swarmed/demo/task-a";

/// The id of the scripted ACP agent.
const AGENT: &str = "scripted";
/// The scripted agent lists its conversations and only loads an earlier one, which it replays.
const LISTS_AND_LOADS: [(&str, &str); 2] = [("FAKE_ACP_LIST", "1"), ("FAKE_ACP_LOAD_ONLY", "1")];

/// Claude Code's own folder in the fixture's home: `.claude` beside its config file.
fn claude_home(fx: &common::Fixture) -> PathBuf {
    let home = fx.paths.claude_config.parent().expect("has a folder");
    home.join(".claude")
}

/// Claude Code's name for its folder of `path`.
fn folder_name(path: &Path) -> String {
    let named = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    path.to_string_lossy().chars().map(named).collect()
}

/// Puts the recorded transcript `fixture` in Claude Code's folder for `cwd`, as conversation
/// `id` run there.
fn transcript(fx: &common::Fixture, cwd: &Path, fixture: &str, id: &str) {
    let recorded = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/claude")
        .join(format!("{fixture}.jsonl"));
    let text = std::fs::read_to_string(recorded).expect("reads the fixture");
    let text = text.replace(RECORDED_CWD, &cwd.to_string_lossy());
    let folder = claude_home(fx).join("projects").join(folder_name(cwd));
    std::fs::create_dir_all(&folder).expect("makes the folder");
    std::fs::write(folder.join(format!("{id}.jsonl")), text).expect("writes the transcript");
}

/// When this process started, as Claude Code records it on macOS: `ps`'s `lstart` in the C
/// locale and in UTC, with each run of whitespace made one space.
fn own_start() -> String {
    let output = Command::new("ps")
        .args(["-o", "lstart=", "-p"])
        .arg(std::process::id().to_string())
        .env("LC_ALL", "C")
        .env("TZ", "UTC")
        .output()
        .expect("runs ps");
    let said = String::from_utf8(output.stdout).expect("ps says text");
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Claude Code's record that this process holds conversation `id`, where it keeps those.
fn record_held(fx: &common::Fixture, id: &str) -> PathBuf {
    let folder = claude_home(fx).join("sessions");
    std::fs::create_dir_all(&folder).expect("makes the folder");
    let pid = std::process::id();
    let record =
        json!({ "pid": pid, "sessionId": id, "procStart": own_start(), "kind": "interactive" });
    let path = folder.join(format!("{pid}.json"));
    std::fs::write(&path, record.to_string()).expect("writes the record");
    path
}

/// A core on fake Claude Code with the repository and its task `one`, and that task's worktree.
async fn core_with_task(fx: &common::Fixture) -> (Core, PathBuf) {
    let core = core_with_project(fx).await;
    let task = core
        .task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    (core, task.worktree_path)
}

fn typed(text: &str) -> AgentEvent {
    AgentEvent::UserMessage {
        text: text.to_string(),
        remote: false,
        outside: true,
        at_reset: false,
        after_error: false,
        from_session: None,
        scheduled: None,
        watched: None,
        pull_fix: None,
    }
}

fn said(text: &str) -> AgentEvent {
    AgentEvent::Text {
        text: text.to_string(),
    }
}

/// The end of an earlier turn, whose cost is not known.
const UNPRICED: AgentEvent = AgentEvent::TurnDone {
    is_error: false,
    result: None,
    cost_usd: None,
    duration_ms: None,
    tokens: None,
};

#[tokio::test]
async fn a_claude_code_conversation_of_a_worktree_is_listed_taken_in_and_resumed() {
    let fx = fixture();
    let (core, worktree) = core_with_task(&fx).await;
    transcript(&fx, &worktree, "compacted", COMPACTED);
    // One of the repository's own checkout, which is no task's.
    transcript(&fx, &fx.repo, "rewind", REWIND);

    let outside = core.outside_sessions("demo").await.expect("lists");
    assert_eq!(outside.problems, Vec::<String>::new());
    let changed_at = outside.sessions.first().and_then(|found| found.changed_at);
    assert!(changed_at.is_some(), "{outside:?}");
    let listed = OutsideSession {
        agent: CLAUDE.into(),
        id: COMPACTED.into(),
        task: "one".into(),
        title: None,
        first_message: Some("Write the release notes".into()),
        changed_at,
        messages: Some(4),
        open_elsewhere: Some(false),
    };
    assert_eq!(outside.sessions, [listed]);
    // The checkout's is neither listed nor taken in.
    let refused = core.session_take_in("demo", CLAUDE, REWIND, None).await;
    assert!(matches!(refused, Err(Error::TakeIn(_))), "{refused:?}");

    let session = core
        .session_take_in("demo", CLAUDE, COMPACTED, None)
        .await
        .expect("takes it in");
    assert_eq!(session.agent_session_id.as_deref(), Some(COMPACTED));
    assert_eq!(session.title, "Write the release notes");
    assert!(!session.unread, "a copy is nothing new to read");
    let taken_in = AgentEvent::TakenIn {
        agent: CLAUDE.into(),
        conversation: COMPACTED.into(),
        cost_before: Some(1.5),
        from: None,
        left_changes: false,
    };
    let earlier = [
        typed("Write the release notes"),
        said("Wrote the notes."),
        UNPRICED,
        typed("Shorten them"),
        said("Shortened the notes."),
        UNPRICED,
        taken_in,
    ];
    assert_eq!(core.session_events(session.id).expect("reads"), earlier);
    // Its earlier turns cost what nobody knows: counted apart, never as free.
    let costs = core.costs().expect("adds up");
    let unpriced = Coverage {
        turns: 2,
        priced: 0,
    };
    assert_eq!(costs.coverage.total, unpriced);

    // Held now: neither listed nor taken in again.
    let again = core.outside_sessions("demo").await.expect("lists");
    assert_eq!(again.sessions, []);
    let twice = core
        .session_take_in("demo", CLAUDE, COMPACTED, Some("one"))
        .await;
    assert!(
        matches!(twice, Err(Error::ConversationHeld { session: held, .. }) if held == session.id),
        "{twice:?}"
    );

    // Its next message resumes it.
    let mut bus = core.subscribe();
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    core.session_send(session.id, "resumed").expect("sends");
    let events = turn(&mut bus, session.id).await;
    let resumed = said(&format!("resumed {COMPACTED} at none"));
    assert!(events.contains(&resumed), "{events:?}");
    core.session_stop(session.id);
}

#[tokio::test]
async fn a_conversation_taken_in_stays_held_after_a_rewind_to_before_it_ran_here() {
    let fx = fixture();
    let (core, worktree) = core_with_task(&fx).await;
    transcript(&fx, &worktree, "compacted", COMPACTED);
    let session = core
        .session_take_in("demo", CLAUDE, COMPACTED, None)
        .await
        .expect("takes it in");
    // Back to before its second message, typed outside: no point here to resume at, so the
    // session lets go of the conversation and starts a new one with its next message.
    let done = core
        .session_rewind(session.id, 1, false)
        .await
        .expect("takes it back");
    assert!(!done.resumes);
    let rewound = core.session(session.id).expect("reads");
    assert_eq!(rewound.agent_session_id, None);
    // It took the conversation in all the same: it is neither listed nor taken in again.
    let outside = core.outside_sessions("demo").await.expect("lists");
    assert_eq!(outside.sessions, []);
    let again = core.session_take_in("demo", CLAUDE, COMPACTED, None).await;
    assert!(
        matches!(again, Err(Error::ConversationHeld { session: held, .. }) if held == session.id),
        "{again:?}"
    );
}

#[tokio::test]
async fn a_claude_code_conversation_of_a_worktree_reached_through_a_link_is_found() {
    let fx = fixture();
    // The worktrees' folder is a link, as a home or `~/swarmed` can be: Claude Code records
    // the folder it ran in with its links followed.
    let root = fx.paths.worktrees_root.parent().expect("has a folder");
    let real = root.join("real-worktrees");
    std::fs::create_dir_all(&real).expect("makes the folder");
    let linked = root.join("linked-worktrees");
    std::os::unix::fs::symlink(&real, &linked).expect("links it");
    let mut paths = fx.paths.clone();
    paths.worktrees_root = linked;
    let core = Core::with_backend(paths, Arc::new(FakeBackend::default())).expect("opens");
    core.project_add(&fx.repo, None).await.expect("test setup");
    let task = core
        .task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let resolved = task.worktree_path.canonicalize().expect("resolves");
    assert_ne!(
        task.worktree_path, resolved,
        "the worktree is reached through the link"
    );
    transcript(&fx, &resolved, "compacted", COMPACTED);

    let outside = core.outside_sessions("demo").await.expect("lists");
    let found: Vec<(&str, &str)> = outside
        .sessions
        .iter()
        .map(|found| (found.id.as_str(), found.task.as_str()))
        .collect();
    assert_eq!(found, [(COMPACTED, "one")]);
    let session = core
        .session_take_in("demo", CLAUDE, COMPACTED, None)
        .await
        .expect("takes it in");
    let events = core.session_events(session.id).expect("reads");
    assert_eq!(events.first(), Some(&typed("Write the release notes")));
    assert!(matches!(events.last(), Some(AgentEvent::TakenIn { .. })));
}

#[tokio::test]
async fn a_claude_code_conversation_open_elsewhere_is_neither_taken_in_nor_started() {
    let fx = fixture();
    let (core, worktree) = core_with_task(&fx).await;
    transcript(&fx, &worktree, "compacted", COMPACTED);
    let record = record_held(&fx, COMPACTED);

    let outside = core.outside_sessions("demo").await.expect("lists");
    let open: Vec<_> = outside.sessions.iter().map(|s| s.open_elsewhere).collect();
    assert_eq!(open, [Some(true)]);
    let refused = core.session_take_in("demo", CLAUDE, COMPACTED, None).await;
    let pid = std::process::id();
    assert!(
        matches!(&refused, Err(Error::OpenElsewhere { pid: held, .. }) if *held == pid),
        "{refused:?}"
    );
    let said = refused.expect_err("is refused").to_string();
    assert!(said.contains(&format!("process {pid}")), "{said}");

    std::fs::remove_file(&record).expect("removes the record");
    let session = core
        .session_take_in("demo", CLAUDE, COMPACTED, None)
        .await
        .expect("takes it in once it is closed there");

    // Every start is refused while it is open there again, and goes on once it is not.
    record_held(&fx, COMPACTED);
    let started = core.session_start(session.id, Auth::Subscription);
    assert!(
        matches!(started, Err(Error::OpenElsewhere { .. })),
        "{started:?}"
    );
    assert_eq!(core.running_sessions(), Vec::<i64>::new());
    std::fs::remove_file(&record).expect("removes the record");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts once it is closed there");
    assert_eq!(core.running_sessions(), [session.id]);
    core.session_stop(session.id);
}

/// The scripted ACP agent, started with the variables `env`.
fn scripted_agent(env: &[(&str, &str)]) -> AcpBackend {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_acp_agent.py");
    AcpBackend {
        program: "python3".into(),
        args: vec![script.to_string_lossy().into_owned()],
        env: env
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect(),
        default_model: None,
    }
}

/// A core with fake Claude Code, `backend` as the agent [`AGENT`], and the repository's task
/// `one`.
async fn core_with(fx: &common::Fixture, backend: AcpBackend) -> Core {
    let mut core =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    let info = AgentInfo {
        id: AGENT.into(),
        name: "Scripted".into(),
        models: vec![],
        default_model: None,
        hears_mid_turn: false,
        sends_to_background: false,
        usage: None,
    };
    core.add_agent(info, Arc::new(backend));
    core.project_add(&fx.repo, None).await.expect("test setup");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core
}

#[tokio::test]
async fn an_acp_conversation_is_listed_taken_in_with_its_replay_and_resumed_once() {
    let fx = fixture();
    let core = core_with(&fx, scripted_agent(&LISTS_AND_LOADS)).await;

    let outside = core.outside_sessions("demo").await.expect("lists");
    assert_eq!(outside.problems, Vec::<String>::new());
    // On the listing's second page.
    let listed = OutsideSession {
        agent: AGENT.into(),
        id: "acp-old".into(),
        task: "one".into(),
        title: Some("earlier work".into()),
        first_message: None,
        changed_at: Some(1_796_117_400),
        messages: None,
        open_elsewhere: None,
    };
    assert_eq!(outside.sessions, [listed]);

    let session = core
        .session_take_in("demo", AGENT, "acp-old", None)
        .await
        .expect("takes it in");
    assert_eq!(session.agent, AGENT);
    assert_eq!(session.agent_session_id.as_deref(), Some("acp-old"));
    assert_eq!(session.title, "earlier work");
    let call = AgentEvent::ToolUse {
        id: "call-old".into(),
        name: "Terminal".into(),
        input: json!({ "command": "ls" }),
    };
    let printed = AgentEvent::ToolResult {
        tool_use_id: "call-old".into(),
        content: "README.md".into(),
        is_error: false,
        images: vec![],
        returned: vec![],
    };
    let thought = AgentEvent::Thinking {
        text: "Looking.".into(),
    };
    let taken_in = AgentEvent::TakenIn {
        agent: AGENT.into(),
        conversation: "acp-old".into(),
        cost_before: Some(0.25),
        from: None,
        left_changes: false,
    };
    let replayed = [
        typed("earlier question"),
        thought,
        said("earlier answer"),
        call,
        printed,
        UNPRICED,
        typed("and then?"),
        said("replayed history"),
        UNPRICED,
        taken_in,
    ];
    assert_eq!(core.session_events(session.id).expect("reads"), replayed);

    // Held now: no longer listed.
    let again = core.outside_sessions("demo").await.expect("lists");
    assert_eq!(again.sessions, []);

    // A start loads it, and what the agent replays then is not recorded again.
    let mut bus = core.subscribe();
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    core.session_send(session.id, "hello").expect("sends");
    let events = turn(&mut bus, session.id).await;
    assert!(events.contains(&said("echo: hello")), "{events:?}");
    let all = core.session_events(session.id).expect("reads");
    let answered = all.iter().filter(|e| **e == said("earlier answer"));
    assert_eq!(answered.count(), 1, "{all:?}");
    core.session_stop(session.id);

    // The first turn here costs what its total says above the one it was taken in with.
    let costs = core.costs().expect("adds up");
    assert!((costs.total - 0.25).abs() < 1e-9, "{costs:?}");
    let covered = Coverage {
        turns: 3,
        priced: 1,
    };
    assert_eq!(costs.coverage.total, covered);
    let analytics = core.analytics().expect("adds up");
    let usd: f64 = analytics.iter().map(|stats| stats.usd).sum();
    assert!((usd - 0.25).abs() < 1e-9, "{analytics:?}");
}

#[tokio::test]
async fn an_acp_agent_that_cannot_list_has_none_and_one_that_fails_is_a_problem() {
    let fx = fixture();
    let quiet = core_with(&fx, scripted_agent(&[])).await;
    let outside = quiet.outside_sessions("demo").await.expect("lists");
    assert_eq!((outside.sessions, outside.problems), (vec![], vec![]));

    let fx = fixture();
    let missing = AcpBackend {
        program: "no-such-agent-anywhere".into(),
        ..scripted_agent(&[])
    };
    let failing = core_with(&fx, missing).await;
    let outside = failing
        .outside_sessions("demo")
        .await
        .expect("lists all the same");
    assert_eq!(outside.sessions, []);
    let [problem] = outside.problems.as_slice() else {
        panic!("one problem: {:?}", outside.problems);
    };
    assert!(
        problem.starts_with("Scripted: it could not be started"),
        "{problem}"
    );
    let refused = failing
        .session_take_in("demo", AGENT, "acp-old", None)
        .await;
    assert!(matches!(refused, Err(Error::TakeIn(_))), "{refused:?}");
}

/// `future`, which a front end may run on any thread: it has to be `Send`.
fn sendable<T: Send>(future: T) -> T {
    future
}

#[tokio::test]
async fn a_chat_has_no_conversations_to_take_in() {
    let fx = fixture();
    let (core, _) = core_with_task(&fx).await;
    core.task_new(
        swarmed_core::CHATS,
        "talk",
        NewTaskOptions::default(),
        &hooks::discard,
    )
    .await
    .expect("makes a chat");
    let listed = sendable(core.outside_sessions(swarmed_core::CHATS)).await;
    assert!(matches!(listed, Err(Error::NoRepository)), "{listed:?}");
    let taken = sendable(core.session_take_in(swarmed_core::CHATS, CLAUDE, COMPACTED, None)).await;
    assert!(matches!(taken, Err(Error::NoRepository)), "{taken:?}");
}
