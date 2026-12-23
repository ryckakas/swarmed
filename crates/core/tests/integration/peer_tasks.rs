//! A session starting a new task for work that needs a branch of its own, against the scripted
//! agent.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use swarmed_core::agent::{AgentEvent, Auth, Supervision};
use swarmed_core::{
    CHATS, Core, Delivery, Error, MAX_SPAWNED, NewTaskOptions, PeerTask, Session, SessionOptions,
    SessionStatus, Settings, SetupStatus, hooks,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

use crate::common::{self, core_with_project, fixture, git, turn, write_config};

async fn core_with_task(fx: &common::Fixture) -> Arc<Core> {
    core_that(fx, true).await
}

/// A core with one task, in a process that stays after a turn as the window does, or not.
async fn core_that(fx: &common::Fixture, stays: bool) -> Arc<Core> {
    let mut core = core_with_project(fx).await;
    if stays {
        core.set_stays();
    }
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    Arc::new(core)
}

fn new_session(core: &Core) -> Session {
    core.session_new("demo", "one", &SessionOptions::default())
        .expect("creates")
}

/// The commit `name` points at in the repository at `dir`.
fn commit_of(dir: &Path, name: &str) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", name])
        .output()
        .expect("runs git");
    String::from_utf8(out.stdout)
        .expect("text")
        .trim()
        .to_string()
}

#[tokio::test]
async fn a_session_starts_a_task_of_its_own_whose_session_hears_from_it() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let mut told = core.subscribe();
    let asking = new_session(&core);
    let own = core.task("demo", "one").expect("exists").1;

    let asked = PeerTask {
        name: "fix-review",
        prompt: "Fix the review findings.",
        title: Some("Review fixes"),
        ..PeerTask::default()
    };
    let started = core
        .peer_start_task(asking.id, asked)
        .await
        .expect("starts");
    assert_eq!(started.task.name, "fix-review");
    assert_eq!(started.task.project_id, own.project_id);
    assert_ne!(started.task.worktree_path, own.worktree_path);
    assert_eq!(started.task.base_ref, own.base_ref);
    assert_eq!(started.session.task_id, started.task.id);
    assert_eq!(started.session.title, "Review fixes");
    // The first of a task of its own, not a helper of the starter's: it can start more. It
    // works for the starter all the same, and the database says so too.
    assert!(!started.session.spawned);
    assert_eq!(started.session.parent, Some(asking.id));
    let kept = core.session(started.session.id).expect("reads");
    assert_eq!((kept.parent, kept.spawned), (Some(asking.id), false));
    // The window hears of a task this process made.
    let tree = std::iter::from_fn(|| told.try_recv().ok())
        .any(|heard| heard.session_id == 0 && matches!(heard.event, AgentEvent::TreeChanged));
    assert!(tree, "the tree was not said to have changed");

    // Set up, its prompt goes, marked as the starter's words and asking for a report.
    let events = turn(&mut bus, started.session.id).await;
    let prompt = events
        .iter()
        .find_map(|event| match event {
            AgentEvent::UserMessage { text, .. } => Some(text.clone()),
            _ => None,
        })
        .expect("the prompt went");
    let mark = format!("Message from session {} (\"", asking.id);
    assert!(prompt.starts_with(&mark), "{prompt}");
    assert!(prompt.contains("Fix the review findings."), "{prompt}");
    assert!(
        prompt.contains(&format!("to session {}", asking.id)),
        "{prompt}"
    );

    // A name that is taken gives way, and a title left out is the prompt's, not the mark's.
    let again = PeerTask {
        name: "fix-review",
        prompt: "Fix the other findings.",
        ..PeerTask::default()
    };
    let second = core
        .peer_start_task(asking.id, again)
        .await
        .expect("starts");
    assert_eq!(second.task.name, "fix-review-2");
    assert_eq!(second.session.title, "Fix the other findings.");
}

