//! Going to a repository, task or session by what it is called: names and titles, the branches
//! a worktree was on, pull request and issue numbers, with put-away tasks and closed sessions
//! marked and after the open ones, and removed tasks and the home of the chats left out.

use std::sync::Arc;

use swarmed_core::agent::FakeBackend;
use swarmed_core::{
    CHATS, Core, Error, Found, FoundKind, NewTaskOptions, RemoveOptions, SessionOptions, hooks,
};

use crate::common::{self, core_with_project, fixture, git};

/// A `gh` that shows the pull request in `view.json` beside it for any branch, and no checks
/// a rule requires.
const GH: &str = r#"#!/bin/sh
here="$(dirname "$0")"
case "$*" in
  "pr view "*) cat "$here/view.json" ;;
  "pr checks "*) echo "[]" ;;
  *) echo "unexpected: $*" >&2; exit 2 ;;
esac
"#;

/// Pull request #412 of `branch`, as `gh` prints it.
fn printed(branch: &str) -> String {
    format!(
        r#"{{"number": 412, "title": "Fix the login redirect",
            "url": "https://github.com/o/r/pull/412", "state": "OPEN", "isDraft": false,
            "reviewDecision": "", "mergeable": "MERGEABLE", "headRefName": "{branch}",
            "headRefOid": "abc", "updatedAt": "2026-12-01T10:00:00Z", "statusCheckRollup": []}}"#
    )
}

async fn core_with_task(fx: &common::Fixture, name: &str) -> Core {
    let core = core_with_project(fx).await;
    task(&core, name, NewTaskOptions::default()).await;
    core
}

async fn task(core: &Core, name: &str, options: NewTaskOptions<'_>) -> swarmed_core::Task {
    task_in(core, "demo", name, options).await
}

async fn task_in(
    core: &Core,
    project: &str,
    name: &str,
    options: NewTaskOptions<'_>,
) -> swarmed_core::Task {
    core.task_new(project, name, options, &hooks::discard)
        .await
        .expect("test setup")
}

/// A second repository beside the fixture's, called `name`, added after it.
async fn second_repository(fx: &common::Fixture, core: &Core, name: &str) {
    let path = fx.repo.with_file_name(name);
    std::fs::create_dir(&path).expect("test setup");
    git(&path, &["init", "--quiet", "-b", "main"]);
    std::fs::write(path.join("README.md"), "second\n").expect("test setup");
    git(&path, &["add", "."]);
    git(&path, &["commit", "--quiet", "-m", "init"]);
    core.project_add(&path, None).await.expect("test setup");
}

/// A session of `task` called `title`.
fn started_session(core: &Core, task: &str, title: &str) -> i64 {
    let options = SessionOptions {
        title: Some(title.to_string()),
        ..SessionOptions::default()
    };
    core.session_new("demo", task, &options)
        .expect("test setup")
        .id
}

/// What `words` find, as kind and title, in order.
fn titles(core: &Core, words: &str) -> Vec<(FoundKind, String)> {
    let found = core.find(words).expect("finds");
    found.into_iter().map(|f| (f.kind, f.title)).collect()
}

fn one(core: &Core, words: &str) -> Found {
    let mut found = core.find(words).expect("finds");
    assert_eq!(found.len(), 1, "{words}: {found:?}");
    found.remove(0)
}

/// The task `fix-login` started for issue 14, with pull request #412 kept, and its worktree
/// seen on the branch `other` as well as its own; a core that asks the stand-in `gh`.
async fn scene(fx: &common::Fixture) -> (Core, String) {
    let tools = fx.paths.data_dir.join("tools");
    std::fs::create_dir_all(&tools).expect("test setup");
    common::executable(&tools.join("gh"), GH);
    let backend = Arc::new(FakeBackend::default());
    let mut core = Core::with_backend(fx.paths.clone(), backend).expect("test setup");
    core.set_tool_dirs(vec![tools.clone()]);
    core.project_add(&fx.repo, None).await.expect("test setup");
    let options = NewTaskOptions {
        issue: Some(14),
        ..NewTaskOptions::default()
    };
    let made = task(&core, "fix-login", options).await;
    std::fs::write(tools.join("view.json"), printed(&made.branch)).expect("test setup");
    let pull = core.task_pull("demo", "fix-login").await.expect("reads");
    assert_eq!(pull.map(|pull| pull.number), Some(412));
    git(&made.worktree_path, &["checkout", "--quiet", "-b", "other"]);
    core.task_unpublished("demo", "fix-login")
        .await
        .expect("reads");
    git(&made.worktree_path, &["checkout", "--quiet", &made.branch]);
    (core, made.branch)
}

