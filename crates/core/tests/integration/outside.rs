//! Taking in a conversation started outside Swarmed (`outside.rs`): Claude Code's, read from
//! recorded transcripts under the fixture's home, moved from a task's worktree or carried on as
//! a copy from any other folder, and an ACP agent's, from the scripted agent
//! (`fixtures/fake_acp_agent.py`).
//!
//! The system's temporary folder is left out of the listing, where Swarmed runs its own one-off
//! sessions: folders that are to be listed as copies are made in Cargo's own temporary folder
//! for tests ([`listed_fixture`]), and a folder in no repository in `/var/tmp` ([`plain`]).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde_json::json;
use swarmed_core::agent::{AcpBackend, AgentEvent, Auth, FakeBackend, InAuto};
use swarmed_core::{
    AgentInfo, CHATS, CLAUDE, Changes, Core, Coverage, Error, Goes, NewTaskOptions, Older,
    OutsideSession, Session, SessionEvent, SetupGoing, hooks,
};
use tempfile::TempDir;
use tokio::sync::broadcast::Receiver;

use crate::common::{self, core_with_project, fixture, git, turn};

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

/// Where the transcript of conversation `id` run in `cwd` is kept.
fn transcript_path(fx: &common::Fixture, cwd: &Path, id: &str) -> PathBuf {
    let folder = claude_home(fx).join("projects").join(folder_name(cwd));
    folder.join(format!("{id}.jsonl"))
}

/// Puts the recorded transcript `fixture` in Claude Code's folder for `cwd`, as conversation
/// `id` run there.
fn transcript(fx: &common::Fixture, cwd: &Path, fixture: &str, id: &str) {
    let recorded = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/claude")
        .join(format!("{fixture}.jsonl"));
    let text = std::fs::read_to_string(recorded).expect("reads the fixture");
    let text = text.replace(RECORDED_CWD, &cwd.to_string_lossy());
    let path = transcript_path(fx, cwd, id);
    std::fs::create_dir_all(path.parent().expect("has a folder")).expect("makes the folder");
    std::fs::write(path, text).expect("writes the transcript");
}

/// Puts a conversation of one prompt and its reply, run in `cwd`, in Claude Code's folder for
/// it as conversation `id`, last changed `secs` after 1970.
pub(crate) fn tiny_transcript(fx: &common::Fixture, cwd: &Path, id: &str, secs: u64) {
    let user = json!({"type": "user", "uuid": "u1", "parentUuid": null, "cwd": cwd,
        "message": {"role": "user", "content": format!("Prompt {id}")}});
    let reply = json!({"type": "assistant", "uuid": "a1", "parentUuid": "u1", "cwd": cwd,
        "message": {"role": "assistant", "content": [{"type": "text", "text": "Done."}]}});
    let path = transcript_path(fx, cwd, id);
    std::fs::create_dir_all(path.parent().expect("has a folder")).expect("makes the folder");
    std::fs::write(&path, format!("{user}\n{reply}\n")).expect("writes the transcript");
    let file = std::fs::File::options().write(true).open(&path);
    let at = SystemTime::UNIX_EPOCH + Duration::from_secs(secs);
    file.expect("opens")
        .set_modified(at)
        .expect("sets the time");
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
async fn core_with_task(fx: &common::Fixture) -> (Arc<Core>, PathBuf) {
    let core = core_with_project(fx).await;
    let task = core
        .task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    (Arc::new(core), task.worktree_path)
}

/// A fixture outside the system's temporary folder, whose checkout and other folders are
/// listed.
pub(crate) fn listed_fixture() -> common::Fixture {
    let dir = TempDir::new_in(env!("CARGO_TARGET_TMPDIR")).expect("test setup");
    common::fixture_at(dir)
}

/// A folder in no repository and outside the system's temporary folder, where a conversation
/// is a new chat's: in `/var/tmp`. `None` where there is no such place, or git finds a
/// repository there; the test that needs it has nothing to test then.
fn plain() -> Option<TempDir> {
    let dir = TempDir::new_in("/var/tmp").ok()?;
    let real = dir.path().canonicalize().ok()?;
    let temporary = std::env::temp_dir().canonicalize().ok()?;
    let found = Command::new("git")
        .arg("-C")
        .arg(&real)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()?;
    let in_none = !found.status.success() && !real.starts_with(&temporary);
    in_none.then_some(dir)
}

/// A repository at `path` with a commit on `main`, as the fixture's is.
fn repository(path: &Path) -> PathBuf {
    std::fs::create_dir_all(path).expect("test setup");
    git(path, &["init", "--quiet", "-b", "main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@example.com"]);
    std::fs::write(path.join("README.md"), "other\n").expect("test setup");
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "init"]);
    path.to_path_buf()
}

/// What `git <args>` prints in `dir`, byte for byte.
fn git_out(dir: &Path, args: &[&str]) -> Vec<u8> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("runs git");
    assert!(output.status.success(), "git {args:?} failed");
    output.stdout
}