#[tokio::test]
async fn a_task_checks_out_a_pull_requests_branch_or_stacks_on_one() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let asking = new_session(&core);
    git(&fx.repo, &["switch", "--quiet", "-c", "pr/5028"]);
    git(
        &fx.repo,
        &["commit", "--quiet", "--allow-empty", "-m", "the pr"],
    );
    git(&fx.repo, &["switch", "--quiet", "main"]);

    // A fix to another pull request: on its branch as it is.
    let on_branch = PeerTask {
        name: "fix-5028",
        prompt: "Fix it.",
        branch: Some("pr/5028"),
        ..PeerTask::default()
    };
    let fixing = core
        .peer_start_task(asking.id, on_branch)
        .await
        .expect("starts");
    assert_eq!(fixing.task.branch, "pr/5028");

    // The next of a stack: a new branch from that one, which is its base.
    let stacked = PeerTask {
        name: "next",
        prompt: "Build on it.",
        from: Some("pr/5028"),
        ..PeerTask::default()
    };
    let next = core
        .peer_start_task(asking.id, stacked)
        .await
        .expect("starts");
    assert_ne!(next.task.branch, "pr/5028");
    assert_eq!(next.task.base_ref, "pr/5028");
    assert_eq!(
        commit_of(&next.task.worktree_path, "HEAD"),
        commit_of(&fx.repo, "pr/5028")
    );

    // A branch that is nowhere, and an existing branch asked to start elsewhere, are refused.
    let nowhere = PeerTask {
        name: "lost",
        prompt: "Build on it.",
        from: Some("no/such"),
        ..PeerTask::default()
    };
    let refused = core.peer_start_task(asking.id, nowhere).await;
    assert!(
        matches!(refused, Err(Error::NoBranchToStartFrom(ref name)) if name == "no/such"),
        "{refused:?}"
    );
    // A commit named by way of a branch is no branch to keep as a base.
    let earlier = PeerTask {
        name: "earlier",
        prompt: "Build on it.",
        from: Some("pr/5028~1"),
        ..PeerTask::default()
    };
    let refused = core.peer_start_task(asking.id, earlier).await;
    assert!(
        matches!(refused, Err(Error::NoBranchToStartFrom(ref name)) if name == "pr/5028~1"),
        "{refused:?}"
    );
    let both = PeerTask {
        name: "both",
        prompt: "Build on it.",
        branch: Some("pr/5028"),
        from: Some("main"),
        ..PeerTask::default()
    };
    let refused = core.peer_start_task(asking.id, both).await;
    assert!(
        matches!(refused, Err(Error::ExistingBranchStartsFromNothing(_))),
        "{refused:?}"
    );
    let names: Vec<String> = core
        .tasks("demo", false)
        .expect("lists")
        .into_iter()
        .map(|task| task.name)
        .collect();
    assert_eq!(names, ["one", "fix-5028", "next"]);
}

#[tokio::test]
async fn a_task_stacks_on_a_branch_that_is_only_on_the_remote() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let asking = new_session(&core);
    let remote = fx.repo.with_file_name("origin.git");
    let remote = remote.to_string_lossy();
    git(&fx.repo, &["init", "--quiet", "--bare", &remote]);
    git(&fx.repo, &["remote", "add", "origin", &remote]);
    git(&fx.repo, &["switch", "--quiet", "-c", "feature-x"]);
    git(
        &fx.repo,
        &["commit", "--quiet", "--allow-empty", "-m", "the pr"],
    );
    git(&fx.repo, &["push", "--quiet", "origin", "feature-x"]);
    let pushed = commit_of(&fx.repo, "feature-x");
    git(&fx.repo, &["switch", "--quiet", "main"]);
    git(&fx.repo, &["branch", "--quiet", "-D", "feature-x"]);

    // Named as a pull request names its head, and with its remote: the same branch.
    for (name, from) in [("short", "feature-x"), ("whole", "origin/feature-x")] {
        let stacked = PeerTask {
            name,
            prompt: "Build on it.",
            from: Some(from),
            ..PeerTask::default()
        };
        let next = core
            .peer_start_task(asking.id, stacked)
            .await
            .expect("starts");
        assert_eq!(next.task.base_ref, "origin/feature-x");
        assert_eq!(commit_of(&next.task.worktree_path, "HEAD"), pushed);
    }
}