#[tokio::test]
async fn a_task_is_found_by_its_name_branches_pull_request_and_issue() {
    let fx = fixture();
    let (core, own) = scene(&fx).await;
    let expected = Found {
        kind: FoundKind::Task,
        project: "demo".to_string(),
        chats: false,
        task: Some("fix-login".to_string()),
        session_id: None,
        title: "fix-login".to_string(),
        branch: Some(own.clone()),
        pull: Some(412),
        pull_title: Some("Fix the login redirect".to_string()),
        issue: Some(14),
        put_away: false,
        closed: false,
    };
    assert_eq!(one(&core, "FIX-login"), expected);
    // Its own branch, and one its worktree was on, which is the branch it is shown with.
    assert_eq!(one(&core, &own), expected);
    let seen = one(&core, "other");
    assert_eq!(seen.branch.as_deref(), Some("other"));
    assert_eq!(seen.task.as_deref(), Some("fix-login"));
    // Its pull request's number, with or without its sign, and title.
    assert_eq!(one(&core, "412"), expected);
    assert_eq!(one(&core, "#412"), expected);
    assert_eq!(one(&core, "redirect"), expected);
    // Its issue's number.
    assert_eq!(one(&core, "#14"), expected);
}

#[tokio::test]
async fn a_repository_is_found_by_its_name_and_alone_lists_none_of_its_tasks() {
    let fx = fixture();
    let core = core_with_task(&fx, "one").await;
    started_session(&core, "one", "Draft the release notes");
    assert_eq!(
        one(&core, "DEMO"),
        Found {
            kind: FoundKind::Project,
            project: "demo".to_string(),
            chats: false,
            task: None,
            session_id: None,
            title: "demo".to_string(),
            branch: None,
            pull: None,
            pull_title: None,
            issue: None,
            put_away: false,
            closed: false,
        }
    );
    // With a word of the task's own, its name counts towards the rest.
    assert_eq!(titles(&core, "demo one"), [(FoundKind::Task, "one".into())]);
}

#[tokio::test]
async fn a_session_is_found_by_its_title_with_its_task_and_repository_around_it() {
    let fx = fixture();
    let (core, own) = scene(&fx).await;
    let id = started_session(&core, "fix-login", "Draft the release notes");
    started_session(&core, "fix-login", "Something else");
    let found = one(&core, "release");
    assert_eq!(
        found,
        Found {
            kind: FoundKind::Session,
            project: "demo".to_string(),
            chats: false,
            task: Some("fix-login".to_string()),
            session_id: Some(id),
            title: "Draft the release notes".to_string(),
            branch: Some(own),
            pull: Some(412),
            pull_title: Some("Fix the login redirect".to_string()),
            issue: Some(14),
            put_away: false,
            closed: false,
        }
    );
    // The task's fields and the repository's name count towards every word.
    assert_eq!(one(&core, "release #412 demo").session_id, Some(id));
    let on_other = one(&core, "release other");
    assert_eq!(on_other.branch.as_deref(), Some("other"));
    // But a session needs a word of its own title: the task's name lists the task alone.
    assert_eq!(
        titles(&core, "fix-login"),
        [(FoundKind::Task, "fix-login".into())]
    );
}

#[tokio::test]
async fn every_word_is_needed() {
    let fx = fixture();
    let core = core_with_task(&fx, "fix-login").await;
    started_session(&core, "fix-login", "Draft the release notes");
    assert_eq!(titles(&core, "login billing"), []);
    assert_eq!(titles(&core, "release billing"), []);
    assert_eq!(titles(&core, "demo billing"), []);
}

#[tokio::test]
async fn put_away_tasks_and_closed_sessions_are_marked_and_come_after_open_ones() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    task(&core, "alpha-done", NewTaskOptions::default()).await;
    task(&core, "alpha-open", NewTaskOptions::default()).await;
    let closed = started_session(&core, "alpha-open", "alpha closed");
    let open = started_session(&core, "alpha-open", "alpha open");
    let of_done = started_session(&core, "alpha-done", "alpha of the done one");
    core.session_close(closed, false).expect("closes");
    core.task_done("demo", "alpha-done", false, &hooks::discard)
        .await
        .expect("puts away");

    let found = core.find("alpha").expect("finds");
    let seen: Vec<_> = found
        .iter()
        .map(|f| (f.title.as_str(), f.session_id, f.put_away, f.closed))
        .collect();
    assert_eq!(
        seen,
        [
            ("alpha-open", None, false, false),
            ("alpha open", Some(open), false, false),
            ("alpha-done", None, true, false),
            ("alpha of the done one", Some(of_done), true, false),
            ("alpha closed", Some(closed), false, true),
        ]
    );
}