/// What `git <args>` prints in `dir`, as trimmed text.
fn git_text(dir: &Path, args: &[&str]) -> String {
    let printed = String::from_utf8(git_out(dir, args)).expect("git says text");
    printed.trim().to_string()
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

/// What the agent said in a turn, in one piece.
fn reply(events: &[AgentEvent]) -> String {
    let texts = events.iter().filter_map(|event| match event {
        AgentEvent::Text { text } => Some(text.as_str()),
        _ => None,
    });
    texts.collect::<Vec<_>>().join("\n")
}

/// Starts session `id` if it is not running, sends `text` and says what the agent replied.
async fn say(core: &Core, bus: &mut Receiver<SessionEvent>, id: i64, text: &str) -> String {
    core.session_start(id, Auth::Subscription).expect("starts");
    core.session_send(id, text).expect("sends");
    reply(&turn(bus, id).await)
}

/// The end of an earlier turn, whose cost is not known.
const UNPRICED: AgentEvent = AgentEvent::TurnDone {
    is_error: false,
    result: None,
    cost_usd: None,
    duration_ms: None,
    tokens: None,
};

/// The `TakenIn` of a copy of Claude Code's conversation `id` from `from`.
fn copied_in(id: &str, cost_before: Option<f64>, from: &Path, left_changes: bool) -> AgentEvent {
    AgentEvent::TakenIn {
        agent: CLAUDE.into(),
        conversation: id.into(),
        cost_before,
        from: Some(from.to_path_buf()),
        left_changes,
    }
}

/// Takes in Claude Code's conversation `id` as `project`, `task` and `changes` say, and waits
/// for the setup of a task made for it.
async fn taken_in(
    core: &Arc<Core>,
    (project, task): (Option<&str>, Option<&str>),
    id: &str,
    changes: Changes,
) -> (Session, swarmed_core::Task) {
    let taking = core.session_take_in_setting_up(project, CLAUDE, id, task, changes);
    let (session, going): (Session, SetupGoing) = taking.await.expect("takes it in");
    let task = going.finished().await.expect("is set up");
    (session, task)
}

/// Where each of `listed` goes, by its id.
fn goes_of(listed: &[OutsideSession]) -> Vec<(&str, &Goes)> {
    let mut goes: Vec<(&str, &Goes)> = listed
        .iter()
        .map(|one| (one.id.as_str(), &one.goes))
        .collect();
    goes.sort_by_key(|(id, _)| *id);
    goes
}

fn new_task_of(project: &str) -> Goes {
    Goes::NewTask {
        project: project.into(),
    }
}

fn task_one(kind: fn(String, String) -> Goes) -> Goes {
    kind("demo".into(), "one".into())
}

fn moved(project: String, task: String) -> Goes {
    Goes::Task { project, task }
}

fn in_task(project: String, task: String) -> Goes {
    Goes::InTask { project, task }
}

#[tokio::test]
async fn a_claude_code_conversation_of_a_worktree_is_listed_taken_in_and_resumed() {
    let fx = listed_fixture();
    let (core, worktree) = core_with_task(&fx).await;
    transcript(&fx, &worktree, "compacted", COMPACTED);
    // One of the repository's own checkout, which is no task's: offered as a copy.
    transcript(&fx, &fx.repo, "rewind", REWIND);

    let outside = core
        .outside_sessions(Some("demo"), None)
        .await
        .expect("lists");
    assert_eq!(outside.problems, Vec::<String>::new());
    assert_eq!(outside.older, None);
    let moving = outside.sessions.iter().find(|found| found.id == COMPACTED);
    let changed_at = moving.and_then(|found| found.changed_at);
    assert!(changed_at.is_some(), "{outside:?}");
    let listed = OutsideSession {
        agent: CLAUDE.into(),
        id: COMPACTED.into(),
        title: None,
        first_message: Some("Write the release notes".into()),
        changed_at,
        messages: Some(4),
        open_elsewhere: Some(false),
        folder: worktree.clone(),
        goes: task_one(moved),
    };
    assert_eq!(moving, Some(&listed));
    let goes = goes_of(&outside.sessions);
    assert_eq!(
        goes,
        [
            (REWIND, &new_task_of("demo")),
            (COMPACTED, &task_one(moved))
        ]
    );

    let session = core
        .session_take_in(Some("demo"), CLAUDE, COMPACTED, None, Changes::Copied)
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
    let again = core
        .outside_sessions(Some("demo"), None)
        .await
        .expect("lists");
    assert_eq!(goes_of(&again.sessions), [(REWIND, &new_task_of("demo"))]);
    let twice = core
        .session_take_in(
            Some("demo"),
            CLAUDE,
            COMPACTED,
            Some("one"),
            Changes::Copied,
        )
        .await;
    assert!(
        matches!(twice, Err(Error::ConversationHeld { session: held, .. }) if held == session.id),
        "{twice:?}"
    );

    // Its next message resumes it, as it is: a move forks nothing.
    let mut bus = core.subscribe();
    let resumed = say(&core, &mut bus, session.id, "resumed").await;
    assert_eq!(resumed, format!("resumed {COMPACTED} at none"));
    core.session_stop(session.id);
}

#[tokio::test]
async fn a_conversation_taken_in_stays_held_after_a_rewind_to_before_it_ran_here() {
    let fx = fixture();
    let (core, worktree) = core_with_task(&fx).await;
    transcript(&fx, &worktree, "compacted", COMPACTED);
    let session = core
        .session_take_in(Some("demo"), CLAUDE, COMPACTED, None, Changes::Copied)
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
    let outside = core
        .outside_sessions(Some("demo"), None)
        .await
        .expect("lists");
    assert_eq!(outside.sessions, []);
    let again = core
        .session_take_in(Some("demo"), CLAUDE, COMPACTED, None, Changes::Copied)
        .await;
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
    let core = Arc::new(core);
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

    let outside = core
        .outside_sessions(Some("demo"), None)
        .await
        .expect("lists");
    assert_eq!(goes_of(&outside.sessions), [(COMPACTED, &task_one(moved))]);
    let session = core
        .session_take_in(Some("demo"), CLAUDE, COMPACTED, None, Changes::Copied)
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

    let outside = core
        .outside_sessions(Some("demo"), None)
        .await
        .expect("lists");
    let open: Vec<_> = outside.sessions.iter().map(|s| s.open_elsewhere).collect();
    assert_eq!(open, [Some(true)]);
    let refused = core
        .session_take_in(Some("demo"), CLAUDE, COMPACTED, None, Changes::Copied)
        .await;
    let pid = std::process::id();
    assert!(
        matches!(&refused, Err(Error::OpenElsewhere { pid: held, .. }) if *held == pid),
        "{refused:?}"
    );
    let said = refused.expect_err("is refused").to_string();
    assert!(said.contains(&format!("process {pid}")), "{said}");

    std::fs::remove_file(&record).expect("removes the record");
    let session = core
        .session_take_in(Some("demo"), CLAUDE, COMPACTED, None, Changes::Copied)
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

#[tokio::test]
async fn a_repository_lists_its_own_folders_as_copies_and_its_tasks_as_moves() {
    let fx = listed_fixture();
    let (core, worktree) = core_with_task(&fx).await;
    let src = fx.repo.join("src");
    std::fs::create_dir_all(&src).expect("test setup");
    let claude_worktree = fx.repo.join(".claude/worktrees/x");
    let at = claude_worktree.to_string_lossy();
    git(&fx.repo, &["worktree", "add", "--quiet", "-b", "x", &at]);
    let in_worktree = worktree.join("docs");
    std::fs::create_dir_all(&in_worktree).expect("test setup");
    let other = repository(&fx.repo.parent().expect("has a folder").join("other"));
    let ids = [
        "c-checkout",
        "c-src",
        "c-claude",
        "c-task",
        "c-in-task",
        "c-other",
    ];
    let folders = [
        &fx.repo,
        &src,
        &claude_worktree,
        &worktree,
        &in_worktree,
        &other,
    ];
    for (id, folder) in ids.iter().zip(folders) {
        transcript(&fx, folder, "compacted", id);
    }

    let outside = core
        .outside_sessions(Some("demo"), None)
        .await
        .expect("lists");
    assert_eq!(outside.problems, Vec::<String>::new());
    let copy = new_task_of("demo");
    let expected = [
        ("c-checkout", &copy),
        ("c-claude", &copy),
        ("c-in-task", &task_one(in_task)),
        ("c-src", &copy),
        ("c-task", &task_one(moved)),
    ];
    assert_eq!(goes_of(&outside.sessions), expected);
    let folder = outside.sessions.iter().find(|one| one.id == "c-src");
    assert_eq!(folder.map(|one| &one.folder), Some(&src));

    // One a session holds is listed no more.
    core.session_take_in(Some("demo"), CLAUDE, "c-task", None, Changes::Copied)
        .await
        .expect("takes it in");
    let again = core
        .outside_sessions(Some("demo"), None)
        .await
        .expect("lists");
    let ids: Vec<&str> = goes_of(&again.sessions)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(ids, ["c-checkout", "c-claude", "c-in-task", "c-src"]);
}

#[tokio::test]
async fn the_whole_machine_lists_every_folder_a_conversation_can_go_from() {
    let fx = listed_fixture();
    let (core, _) = core_with_task(&fx).await;
    let other = repository(&fx.repo.parent().expect("has a folder").join("other"));
    let gone = fx.repo.parent().expect("has a folder").join("gone");
    let temporary = TempDir::new().expect("test setup");
    let temporary = temporary.path().canonicalize().expect("resolves");
    transcript(&fx, &fx.repo, "compacted", "c-checkout");
    transcript(&fx, &other, "compacted", "c-other");
    transcript(&fx, &gone, "compacted", "c-gone");
    transcript(&fx, &temporary, "compacted", "c-temporary");
    let plain = plain();
    if let Some(plain) = &plain {
        transcript(&fx, plain.path(), "compacted", "c-plain");
    }

    let outside = core.outside_sessions(None, None).await.expect("lists");
    assert_eq!(outside.problems, Vec::<String>::new());
    let added = Goes::NewRepository {
        repository: other.clone(),
    };
    let mut expected = vec![("c-checkout", new_task_of("demo")), ("c-other", added)];
    if plain.is_some() {
        expected.push(("c-plain", Goes::Chat));
    }
    let expected: Vec<(&str, &Goes)> = expected.iter().map(|(id, goes)| (*id, goes)).collect();
    assert_eq!(goes_of(&outside.sessions), expected);
    // Nor are they taken in.
    for id in ["c-gone", "c-temporary"] {
        let refused = core
            .session_take_in(None, CLAUDE, id, None, Changes::Copied)
            .await;
        assert!(
            matches!(refused, Err(Error::TakeIn(_))),
            "{id}: {refused:?}"
        );
    }
}

#[tokio::test]
async fn twenty_six_conversations_are_listed_as_a_page_of_twenty_five_and_one() {
    let fx = listed_fixture();
    let (core, _) = core_with_task(&fx).await;
    for n in 0..26u64 {
        tiny_transcript(&fx, &fx.repo, &format!("c-{n:02}"), 1_800_000_000 + n);
    }

    let first = core.outside_sessions(None, None).await.expect("lists");
    assert_eq!(first.sessions.len(), 25);
    assert_eq!(first.sessions[0].id, "c-25");
    assert_eq!(first.sessions[24].id, "c-01");
    let older = Older {
        changed_at: 1_800_000_001,
        id: "c-01".into(),
    };
    assert_eq!(first.older.as_ref(), Some(&older));
    let rest = core
        .outside_sessions(None, Some(&older))
        .await
        .expect("lists");
    let ids: Vec<&str> = rest.sessions.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(ids, ["c-00"]);
    assert_eq!(rest.older, None);
    // A repository's pages are the same.
    let demo = core
        .outside_sessions(Some("demo"), Some(&older))
        .await
        .expect("lists");
    assert_eq!(demo.sessions.len(), 1);
}

/// The checkout of `fx` with a second commit, and changes of every kind not committed: a file
/// changed, a new one staged and one git does not track.
fn with_changes(fx: &common::Fixture) -> String {
    std::fs::write(fx.repo.join("lib.txt"), "one\n").expect("test setup");
    git(&fx.repo, &["add", "lib.txt"]);
    git(&fx.repo, &["commit", "--quiet", "-m", "second"]);
    std::fs::write(fx.repo.join("README.md"), "demo, changed\n").expect("test setup");
    std::fs::write(fx.repo.join("staged.txt"), "staged\n").expect("test setup");
    git(&fx.repo, &["add", "staged.txt"]);
    std::fs::write(fx.repo.join("notes.txt"), "notes\n").expect("test setup");
    git_text(&fx.repo, &["rev-parse", "HEAD"])
}

/// What the checkout at `repo` holds and how git sees it, to the byte.
fn as_it_stands(repo: &Path) -> (Vec<u8>, Vec<u8>, Vec<Option<Vec<u8>>>) {
    let status = git_out(
        repo,
        &["status", "--porcelain=v2", "-z", "--untracked-files=all"],
    );
    let staged = git_out(repo, &["diff", "--cached", "--name-only", "-z"]);
    let files = ["README.md", "staged.txt", "notes.txt", "lib.txt"];
    let held = files.map(|file| std::fs::read(repo.join(file)).ok());
    (status, staged, held.to_vec())
}

#[tokio::test]
async fn a_copy_goes_into_a_new_task_at_the_folders_commit_with_its_changes_unstaged() {
    let fx = listed_fixture();
    let (core, _) = core_with_task(&fx).await;
    let head = with_changes(&fx);
    transcript(&fx, &fx.repo, "compacted", COMPACTED);
    let before = as_it_stands(&fx.repo);

    let (session, task) = taken_in(&core, (Some("demo"), None), COMPACTED, Changes::Copied).await;
    assert_eq!(session.task_id, task.id);
    assert!(task.name.starts_with("write-the-release"), "{}", task.name);
    assert_eq!(task.base_ref, "main");
    let worktree = &task.worktree_path;
    assert_eq!(git_text(worktree, &["rev-parse", "HEAD"]), head);
    let read = |file: &str| std::fs::read_to_string(worktree.join(file)).ok();
    assert_eq!(read("README.md").as_deref(), Some("demo, changed\n"));
    assert_eq!(read("staged.txt").as_deref(), Some("staged\n"));
    assert_eq!(read("notes.txt").as_deref(), Some("notes\n"));
    assert_eq!(read("lib.txt").as_deref(), Some("one\n"));
    assert_eq!(git_text(worktree, &["diff", "--cached", "--name-only"]), "");
    // The folder it came from is as it was, to the byte.
    assert_eq!(as_it_stands(&fx.repo), before);

    // A copy holds no id of its own until its first start, and goes on from the total so far.
    assert_eq!(session.agent_session_id, None);
    let events = core.session_events(session.id).expect("reads");
    let copied = copied_in(COMPACTED, Some(1.5), &fx.repo, false);
    assert_eq!(events.last(), Some(&copied));
    assert_eq!(events.first(), Some(&typed("Write the release notes")));

    // Its agent alone is told where it began, and where it works now.
    let mut bus = core.subscribe();
    let told = say(&core, &mut bus, session.id, "instructions").await;
    let began = format!(
        "This conversation began outside Swarmed, in `{}`, and goes on here as a copy",
        fx.repo.display()
    );
    assert!(told.contains(&began), "{told}");
    assert!(
        told.contains("with its uncommitted changes copied in"),
        "{told}"
    );
    assert!(
        told.contains(&format!("work only in `{}`", worktree.display())),
        "{told}"
    );
    core.session_stop(session.id);
}

#[tokio::test]
async fn a_copy_forks_on_its_first_start_and_resumes_its_own_id_after() {
    let fx = listed_fixture();
    let (core, _) = core_with_task(&fx).await;
    transcript(&fx, &fx.repo, "compacted", COMPACTED);
    // Open in a terminal: a copy goes on all the same.
    let record = record_held(&fx, COMPACTED);
    let (session, _) = taken_in(&core, (Some("demo"), None), COMPACTED, Changes::LeftOut).await;

    let mut bus = core.subscribe();
    let first = say(&core, &mut bus, session.id, "resumed").await;
    let path = transcript_path(&fx, &fx.repo, COMPACTED);
    assert_eq!(first, format!("resumed {} at none forked", path.display()));
    let forked = core.session(session.id).expect("reads").agent_session_id;
    let forked = forked.expect("the init gave the copy an id of its own");
    // Conversation ids stay out of what a failure prints.
    assert!(
        forked.starts_with("fake-"),
        "the copy's id is the fake's own"
    );

    core.session_stop(session.id);
    let second = say(&core, &mut bus, session.id, "resumed").await;
    let unforked = format!("resumed {forked} at none");
    assert!(
        second == unforked,
        "it resumes its own id, unforked: {second}"
    );
    core.session_stop(session.id);
    std::fs::remove_file(&record).expect("removes the record");
    // The original is still held: a second copy would only repeat it.
    let listed = core.outside_sessions(None, None).await.expect("lists");
    assert_eq!(listed.sessions, []);
}

#[tokio::test]
async fn a_copy_whose_run_ended_before_its_init_forks_again_on_its_next_start() {
    let fx = listed_fixture();
    let (core, _) = core_with_task(&fx).await;
    transcript(&fx, &fx.repo, "compacted", COMPACTED);
    let (session, _) = taken_in(&core, (Some("demo"), None), COMPACTED, Changes::LeftOut).await;

    // Started, then stopped before anything was sent: its agent never said its init.
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    core.session_stop(session.id);
    assert_eq!(core.running_sessions(), Vec::<i64>::new());
    assert_eq!(
        core.session(session.id).expect("reads").agent_session_id,
        None
    );

    let mut bus = core.subscribe();
    let again = say(&core, &mut bus, session.id, "resumed").await;
    let path = transcript_path(&fx, &fx.repo, COMPACTED);
    assert_eq!(again, format!("resumed {} at none forked", path.display()));
    // The second run's own id: the first started, and this one forked again.
    let own = core.session(session.id).expect("reads").agent_session_id;
    let second_run = own.as_deref() == Some("fake-2");
    assert!(second_run, "the copy's id is the second run's own");
    core.session_stop(session.id);
}

#[tokio::test]
async fn a_copy_whose_original_is_gone_starts_anew_told_what_was_said() {
    let fx = listed_fixture();
    let (core, _) = core_with_task(&fx).await;
    transcript(&fx, &fx.repo, "compacted", COMPACTED);
    let (session, _) = taken_in(&core, (Some("demo"), None), COMPACTED, Changes::LeftOut).await;
    // Claude Code keeps it no more: resumed by its id, it would end before its init each time.
    std::fs::remove_file(transcript_path(&fx, &fx.repo, COMPACTED)).expect("removes it");

    let mut bus = core.subscribe();
    let first = say(&core, &mut bus, session.id, "Go on").await;
    assert!(first.contains("<earlier-conversation>"), "{first}");
    assert!(first.contains("Write the release notes"), "{first}");
    let events = core.session_events(session.id).expect("reads");
    let anew = AgentEvent::CopyStartedAnew {
        conversation: COMPACTED.into(),
    };
    assert_eq!(events.iter().filter(|event| **event == anew).count(), 1);
    let resumed = say(&core, &mut bus, session.id, "resumed").await;
    assert_eq!(resumed, "resumed none at none");

    // From then on it resumes its own conversation, told once, and forks nothing.
    let own = core.session(session.id).expect("reads").agent_session_id;
    let own = own.expect("the init gave it an id");
    core.session_stop(session.id);
    let again = say(&core, &mut bus, session.id, "resumed").await;
    let resumed_own = format!("resumed {own} at none");
    assert!(
        again == resumed_own,
        "it resumes its own id, unforked: {again}"
    );
    let next = say(&core, &mut bus, session.id, "Go on").await;
    assert!(!next.contains("<earlier-conversation>"), "{next}");
    core.session_stop(session.id);
}

#[tokio::test]
async fn a_copy_still_to_fork_keeps_its_agent_until_it_is_taken_back() {
    let fx = listed_fixture();
    let (core, _) = core_with(&fx, scripted_agent(&[])).await;
    transcript(&fx, &fx.repo, "compacted", COMPACTED);
    let (session, _) = taken_in(&core, (Some("demo"), None), COMPACTED, Changes::LeftOut).await;

    // Only Claude Code can fork it.
    let refused = core.session_set_agent(session.id, AGENT);
    assert!(
        matches!(refused, Err(Error::SessionBegun(id)) if id == session.id),
        "{refused:?}"
    );
    // Taken back to before its first message, it is told what was said as text, which any
    // agent takes.
    core.session_rewind(session.id, 1, false)
        .await
        .expect("takes it back");
    let moved = core
        .session_set_agent(session.id, AGENT)
        .expect("changes agent");
    assert_eq!(moved.agent, AGENT);
}

#[tokio::test]
async fn a_copy_without_the_changes_copies_nothing_and_says_so() {
    let fx = listed_fixture();
    let (core, _) = core_with_task(&fx).await;
    let head = with_changes(&fx);
    transcript(&fx, &fx.repo, "compacted", COMPACTED);

    let (session, task) = taken_in(&core, (None, None), COMPACTED, Changes::LeftOut).await;
    let worktree = &task.worktree_path;
    assert_eq!(git_text(worktree, &["rev-parse", "HEAD"]), head);
    assert_eq!(git_text(worktree, &["status", "--porcelain"]), "");
    let events = core.session_events(session.id).expect("reads");
    let copied = copied_in(COMPACTED, Some(1.5), &fx.repo, true);
    assert_eq!(events.last(), Some(&copied));

    let mut bus = core.subscribe();
    let told = say(&core, &mut bus, session.id, "instructions").await;
    let left = "without its uncommitted changes, which were left out";
    assert!(told.contains(left), "{told}");
    core.session_stop(session.id);
}

#[tokio::test]
async fn a_copy_whose_changes_cannot_be_copied_leaves_nothing_behind() {
    use std::os::unix::fs::PermissionsExt;

    let fx = listed_fixture();
    let (core, _) = core_with_task(&fx).await;
    let other = repository(&fx.repo.parent().expect("has a folder").join("other"));
    let secret = other.join("secret.txt");
    std::fs::write(&secret, "secret\n").expect("test setup");
    let locked = std::fs::Permissions::from_mode(0o000);
    std::fs::set_permissions(&secret, locked).expect("test setup");
    if std::fs::read(&secret).is_ok() {
        // As root, nothing is unreadable.
        return;
    }
    transcript(&fx, &other, "compacted", COMPACTED);

    let refused = core
        .session_take_in(None, CLAUDE, COMPACTED, None, Changes::Copied)
        .await;
    let open = std::fs::Permissions::from_mode(0o644);
    std::fs::set_permissions(&secret, open).expect("test cleanup");
    let said = refused.expect_err("is refused").to_string();
    assert!(said.contains("secret.txt"), "{said}");
    assert!(
        said.contains("Leave them out, or commit them first"),
        "{said}"
    );

    // No repository added, no task, branch, worktree or session left.
    let names: Vec<String> = core
        .projects()
        .expect("lists")
        .into_iter()
        .map(|project| project.name)
        .collect();
    assert_eq!(names, ["demo"]);
    assert_eq!(
        git_text(&other, &["branch", "--format=%(refname:short)"]),
        "main"
    );
    let worktrees = git_text(&other, &["worktree", "list", "--porcelain"]);
    assert_eq!(worktrees.matches("worktree ").count(), 1, "{worktrees}");
    let overview = core.overview().expect("reads");
    let sessions: usize = overview
        .iter()
        .flat_map(|project| &project.tasks)
        .map(|task| task.sessions.len())
        .sum();
    assert_eq!(sessions, 0);
    // Nothing holds it: it can be taken in once the changes are left out.
    let listed = core.outside_sessions(None, None).await.expect("lists");
    assert_eq!(goes_of(&listed.sessions).len(), 1);
}

#[tokio::test]
async fn a_repository_added_under_a_name_taken_gets_a_number() {
    let fx = listed_fixture();
    let (core, _) = core_with_task(&fx).await;
    let root = fx.repo.parent().expect("has a folder");
    let third = repository(&root.join("third"));
    core.project_add(&third, Some("other"))
        .await
        .expect("test setup");
    let other = repository(&root.join("other"));
    transcript(&fx, &other, "compacted", COMPACTED);

    let (session, task) = taken_in(&core, (None, None), COMPACTED, Changes::Copied).await;
    let added = core.project("other-2").expect("added under a number");
    assert_eq!(added.repo_path, other);
    assert_eq!(task.project_id, added.id);
    assert_eq!(session.task_id, task.id);
    assert_eq!(task.base_ref, "main");
}

#[tokio::test]
async fn a_conversation_of_a_folder_in_no_repository_goes_on_in_a_new_chat() {
    let Some(plain) = plain() else {
        return;
    };
    let fx = listed_fixture();
    let (core, _) = core_with_task(&fx).await;
    let folder = plain.path().canonicalize().expect("resolves");
    transcript(&fx, &folder, "compacted", COMPACTED);

    let (session, chat) = taken_in(&core, (None, None), COMPACTED, Changes::Copied).await;
    let chats = core.tasks(CHATS, false).expect("lists");
    assert_eq!(
        chats.iter().map(|chat| chat.id).collect::<Vec<_>>(),
        [chat.id]
    );
    assert_eq!(session.task_id, chat.id);
    let events = core.session_events(session.id).expect("reads");
    let copied = copied_in(COMPACTED, Some(1.5), &folder, false);
    assert_eq!(events.last(), Some(&copied));

    let mut bus = core.subscribe();
    let told = say(&core, &mut bus, session.id, "instructions").await;
    assert!(
        told.contains("a chat's folder, with no repository"),
        "{told}"
    );
    core.session_stop(session.id);
}

#[tokio::test]
async fn a_conversation_of_a_folder_in_a_tasks_worktree_is_a_copy_in_that_task() {
    let fx = listed_fixture();
    let (core, worktree) = core_with_task(&fx).await;
    let docs = worktree.join("docs");
    std::fs::create_dir_all(&docs).expect("test setup");
    transcript(&fx, &docs, "compacted", COMPACTED);

    let (session, task) = taken_in(&core, (Some("demo"), None), COMPACTED, Changes::Copied).await;
    assert_eq!(task.name, "one");
    assert_eq!(session.task_id, task.id);
    assert_eq!(session.agent_session_id, None);
    assert_eq!(core.tasks("demo", false).expect("lists").len(), 1);
    let events = core.session_events(session.id).expect("reads");
    assert_eq!(
        events.last(),
        Some(&copied_in(COMPACTED, Some(1.5), &docs, false))
    );

    let mut bus = core.subscribe();
    let told = say(&core, &mut bus, session.id, "instructions").await;
    assert!(told.contains("a folder of this worktree"), "{told}");
    core.session_stop(session.id);
}

#[tokio::test]
async fn a_conversation_asked_elsewhere_or_held_is_refused() {
    let fx = listed_fixture();
    let (core, _) = core_with_task(&fx).await;
    let third = repository(&fx.repo.parent().expect("has a folder").join("third"));
    core.project_add(&third, Some("third"))
        .await
        .expect("test setup");
    transcript(&fx, &fx.repo, "compacted", COMPACTED);

    let elsewhere = core
        .session_take_in(Some("third"), CLAUDE, COMPACTED, None, Changes::Copied)
        .await;
    let said = elsewhere.expect_err("is refused").to_string();
    assert!(said.contains("goes into a new task of demo"), "{said}");
    assert!(said.ends_with("not into the repository third"), "{said}");
    let into_task = core
        .session_take_in(
            Some("demo"),
            CLAUDE,
            COMPACTED,
            Some("one"),
            Changes::Copied,
        )
        .await;
    let said = into_task.expect_err("is refused").to_string();
    assert!(said.ends_with("not into the task one"), "{said}");

    let (session, _) = taken_in(&core, (Some("demo"), None), COMPACTED, Changes::LeftOut).await;
    let twice = core
        .session_take_in(None, CLAUDE, COMPACTED, None, Changes::Copied)
        .await;
    assert!(
        matches!(twice, Err(Error::ConversationHeld { session: held, .. }) if held == session.id),
        "{twice:?}"
    );
}

#[tokio::test]
async fn a_copy_taken_back_before_its_first_start_carries_the_text_and_forks_nothing() {
    let fx = listed_fixture();
    let (core, _) = core_with_task(&fx).await;
    transcript(&fx, &fx.repo, "compacted", COMPACTED);
    let (session, _) = taken_in(&core, (Some("demo"), None), COMPACTED, Changes::LeftOut).await;

    let done = core
        .session_rewind(session.id, 1, false)
        .await
        .expect("takes it back");
    assert!(!done.resumes);
    let mut bus = core.subscribe();
    let first = say(&core, &mut bus, session.id, "Go on").await;
    assert!(first.contains("<earlier-conversation>"), "{first}");
    assert!(first.contains("Write the release notes"), "{first}");
    let resumed = say(&core, &mut bus, session.id, "resumed").await;
    assert_eq!(resumed, "resumed none at none");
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
        in_auto: InAuto::AsksNothing,
    }
}

/// A core with fake Claude Code, `backend` as the agent [`AGENT`], and the repository's task
/// `one`, with that task's worktree.
async fn core_with(fx: &common::Fixture, backend: AcpBackend) -> (Arc<Core>, PathBuf) {
    let mut core =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    let info = AgentInfo {
        id: AGENT.into(),
        name: "Scripted".into(),
        models: vec![],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: None,
        hears_mid_turn: false,
        sends_to_background: false,
        usage: None,
    };
    core.add_agent(info, Arc::new(backend));
    core.project_add(&fx.repo, None).await.expect("test setup");
    let task = core
        .task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    (Arc::new(core), task.worktree_path)
}

#[tokio::test]
async fn an_acp_conversation_is_listed_taken_in_with_its_replay_and_resumed_once() {
    let fx = fixture();
    let (core, worktree) = core_with(&fx, scripted_agent(&LISTS_AND_LOADS)).await;

    let outside = core
        .outside_sessions(Some("demo"), None)
        .await
        .expect("lists");
    assert_eq!(outside.problems, Vec::<String>::new());
    // On the listing's second page.
    let listed = OutsideSession {
        agent: AGENT.into(),
        id: "acp-old".into(),
        title: Some("earlier work".into()),
        first_message: None,
        changed_at: Some(1_796_117_400),
        messages: None,
        open_elsewhere: None,
        folder: worktree,
        goes: task_one(moved),
    };
    assert_eq!(outside.sessions, [listed]);
    // Asked on a repository's first page alone: the pages after are Claude Code's.
    let older = Older {
        changed_at: 1_900_000_000,
        id: "a".into(),
    };
    let later = core
        .outside_sessions(Some("demo"), Some(&older))
        .await
        .expect("lists");
    assert_eq!(later.sessions, []);
    // Nor are they asked for the whole machine.
    let everywhere = core.outside_sessions(None, None).await.expect("lists");
    assert_eq!(everywhere.sessions, []);

    let session = core
        .session_take_in(Some("demo"), AGENT, "acp-old", None, Changes::Copied)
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
    let again = core
        .outside_sessions(Some("demo"), None)
        .await
        .expect("lists");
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
    let (quiet, _) = core_with(&fx, scripted_agent(&[])).await;
    let outside = quiet
        .outside_sessions(Some("demo"), None)
        .await
        .expect("lists");
    assert_eq!((outside.sessions, outside.problems), (vec![], vec![]));

    let fx = fixture();
    let missing = AcpBackend {
        program: "no-such-agent-anywhere".into(),
        ..scripted_agent(&[])
    };
    let (failing, _) = core_with(&fx, missing).await;
    let outside = failing
        .outside_sessions(Some("demo"), None)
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
        .session_take_in(Some("demo"), AGENT, "acp-old", None, Changes::Copied)
        .await;
    assert!(matches!(refused, Err(Error::TakeIn(_))), "{refused:?}");
    // Without a repository, an ACP agent's conversation is not looked for.
    let unnamed = failing
        .session_take_in(None, AGENT, "acp-old", None, Changes::Copied)
        .await;
    let said = unnamed.expect_err("is refused").to_string();
    assert!(said.contains("name the repository"), "{said}");
}

/// `future`, which a front end may run on any thread: it has to be `Send`.
fn sendable<T: Send>(future: T) -> T {
    future
}

#[tokio::test]
async fn a_chat_has_no_conversations_to_take_in() {
    let fx = fixture();
    let (core, _) = core_with_task(&fx).await;
    core.task_new(CHATS, "talk", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes a chat");
    let listed = sendable(core.outside_sessions(Some(CHATS), None)).await;
    assert!(matches!(listed, Err(Error::NoRepository)), "{listed:?}");
    let taking = core.session_take_in(Some(CHATS), CLAUDE, COMPACTED, None, Changes::Copied);
    let taken = sendable(taking).await;
    assert!(matches!(taken, Err(Error::NoRepository)), "{taken:?}");
}