#[tokio::test]
async fn a_task_is_refused_to_a_helper_a_chat_and_an_empty_prompt() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let asking = new_session(&core);
    let asked = |prompt| PeerTask {
        name: "work",
        prompt,
        ..PeerTask::default()
    };

    assert!(matches!(
        core.peer_start_task(asking.id, asked(" \n")).await,
        Err(Error::EmptyMessage)
    ));
    let helper = core
        .peer_spawn(asking.id, "a part", None, None)
        .expect("spawns");
    turn(&mut bus, helper.id).await;
    let refused = core.peer_start_task(helper.id, asked("more")).await;
    assert!(
        matches!(refused, Err(Error::Peers(ref reason)) if reason.contains("cannot start tasks")),
        "{refused:?}"
    );

    let free = NewTaskOptions {
        free_name: true,
        ..NewTaskOptions::default()
    };
    core.task_new(CHATS, "question", free, &hooks::discard)
        .await
        .expect("makes a chat");
    let chat = core
        .session_new(CHATS, "question", &SessionOptions::default())
        .expect("creates");
    let refused = core.peer_start_task(chat.id, asked("work")).await;
    assert!(
        matches!(refused, Err(Error::Peers(ref reason)) if reason.contains("no repository")),
        "{refused:?}"
    );
    assert_eq!(core.tasks("demo", false).expect("lists").len(), 1);
}

#[tokio::test]
async fn a_task_is_refused_while_as_many_work_for_the_session_as_may() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let asking = new_session(&core);
    // However they came to work for it: these the user chose.
    for _ in 0..MAX_SPAWNED {
        let another = new_session(&core);
        core.session_set_parent(another.id, Some(asking.id))
            .expect("works for it");
    }
    let asked = PeerTask {
        name: "work",
        prompt: "one more part",
        ..PeerTask::default()
    };
    let refused = core.peer_start_task(asking.id, asked).await;
    assert!(
        matches!(refused, Err(Error::Peers(ref reason)) if reason.contains("the most allowed")),
        "{refused:?}"
    );
    assert_eq!(core.tasks("demo", false).expect("lists").len(), 1);
}

/// What the tool server of `core` answers session `from`'s `start_task` call for `name`.
async fn asked_over_the_socket(core: &Arc<Core>, from: i64, name: &str) -> serde_json::Value {
    let socket = core.serve_session_tools().expect("serves");
    let request = serde_json::json!({
        "session": from, "tool": "start_task",
        "arguments": { "name": name, "prompt": "Do the work.", "title": "Work" },
    });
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
    serde_json::from_str(&line).expect("json")
}

#[tokio::test]
async fn a_command_that_ends_with_its_turn_starts_no_task() {
    let fx = fixture();
    let core = core_that(&fx, false).await;
    let asking = new_session(&core);
    let answer = asked_over_the_socket(&core, asking.id, "cut-short").await;
    assert_eq!(answer["ok"], false, "{answer}");
    let text = answer["text"].as_str().expect("text");
    assert!(text.contains("from the command line"), "{text}");
    assert!(core.task("demo", "cut-short").is_err());
}

#[tokio::test]
async fn the_tool_server_starts_a_task_over_its_socket() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let asking = new_session(&core);
    core.session_start(asking.id, Auth::Subscription)
        .expect("starts");
    let answer = asked_over_the_socket(&core, asking.id, "over-the-wire").await;
    assert_eq!(answer["ok"], true, "{answer}");
    let text = answer["text"].as_str().expect("text");
    assert!(text.starts_with("Started task `over-the-wire`"), "{text}");
    let (_, task) = core.task("demo", "over-the-wire").expect("made");
    let sessions = core.sessions("demo", "over-the-wire").expect("lists");
    assert_eq!(sessions.len(), 1);
    assert!(
        text.contains(&format!("with session {}", sessions[0].id)),
        "{text}"
    );
    assert!(text.contains(&task.branch), "{text}");
}

