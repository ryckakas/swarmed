//! What a pin keeps (#613): a pinned session is not closed or deleted, and a pinned task, or one
//! with a pinned session, is not put away or removed, by hand, along with another, or by the
//! user's rules and the clean-up, until it is unpinned. A refusal leaves everything as it was.

use swarmed_core::agent::Auth;
use swarmed_core::{
    CHATS, CleanupKind, Core, Error, NewTaskOptions, RemoveOptions, Session, SessionOptions,
    Settings, hooks,
};

use crate::common::{self, core_with_project, fixture, turn};

/// A core with a repository `demo` and tasks `one` and `two` in it.
async fn core_with_tasks(fx: &common::Fixture) -> Core {
    let core = core_with_project(fx).await;
    for name in ["one", "two"] {
        core.task_new("demo", name, NewTaskOptions::default(), &hooks::discard)
            .await
            .expect("test setup");
    }
    core
}

/// A new session of `task`, its agent running, after one turn.
async fn running_session(core: &Core, task: &str) -> Session {
    let mut bus = core.subscribe();
    let session = core
        .session_new("demo", task, &SessionOptions::default())
        .expect("test setup");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    core.session_send(session.id, "hello").expect("sends");
    turn(&mut bus, session.id).await;
    session
}

const FORCED: RemoveOptions = RemoveOptions {
    force: true,
    delete_branch: true,
};

fn open_ids(core: &Core, task: &str) -> Vec<i64> {
    let open = core.sessions("demo", task).expect("lists");
    open.iter().map(|session| session.id).collect()
}

fn refused_for_session(result: &swarmed_core::Result<impl std::fmt::Debug>, id: i64) {
    assert!(
        matches!(result, Err(Error::SessionPinned { id: refused, .. }) if *refused == id),
        "{result:?}"
    );
}

fn refused_for_task(result: &swarmed_core::Result<impl std::fmt::Debug>, task: &str) {
    assert!(
        matches!(result, Err(Error::TaskPinned { task: refused, .. }) if refused == task),
        "{result:?}"
    );
}

#[tokio::test]
async fn a_pinned_session_is_neither_closed_nor_deleted_until_it_is_unpinned() {
    let fx = fixture();
    let core = core_with_tasks(&fx).await;
    let session = running_session(&core, "one").await;
    core.session_pin(session.id, true).expect("pins");

    let closed = core.session_close(session.id, false);
    refused_for_session(&closed, session.id);
    assert_eq!(
        closed.expect_err("refused").to_string(),
        format!(
            "session {} (\"{}\") is pinned: unpin it first",
            session.id,
            core.session(session.id).expect("there").title
        )
    );
    refused_for_session(&core.session_delete(session.id), session.id);
    // Nothing changed: the session is open, pinned, and its agent still runs.
    assert_eq!(open_ids(&core, "one"), [session.id]);
    assert!(core.session(session.id).expect("there").pinned);
    assert!(core.running_sessions().contains(&session.id));

    core.session_pin(session.id, false).expect("unpins");
    core.session_close(session.id, false).expect("closes");
    assert_eq!(open_ids(&core, "one"), [0; 0]);
    core.session_delete(session.id).expect("deletes");
    assert!(core.session(session.id).is_err());
}