#[tokio::test]
async fn at_most_fifty_are_found_and_open_ones_are_never_cut_off() {
    let fx = fixture();
    let core = core_with_task(&fx, "one").await;
    for n in 0..51 {
        let id = started_session(&core, "one", &format!("note {n}"));
        core.session_close(id, false).expect("closes");
    }
    // Made last, so the store lists it last: it is first only because it is open.
    let open = started_session(&core, "one", "note open");
    let found = core.find("note").expect("finds");
    assert_eq!(found.len(), 50);
    assert_eq!(found[0].session_id, Some(open));
    assert!(found[1..].iter().all(|found| found.closed), "{found:?}");
}

#[tokio::test]
async fn repositories_come_first_and_tasks_keep_to_their_repositories_order() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    // Listed after `demo`, as it was added after it, though its name comes first.
    second_repository(&fx, &core, "alpha").await;
    // Each repository numbers its own tasks: by those numbers alone, `alpha-two` would come
    // between the two of `demo`.
    let options = NewTaskOptions::default;
    task_in(&core, "demo", "alpha-one", options()).await;
    task_in(&core, "alpha", "alpha-two", options()).await;
    task_in(&core, "demo", "alpha-three", options()).await;
    let found = core.find("alpha").expect("finds");
    let seen: Vec<_> = found
        .iter()
        .map(|f| (f.kind, f.project.as_str(), f.title.as_str()))
        .collect();
    assert_eq!(
        seen,
        [
            (FoundKind::Project, "alpha", "alpha"),
            (FoundKind::Task, "demo", "alpha-one"),
            (FoundKind::Task, "demo", "alpha-three"),
            (FoundKind::Task, "alpha", "alpha-two"),
        ]
    );
}

#[tokio::test]
async fn a_closed_interactive_helper_is_not_found_as_it_cannot_be_reopened() {
    let fx = fixture();
    let core = core_with_task(&fx, "one").await;
    let helper = |title: &str| {
        let options = SessionOptions {
            title: Some(title.to_string()),
            interactive: true,
            ..SessionOptions::default()
        };
        core.session_new("demo", "one", &options)
            .expect("test setup")
            .id
    };
    let open = helper("helper open");
    let closed = helper("helper closed");
    core.session_close(closed, false).expect("closes");
    let refused = core.session_reopen(closed);
    assert!(
        matches!(refused, Err(Error::InteractiveHelper(id)) if id == closed),
        "{refused:?}"
    );
    // A closed session that is no helper is found, to be reopened.
    let plain = started_session(&core, "one", "helper plain");
    core.session_close(plain, false).expect("closes");
    let found = core.find("helper").expect("finds");
    let seen: Vec<_> = found.iter().map(|f| (f.session_id, f.closed)).collect();
    assert_eq!(seen, [(Some(open), false), (Some(plain), true)]);
}

#[tokio::test]
async fn removed_tasks_and_their_sessions_are_not_found() {
    let fx = fixture();
    let core = core_with_task(&fx, "gone").await;
    started_session(&core, "gone", "gone for good");
    core.task_remove("demo", "gone", RemoveOptions::default(), &hooks::discard)
        .await
        .expect("removes");
    assert_eq!(titles(&core, "gone"), []);
}

#[tokio::test]
async fn the_home_of_the_chats_is_no_repository_but_its_chats_are_found() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let options = NewTaskOptions {
        free_name: true,
        ..NewTaskOptions::default()
    };
    core.task_new(CHATS, "what-is-a-monad", options, &hooks::discard)
        .await
        .expect("makes a chat");
    assert_eq!(titles(&core, "chats"), []);
    assert_eq!(titles(&core, CHATS), []);
    let chat = one(&core, "monad");
    assert_eq!(chat.kind, FoundKind::Task);
    assert_eq!(chat.project, CHATS);
    assert!(chat.chats);
    assert_eq!(chat.task.as_deref(), Some("what-is-a-monad"));
    assert_eq!(chat.branch, None);
}

#[tokio::test]
async fn no_words_find_nothing() {
    let fx = fixture();
    let core = core_with_task(&fx, "one").await;
    assert_eq!(titles(&core, ""), []);
    assert_eq!(titles(&core, " \t\n"), []);
}