#[tokio::test]
async fn a_task_s_session_has_the_role_its_starter_may_start() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let with_role = |role: &str| SessionOptions {
        role: Some(role.into()),
        ..SessionOptions::default()
    };
    let architect = core
        .session_new("demo", "one", &with_role("architect"))
        .expect("creates");
    let asked = |name, role| PeerTask {
        name,
        prompt: "Plan the export.",
        role,
        ..PeerTask::default()
    };
    // Without a role asked for, the one an architect starts: a planner.
    let started = core
        .peer_start_task(architect.id, asked("export", None))
        .await
        .expect("starts");
    assert_eq!(started.session.role.as_deref(), Some("planner"));
    assert_eq!(started.session.parent, Some(architect.id));
    let refused = core
        .peer_start_task(architect.id, asked("build", Some("implementer")))
        .await;
    assert!(
        matches!(&refused, Err(Error::Peers(why)) if why.contains("may start only planner or reviewer")),
        "{refused:?}"
    );
    // In plan mode, as a planner starts, with the supervision its starter had before its own
    // role took its place to put back.
    assert_eq!(architect.supervision, Supervision::Plan);
    assert_eq!(started.session.supervision, Supervision::Plan);
    core.session_set_role(started.session.id, None)
        .expect("takes it off");
    let without = core.session(started.session.id).expect("reads");
    assert_eq!(without.supervision, SessionOptions::default().supervision);

    // An architect another session started starts tasks all the same: its role decides.
    let user_s = new_session(&core);
    let spawned = core
        .peer_spawn(user_s.id, "Shape the export.", None, Some("architect"))
        .expect("spawns");
    assert!(spawned.spawned);
    let started = core
        .peer_start_task(spawned.id, asked("export-part", None))
        .await
        .expect("a role that starts sessions may");
    assert_eq!(started.session.parent, Some(spawned.id));

    let implementer = core
        .session_new("demo", "one", &with_role("implementer"))
        .expect("creates");
    let refused = core
        .peer_start_task(implementer.id, asked("more", None))
        .await;
    assert!(
        matches!(&refused, Err(Error::Peers(why)) if why.contains("starts no sessions")),
        "{refused:?}"
    );
}

#[tokio::test]
async fn a_planner_starts_a_planner_in_a_task_of_its_own_for_work_outside_its_part() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let options = SessionOptions {
        role: Some("architect".into()),
        ..SessionOptions::default()
    };
    let architect = core.session_new("demo", "one", &options).expect("creates");
    let asked = |name, role| PeerTask {
        name,
        prompt: "Plan your part.",
        role,
        ..PeerTask::default()
    };
    let planner = core
        .peer_start_task(architect.id, asked("export", None))
        .await
        .expect("starts")
        .session;
    assert_eq!(planner.role.as_deref(), Some("planner"));

    // Work outside its part goes to a planner in a task of its own, which works for it and
    // plans first, as any planner does.
    let started = core
        .peer_start_task(planner.id, asked("export-fix", Some("planner")))
        .await
        .expect("a planner starts a planner in a task");
    let fixing = started.session;
    assert_eq!(fixing.role.as_deref(), Some("planner"));
    assert_eq!(fixing.parent, Some(planner.id));
    assert!(!fixing.spawned);
    assert_ne!(fixing.task_id, planner.task_id);
    assert_eq!(fixing.supervision, Supervision::Plan);
    // Beside itself, never: the refusal says to start a task.
    let refused = core.peer_spawn(planner.id, "Plan the fix.", None, Some("planner"));
    assert!(
        matches!(&refused, Err(Error::Peers(why)) if why.contains("only in a task of its own, with start_task")),
        "{refused:?}"
    );
    // And no architect, in a task or not.
    let refused = core
        .peer_start_task(planner.id, asked("whole", Some("architect")))
        .await;
    assert!(
        matches!(&refused, Err(Error::Peers(why)) if why.contains("may start only implementer, reviewer or planner")),
        "{refused:?}"
    );

    // Closed once it is idle, it is the planner's to reopen, in its task, as it was started.
    soon(|| set_up(&core, "export-fix")).await;
    let waiting = || core.session(fixing.id).expect("reads").status == SessionStatus::Waiting;
    soon(waiting).await;
    core.session_interrupt(fixing.id).expect("interrupts");
    turn(&mut bus, fixing.id).await;
    core.peer_close(planner.id, fixing.id).expect("closes it");
    let listed = core.peer_sessions(planner.id).expect("lists");
    let closed = format!("{}\tclosed", fixing.id);
    assert!(
        listed.lines().any(|line| line.starts_with(&closed)),
        "listed as one to reopen: {listed}"
    );
    let reopened = core.peer_reopen(planner.id, fixing.id, "The fix is wanted after all.");
    assert_eq!(reopened.expect("reopens"), Delivery::Reopened);

    // Third in a row under the architect, it still starts its implementers, the fourth.
    let implementer = core
        .peer_spawn(fixing.id, "Build the fix.", None, None)
        .expect("starts its implementer");
    assert_eq!(implementer.role.as_deref(), Some("implementer"));
    assert_eq!(implementer.task_id, fixing.task_id);
    turn(&mut bus, implementer.id).await;
    // But no planner of its own: the fourth could start no implementers, so it is refused
    // here, where its starter can still ask whom it works for.
    let refused = core
        .peer_start_task(fixing.id, asked("export-fix-more", Some("planner")))
        .await;
    assert!(
        matches!(&refused, Err(Error::Peers(why)) if why.contains("would be the last of 4")),
        "{refused:?}"
    );
}