#[tokio::test]
async fn a_pinned_task_is_neither_put_away_nor_removed_until_it_is_unpinned() {
    let fx = fixture();
    let core = core_with_tasks(&fx).await;
    let session = running_session(&core, "one").await;
    core.task_pin("demo", "one", true).expect("pins");

    let put = core.task_done("demo", "one", false, &hooks::discard).await;
    refused_for_task(&put, "one");
    let removed = core
        .task_remove("demo", "one", FORCED, &hooks::discard)
        .await;
    refused_for_task(&removed, "one");
    let (_, task) = core.task("demo", "one").expect("still there");
    assert_eq!(task.done_at, None);
    assert!(task.worktree_path.exists());
    assert!(core.running_sessions().contains(&session.id));

    core.task_pin("demo", "one", false).expect("unpins");
    core.task_done("demo", "one", false, &hooks::discard)
        .await
        .expect("puts away");
    core.task_remove("demo", "one", FORCED, &hooks::discard)
        .await
        .expect("removes");
    assert!(!task.worktree_path.exists());

    // A chat is kept the same way.
    let chat = core
        .task_new(CHATS, "notes", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes a chat");
    core.task_pin(CHATS, &chat.name, true).expect("pins");
    let removed = core
        .task_remove(CHATS, &chat.name, FORCED, &hooks::discard)
        .await;
    refused_for_task(&removed, &chat.name);
    assert!(chat.worktree_path.exists());
    core.task_pin(CHATS, &chat.name, false).expect("unpins");
    core.task_remove(CHATS, &chat.name, FORCED, &hooks::discard)
        .await
        .expect("removes");
}

#[tokio::test]
async fn a_pinned_session_keeps_its_task_and_its_repository() {
    let fx = fixture();
    let core = core_with_tasks(&fx).await;
    let session = running_session(&core, "two").await;
    core.session_pin(session.id, true).expect("pins");

    let put = core.task_done("demo", "two", false, &hooks::discard).await;
    refused_for_session(&put, session.id);
    assert!(
        put.expect_err("refused")
            .to_string()
            .contains("of task `two`"),
        "names the task"
    );
    let removed = core
        .task_remove("demo", "two", FORCED, &hooks::discard)
        .await;
    refused_for_session(&removed, session.id);
    // Asked of every task before any goes: `one`, before `two`, stays too.
    let project = core.project_remove("demo", true, &hooks::discard).await;
    refused_for_session(&project, session.id);
    assert_eq!(core.tasks("demo", false).expect("lists").len(), 2);
    assert_eq!(core.task("demo", "two").expect("there").1.done_at, None);
    assert!(core.running_sessions().contains(&session.id));

    core.session_pin(session.id, false).expect("unpins");
    core.project_remove("demo", true, &hooks::discard)
        .await
        .expect("removes");
    assert!(core.project("demo").is_err());
}

#[tokio::test]
async fn nothing_closes_a_pinned_session_along_with_the_one_it_works_for() {
    let fx = fixture();
    let core = core_with_tasks(&fx).await;
    let lead = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("makes");
    let worker = core
        .session_new("demo", "two", &SessionOptions::default())
        .expect("makes");
    core.session_set_parent(worker.id, Some(lead.id))
        .expect("works for it");
    core.session_pin(worker.id, true).expect("pins");

    refused_for_session(&core.session_close(lead.id, true), worker.id);
    let put = core.task_done("demo", "one", true, &hooks::discard).await;
    refused_for_session(&put, worker.id);
    assert_eq!(open_ids(&core, "one"), [lead.id]);
    assert_eq!(open_ids(&core, "two"), [worker.id]);
    assert_eq!(core.task("demo", "one").expect("there").1.done_at, None);

    // Without the workers, the pinned one is not touched, and the rest goes.
    core.task_done("demo", "one", false, &hooks::discard)
        .await
        .expect("puts away");
    assert_eq!(open_ids(&core, "two"), [worker.id]);
}

#[tokio::test]
async fn an_agent_cannot_close_a_session_the_user_pinned() {
    let fx = fixture();
    let core = core_with_tasks(&fx).await;
    let mut bus = core.subscribe();
    let parent = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("makes");
    let child = core
        .peer_spawn(parent.id, "a part", None, None)
        .expect("spawns");
    turn(&mut bus, child.id).await;
    core.session_pin(child.id, true).expect("pins");

    let closed = core.peer_close(parent.id, child.id);
    assert!(
        closed
            .as_ref()
            .is_err_and(|error| error.to_string().contains("the user pinned that session")),
        "{closed:?}"
    );
    assert!(open_ids(&core, "one").contains(&child.id));

    core.session_pin(child.id, false).expect("unpins");
    core.peer_close(parent.id, child.id).expect("closes");
}

/// The user's settings with `change` made to the defaults.
fn settings(change: impl FnOnce(&mut Settings)) -> Settings {
    let mut settings = Settings::default();
    change(&mut settings);
    settings
}

#[tokio::test]
async fn the_rules_and_the_clean_up_pass_over_what_a_pin_keeps() {
    let fx = fixture();
    let core = core_with_tasks(&fx).await;
    core.arrive().expect("arrives");
    let session = running_session(&core, "one").await;
    core.task_remove("demo", "two", FORCED, &hooks::discard)
        .await
        .expect("leaves `one` alone");
    core.set_settings(&settings(|s| {
        s.put_away_idle = true;
        s.put_away_idle_days = 3;
        s.put_away_remove_days = 1;
    }))
    .expect("saves");
    // As if the task were made, and its session last spoke, four days ago.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute_batch(
        "UPDATE tasks SET created_at = datetime('now', '-4 days'); \
         UPDATE session_events SET created_at = datetime('now', '-4 days');",
    )
    .expect("backdates");

    // Pinned, or with its session pinned, the idle rule passes over it.
    core.task_pin("demo", "one", true).expect("pins");
    assert_eq!(core.tasks_put_away_due().await.expect("looks"), []);
    core.task_pin("demo", "one", false).expect("unpins");
    core.session_pin(session.id, true).expect("pins");
    assert_eq!(core.tasks_put_away_due().await.expect("looks"), []);
    core.session_pin(session.id, false).expect("unpins");
    assert_eq!(core.tasks_put_away_due().await.expect("looks").len(), 1);
    db.execute(
        "UPDATE tasks SET done_at = done_at - 2 * 86400 WHERE done_at IS NOT NULL",
        [],
    )
    .expect("backdates");

    // Put away, its session pinned after the clean-up listed it keeps it from the clean-up,
    // which lists again first, and from the removal by days.
    let listed = core.cleanup_items(CleanupKind::PutAway).await;
    let keys: Vec<String> = listed
        .expect("lists")
        .into_iter()
        .map(|item| item.key)
        .collect();
    assert_eq!(keys.len(), 1);
    core.session_pin(session.id, true).expect("pins");
    let cleaned = core
        .cleanup_clean(CleanupKind::PutAway, Some(&keys), None)
        .await
        .expect("cleans");
    assert_eq!(cleaned.deleted, Vec::<String>::new());
    let listed = core.cleanup_items(CleanupKind::PutAway).await;
    assert_eq!(listed.expect("lists"), []);
    assert_eq!(core.tasks_removed_due().await.expect("looks"), []);
    assert_eq!(core.tasks("demo", false).expect("lists").len(), 1);

    core.session_pin(session.id, false).expect("unpins");
    let listed = core.cleanup_items(CleanupKind::PutAway).await;
    assert_eq!(listed.expect("lists").len(), 1);
    assert_eq!(core.tasks_removed_due().await.expect("looks").len(), 1);
}

#[tokio::test]
async fn a_pin_kept_while_closed_or_put_away_keeps_nothing() {
    let fx = fixture();
    let core = core_with_tasks(&fx).await;
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("makes");
    core.session_close(session.id, false).expect("closes");
    core.task_done("demo", "two", false, &hooks::discard)
        .await
        .expect("puts away");
    // As if each were pinned before pins kept anything: a closed session and a task put away
    // keep their pins, and cannot be unpinned until they come back.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute_batch("UPDATE sessions SET pinned = 1; UPDATE tasks SET pinned = 1;")
        .expect("pins");

    core.session_delete(session.id).expect("deletes");
    core.task_remove("demo", "two", FORCED, &hooks::discard)
        .await
        .expect("removes");
}