/// Waits until `check` holds, for as long as a setup may take to get there on a slow machine.
async fn soon(mut check: impl FnMut() -> bool) {
    for _ in 0..400 {
        if check() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("it never came to pass");
}

/// Whether task `name`'s setup is over, as the sidebar is told: it is neither under way nor
/// cut short.
fn set_up(core: &Core, name: &str) -> bool {
    let overview = core.overview().expect("reads the tree");
    let mut tasks = overview.into_iter().flat_map(|project| project.tasks);
    tasks.any(|overview| overview.task.name == name && overview.setting_up.is_none())
}

/// The ids of task `name`'s closed sessions.
fn closed_in(core: &Core, name: &str) -> Vec<i64> {
    let closed = core.sessions_closed("demo", name).expect("lists");
    closed.iter().map(|session| session.id).collect()
}

/// Fails unless `result` is `peer_close` refusing a session that is not the caller's.
fn not_yours(result: &Result<(), Error>) {
    assert!(
        matches!(result, Err(Error::Peers(reason)) if reason.contains("not yours")),
        "{result:?}"
    );
}

#[tokio::test]
async fn a_session_closes_one_it_started_with_start_task_and_its_task_stays() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let (asking, stranger) = (new_session(&core), new_session(&core));
    let asked = PeerTask {
        name: "fix-review",
        prompt: "Fix the review findings.",
        ..PeerTask::default()
    };
    let started = core
        .peer_start_task(asking.id, asked)
        .await
        .expect("starts");
    let id = started.session.id;
    turn(&mut bus, id).await;

    // Not another session's to close, and the new one cannot close its starter.
    not_yours(&core.peer_close(stranger.id, id));
    not_yours(&core.peer_close(id, asking.id));
    core.peer_close(asking.id, id).expect("closes it");
    assert_eq!(closed_in(&core, "fix-review"), [id]);
    // Only the session: the task, its worktree and its branch stay.
    let (_, task) = core.task("demo", "fix-review").expect("still there");
    assert!(task.worktree_path.is_dir());
    assert_eq!(
        commit_of(&fx.repo, &task.branch),
        commit_of(&task.worktree_path, "HEAD")
    );
    assert_eq!(core.tasks("demo", false).expect("lists").len(), 2);
}

/// One call of a session tool by session `from`, as the tool server makes it, and what the
/// agent is told: whether it worked, and the text.
async fn tool(
    socket: &Path,
    from: i64,
    name: &str,
    arguments: serde_json::Value,
) -> (bool, String) {
    let request = serde_json::json!({ "session": from, "tool": name, "arguments": arguments });
    let mut stream = UnixStream::connect(socket).await.expect("connects");
    stream
        .write_all(format!("{request}\n").as_bytes())
        .await
        .expect("writes");
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .await
        .expect("reads");
    let answer: serde_json::Value = serde_json::from_str(&line).expect("json");
    let text = answer["text"].as_str().unwrap_or_default().to_string();
    (answer["ok"] == true, text)
}

#[tokio::test]
async fn a_session_reopens_one_it_started_whose_task_was_put_away_and_the_task_comes_back() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let socket = core.serve_session_tools().expect("serves");
    let mut bus = core.subscribe();
    let asking = new_session(&core);
    let asked = PeerTask {
        name: "fix-review",
        prompt: "Fix the review findings.",
        title: Some("Review fixes"),
        ..PeerTask::default()
    };
    let started = core
        .peer_start_task(asking.id, asked)
        .await
        .expect("starts");
    let id = started.session.id;
    turn(&mut bus, id).await;
    // Its pull request merged, say, and the user puts the task away, its sessions with it.
    let closing = Settings {
        put_away_closes_sessions: true,
        ..core.settings().expect("reads")
    };
    core.set_settings(&closing).expect("saves");
    core.task_done("demo", "fix-review", false, &hooks::discard)
        .await
        .expect("puts away");
    assert_eq!(closed_in(&core, "fix-review"), [id]);
    let done = |core: &Core| core.task("demo", "fix-review").expect("exists").1.done_at;
    assert!(done(&core).is_some());

    // The session that started it sees it closed, and why.
    let (ok, listed) = tool(&socket, asking.id, "list_sessions", serde_json::json!({})).await;
    assert!(ok, "{listed}");
    let line = listed
        .lines()
        .find(|line| line.starts_with(&format!("{id}\t")))
        .expect("listed");
    assert!(
        line.starts_with(&format!(
            "{id}\tclosed when its task was put away\ttask fix-review\tyou\t"
        )),
        "{line}"
    );

    // A plain message does not bring it back; a reopen does, and its task with it.
    let message = serde_json::json!({ "session_id": id, "text": "A review asks for a fix." });
    let (ok, said) = tool(&socket, asking.id, "send_message", message).await;
    assert!(!ok && said.contains("written to with `reopen`"), "{said}");
    let reopening = serde_json::json!({
        "session_id": id, "text": "A review asks for a fix.", "reopen": true,
    });
    let (ok, said) = tool(&socket, asking.id, "send_message", reopening).await;
    assert!(ok && said.starts_with("Reopened"), "{said}");
    let events = turn(&mut bus, id).await;
    let told = |event: &AgentEvent| {
        matches!(event, AgentEvent::UserMessage { text, .. }
            if text.ends_with("A review asks for a fix."))
    };
    assert!(events.iter().any(told), "{events:?}");
    assert_eq!(done(&core), None);
    assert_eq!(closed_in(&core, "fix-review"), Vec::<i64>::new());
}

#[tokio::test]
async fn one_closed_when_the_task_it_works_for_was_put_away_names_that_task() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let asking = new_session(&core);
    let asked = PeerTask {
        name: "fix-review",
        prompt: "Fix the review findings.",
        ..PeerTask::default()
    };
    let started = core
        .peer_start_task(asking.id, asked)
        .await
        .expect("starts");
    let id = started.session.id;
    turn(&mut bus, id).await;
    // The asking session's task is put away with the sessions of others that work for it.
    let put_away = core
        .task_done("demo", "one", true, &hooks::discard)
        .await
        .expect("puts away");
    assert_eq!(put_away.workers_closed, [id]);
    assert_eq!(closed_in(&core, "fix-review"), [id]);

    let listed = core.peer_sessions(asking.id).expect("lists");
    let line = listed
        .lines()
        .find(|line| line.starts_with(&format!("{id}\t")))
        .expect("listed");
    assert!(
        line.contains("\tclosed when task one was put away\ttask fix-review\t"),
        "{line}"
    );
}

#[tokio::test]
async fn an_architect_and_its_planner_close_only_the_sessions_each_started() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let (mut planning, mut building) = (core.subscribe(), core.subscribe());
    let options = SessionOptions {
        role: Some("architect".into()),
        ..SessionOptions::default()
    };
    let architect = core.session_new("demo", "one", &options).expect("creates");
    let asked = |name| PeerTask {
        name,
        prompt: "Do your part.",
        ..PeerTask::default()
    };
    let planner = core
        .peer_start_task(architect.id, asked("plan"))
        .await
        .expect("starts")
        .session;
    let implementer = core
        .peer_start_task(planner.id, asked("build"))
        .await
        .expect("starts")
        .session;
    assert_eq!(planner.role.as_deref(), Some("planner"));
    assert_eq!(implementer.role.as_deref(), Some("implementer"));
    turn(&mut building, implementer.id).await;

    // One further down is the planner's, not the architect's.
    not_yours(&core.peer_close(architect.id, implementer.id));
    core.peer_close(planner.id, implementer.id)
        .expect("the planner closes its implementer");

    // The planner waits for its plan to be approved: at work, until its turn is stopped.
    let waiting = || core.session(planner.id).expect("reads").status == SessionStatus::Waiting;
    soon(waiting).await;
    let refused = core.peer_close(architect.id, planner.id);
    assert!(
        matches!(refused, Err(Error::Peers(ref reason)) if reason.contains("still at work")),
        "{refused:?}"
    );
    core.session_interrupt(planner.id).expect("interrupts");
    turn(&mut planning, planner.id).await;
    core.peer_close(architect.id, planner.id)
        .expect("the architect closes its planner");
    assert_eq!(closed_in(&core, "build"), [implementer.id]);
    assert_eq!(closed_in(&core, "plan"), [planner.id]);
}

#[tokio::test]
async fn one_the_user_moves_away_is_no_longer_its_starter_s_to_close() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let (asking, other) = (new_session(&core), new_session(&core));
    let asked = PeerTask {
        name: "work",
        prompt: "Do the work.",
        ..PeerTask::default()
    };
    let id = core
        .peer_start_task(asking.id, asked)
        .await
        .expect("starts")
        .session
        .id;
    turn(&mut bus, id).await;
    // Moved to work for another, it is neither that one's, which did not start it, nor its
    // starter's, which it no longer works for.
    core.session_set_parent(id, Some(other.id)).expect("moved");
    not_yours(&core.peer_close(other.id, id));
    not_yours(&core.peer_close(asking.id, id));
    // Moved back, it is its starter's again: the user's moves never change who started it.
    core.session_set_parent(id, Some(asking.id))
        .expect("moved back");
    core.peer_close(asking.id, id).expect("closes it");
}

#[tokio::test]
async fn a_session_is_not_closed_while_its_task_is_set_up_or_its_prompt_waits_for_that() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let asking = new_session(&core);
    let refused_for = |result: Result<(), Error>, why: &str| {
        assert!(
            matches!(result, Err(Error::Peers(ref reason)) if reason.contains(why)),
            "{result:?}"
        );
    };

    // A setup that waits for a file called `go` in the worktree.
    write_config(
        &fx,
        "[hooks]\nsetup = \"while [ ! -f go ]; do sleep 0.05; done\"\n",
    );
    let asked = |name| PeerTask {
        name,
        prompt: "Do the work.",
        ..PeerTask::default()
    };
    let started = core
        .peer_start_task(asking.id, asked("slow"))
        .await
        .expect("starts");
    let id = started.session.id;
    refused_for(core.peer_close(asking.id, id), "still being set up");
    std::fs::write(started.task.worktree_path.join("go"), "").expect("test setup");
    turn(&mut bus, id).await;
    // The setup is over only once what it started with the prompt has gone.
    soon(|| set_up(&core, "slow")).await;
    core.peer_close(asking.id, id).expect("set up, it closes");

    // A setup that fails leaves the prompt waiting, which closing would drop.
    write_config(&fx, "[hooks]\nsetup = \"exit 3\"\n");
    let failed = core
        .peer_start_task(asking.id, asked("failing"))
        .await
        .expect("starts");
    let id = failed.session.id;
    soon(|| set_up(&core, "failing")).await;
    let (_, task) = core.task("demo", "failing").expect("made");
    assert_eq!(task.setup, SetupStatus::Failed);
    assert!(core.session(id).expect("reads").waits_for_setup);
    refused_for(core.peer_close(asking.id, id), "still waits");
    assert_eq!(closed_in(&core, "failing"), Vec::<i64>::new());
    assert_eq!(core.session_queue(id).expect("reads").len(), 1);
}

#[tokio::test]
async fn closing_a_session_it_started_makes_room_for_another() {
    let fx = fixture();
    let core = core_with_task(&fx).await;
    let mut bus = core.subscribe();
    let asking = new_session(&core);
    // All but one the user chose, which are not the agent's to close.
    for _ in 1..MAX_SPAWNED {
        let another = new_session(&core);
        core.session_set_parent(another.id, Some(asking.id))
            .expect("works for it");
    }
    let asked = |name| PeerTask {
        name,
        prompt: "Do the work.",
        ..PeerTask::default()
    };
    let id = core
        .peer_start_task(asking.id, asked("first"))
        .await
        .expect("starts")
        .session
        .id;
    turn(&mut bus, id).await;
    let full = core.peer_start_task(asking.id, asked("second")).await;
    assert!(
        matches!(full, Err(Error::Peers(ref reason)) if reason.contains("the most allowed")),
        "{full:?}"
    );

    core.peer_close(asking.id, id).expect("closes it");
    core.peer_start_task(asking.id, asked("second"))
        .await
        .expect("there is room again");
}
