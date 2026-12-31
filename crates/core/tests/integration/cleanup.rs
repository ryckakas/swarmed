//! Cleaning up tasks put away, what removed tasks left, and the snapshots, against real git
//! repositories; and the devices of tasks that are gone, against the stand-in `xcrun simctl`.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use swarmed_core::agent::AgentEvent;
use swarmed_core::{
    CleanupItem, CleanupKind, CleanupRun, Core, DevicePlatform, Error, NewTaskOptions,
    RemoveOptions, SessionOptions, Settings, Task, hooks,
};

use crate::common::{self, core_with_project, fixture, git, until_left, write_config};

async fn new_task(core: &Core, name: &str) -> Task {
    core.task_new("demo", name, NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup")
}

/// Removes a task and keeps its branch, as the command line does unless told otherwise.
async fn remove(core: &Core, name: &str) {
    let options = RemoveOptions {
        force: true,
        delete_branch: false,
    };
    core.task_remove("demo", name, options, &hooks::discard)
        .await
        .expect("test setup");
}

fn commit(worktree: &Path, file: &str) {
    std::fs::write(worktree.join(file), file).expect("test setup");
    git(worktree, &["add", "."]);
    git(worktree, &["commit", "--quiet", "-m", file]);
}

/// Whether the repository has the local branch.
fn has_branch(repo: &Path, branch: &str) -> bool {
    std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["show-ref", "--verify", "--quiet"])
        .arg(format!("refs/heads/{branch}"))
        .status()
        .expect("runs git")
        .success()
}

fn names(items: &[CleanupItem]) -> Vec<&str> {
    items.iter().map(|item| item.name.as_str()).collect()
}

fn key_of(items: &[CleanupItem], name: &str) -> String {
    let item = items.iter().find(|item| item.name == name);
    item.expect("listed").key.clone()
}

#[tokio::test]
async fn removed_worktrees_not_deleted_yet_are_listed_with_their_size_and_deleted() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let left = fx
        .paths
        .worktrees_root
        .join("demo/.removed/one-7-1700000000000000000");
    // A folder its own tool left without write permission, as Go's module cache is.
    let locked = left.join("pkg/mod");
    std::fs::create_dir_all(&locked).expect("test setup");
    std::fs::write(locked.join("module.go"), vec![b'x'; 50_000]).expect("test setup");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).expect("test setup");

    let listed = core
        .cleanup_items(CleanupKind::Removed)
        .await
        .expect("lists");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].task.as_deref(), Some("one"));
    assert_eq!(listed[0].since, Some(1_700_000_000));
    assert!(
        listed[0].bytes.is_some_and(|bytes| bytes >= 50_000),
        "{listed:?}"
    );
    assert!(core.usage().await.expect("measures").removed_bytes > 0);

    let cleaned = core
        .cleanup_clean(CleanupKind::Removed, None, None)
        .await
        .expect("cleans");
    assert_eq!(cleaned.deleted, [listed[0].key.clone()]);
    assert_eq!(cleaned.kept, []);
    assert!(!left.exists());
    assert_eq!(core.usage().await.expect("measures").removed_bytes, 0);
}

#[tokio::test]
async fn only_branches_swarmed_made_for_removed_tasks_are_listed_and_work_goes_only_when_named() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let done = new_task(&core, "done").await;
    remove(&core, "done").await;
    // Work on no other branch and no remote.
    let work = new_task(&core, "work").await;
    commit(&work.worktree_path, "work.txt");
    remove(&core, "work").await;
    // A branch that was there, which a task checked out as it was.
    git(&fx.repo, &["branch", "theirs"]);
    let existing = NewTaskOptions {
        existing_branch: Some("theirs"),
        ..NewTaskOptions::default()
    };
    core.task_new("demo", "on-theirs", existing, &hooks::discard)
        .await
        .expect("test setup");
    remove(&core, "on-theirs").await;
    // A removed task's branch the user has checked out since, in the repository's checkout.
    let mine = new_task(&core, "mine").await;
    remove(&core, "mine").await;
    git(&fx.repo, &["checkout", "--quiet", &mine.branch]);
    let current = new_task(&core, "current").await;

    let listed = core
        .cleanup_items(CleanupKind::Branches)
        .await
        .expect("lists");
    let mut listed_names = names(&listed);
    listed_names.sort_unstable();
    let mut expected = [done.branch.as_str(), work.branch.as_str()];
    expected.sort_unstable();
    assert_eq!(listed_names, expected);
    let of = |branch: &str| {
        listed
            .iter()
            .find(|item| item.name == branch)
            .expect("listed")
    };
    assert!(!of(&done.branch).at_risk);
    assert_eq!(of(&done.branch).task.as_deref(), Some("done"));
    assert!(of(&work.branch).at_risk);
    assert!(of(&work.branch).reason.contains("1 commit"), "{listed:?}");

    // Asked for everything, what would lose work stays.
    let cleaned = core
        .cleanup_clean(CleanupKind::Branches, None, None)
        .await
        .expect("cleans");
    assert_eq!(cleaned.deleted, [key_of(&listed, &done.branch)]);
    assert!(!has_branch(&fx.repo, &done.branch));
    assert!(has_branch(&fx.repo, &work.branch));
    // Named on its own, it goes.
    let named = [key_of(&listed, &work.branch)];
    let cleaned = core
        .cleanup_clean(CleanupKind::Branches, Some(&named), None)
        .await
        .expect("cleans");
    assert_eq!(cleaned.deleted, named);
    assert!(!has_branch(&fx.repo, &work.branch));
    // What Swarmed did not make, what the checkout is on, and what a current task uses stay.
    for branch in ["theirs", mine.branch.as_str(), current.branch.as_str()] {
        assert!(has_branch(&fx.repo, branch), "{branch}");
    }
}

#[tokio::test]
async fn a_branch_git_refuses_to_delete_is_said_and_the_others_still_go() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let stuck = new_task(&core, "stuck").await;
    remove(&core, "stuck").await;
    let free = new_task(&core, "free").await;
    remove(&core, "free").await;
    // As a git that crashed mid-update leaves it: the branch cannot be locked to delete.
    let lock = fx
        .repo
        .join(".git/refs/heads")
        .join(format!("{}.lock", stuck.branch));
    std::fs::write(&lock, "").expect("test setup");

    let cleaned = core
        .cleanup_clean(CleanupKind::Branches, None, None)
        .await
        .expect("cleans what it can");
    assert_eq!(cleaned.deleted.len(), 1, "{cleaned:?}");
    assert!(cleaned.deleted[0].ends_with(&free.branch));
    assert_eq!(cleaned.kept.len(), 1, "{cleaned:?}");
    assert_eq!(cleaned.kept[0].name, stuck.branch);
    assert!(
        cleaned.kept[0]
            .reason
            .starts_with("git would not delete it"),
        "{cleaned:?}"
    );
    assert!(has_branch(&fx.repo, &stuck.branch));
    assert!(!has_branch(&fx.repo, &free.branch));
}

#[tokio::test]
async fn a_branch_on_a_remote_keeps_its_remote_copy() {
    let fx = fixture();
    let remote = fx.repo.with_file_name("remote.git");
    git(
        fx.repo.parent().expect("has one"),
        &["init", "--quiet", "--bare", "remote.git"],
    );
    git(
        &fx.repo,
        &["remote", "add", "origin", &remote.to_string_lossy()],
    );
    git(&fx.repo, &["push", "--quiet", "origin", "main"]);
    let core = core_with_project(&fx).await;
    let shared = new_task(&core, "shared").await;
    commit(&shared.worktree_path, "shared.txt");
    git(
        &shared.worktree_path,
        &["push", "--quiet", "-u", "origin", &shared.branch],
    );
    remove(&core, "shared").await;

    let listed = core
        .cleanup_items(CleanupKind::Branches)
        .await
        .expect("lists");
    assert_eq!(names(&listed), [shared.branch.as_str()]);
    // Its commits are on the remote, so it loses nothing.
    assert!(!listed[0].at_risk, "{listed:?}");
    core.cleanup_clean(CleanupKind::Branches, None, None)
        .await
        .expect("cleans");
    assert!(!has_branch(&fx.repo, &shared.branch));
    assert!(has_branch(&remote, &shared.branch));
}

#[tokio::test]
async fn stale_worktrees_are_what_no_task_owns_and_work_in_one_goes_only_when_named() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let current = new_task(&core, "current").await;
    let area = fx.paths.worktrees_root.join("demo");
    // A folder a removal that went wrong left, with nothing of git's in it.
    let leftover = area.join("leftover");
    std::fs::create_dir_all(&leftover).expect("test setup");
    std::fs::write(leftover.join("build.log"), "x").expect("test setup");
    // A worktree made by hand, with a change never committed.
    let by_hand = area.join("by-hand");
    git(
        &fx.repo,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "by-hand",
            &by_hand.to_string_lossy(),
        ],
    );
    std::fs::write(by_hand.join("draft.txt"), "x").expect("test setup");
    // A repository of its own: anybody's clone, never listed.
    let clone = area.join("clone");
    std::fs::create_dir_all(&clone).expect("test setup");
    git(&clone, &["init", "--quiet"]);
    // A worktree elsewhere whose folder is gone, which git still keeps a record of.
    let gone = fx.repo.with_file_name("gone");
    git(
        &fx.repo,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "gone",
            &gone.to_string_lossy(),
        ],
    );
    std::fs::remove_dir_all(&gone).expect("test setup");

    let listed = core.cleanup_items(CleanupKind::Stale).await.expect("lists");
    let mut listed_names = names(&listed);
    listed_names.sort_unstable();
    let as_listed = |path: &Path| path.to_string_lossy().into_owned();
    let mut expected = [as_listed(&by_hand), as_listed(&gone), as_listed(&leftover)];
    expected.sort_unstable();
    assert_eq!(listed_names, expected);
    let of = |path: &Path| {
        let name = as_listed(path);
        listed
            .iter()
            .find(|item| item.name == name)
            .expect("listed")
            .clone()
    };
    assert!(of(&by_hand).at_risk, "{listed:?}");
    assert!(of(&by_hand).reason.contains("never committed"));
    assert!(!of(&leftover).at_risk);
    assert!(of(&leftover).bytes.is_some());
    assert!(!of(&gone).at_risk);

    let cleaned = core
        .cleanup_clean(CleanupKind::Stale, None, None)
        .await
        .expect("cleans");
    assert_eq!(cleaned.deleted.len(), 2, "{cleaned:?}");
    assert!(!leftover.exists());
    assert!(by_hand.exists());
    assert!(clone.exists() && current.worktree_path.exists());
    let records = worktrees(&fx.repo);
    assert!(!records.contains("/gone"), "{records}");
    // Forgetting the record kept the branch.
    assert!(has_branch(&fx.repo, "gone"));

    let named = [of(&by_hand).key];
    let cleaned = core
        .cleanup_clean(CleanupKind::Stale, Some(&named), None)
        .await
        .expect("cleans");
    assert_eq!(cleaned.deleted, named);
    assert!(!by_hand.exists());
    let records = worktrees(&fx.repo);
    assert!(!records.contains("by-hand"), "{records}");
    assert!(records.contains(&current.worktree_path.to_string_lossy().into_owned()));
}

#[tokio::test]
async fn a_record_whose_folder_is_there_again_is_not_listed_and_the_folder_stays() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    // A worktree made by hand, deleted, and its place then used for something else. Git still
    // calls the record prunable: it only looks for the `.git` file in it.
    let reused = fx.repo.with_file_name("reused");
    let place = reused.to_string_lossy().into_owned();
    git(
        &fx.repo,
        &["worktree", "add", "--quiet", "-b", "reused", &place],
    );
    std::fs::remove_dir_all(&reused).expect("test setup");
    std::fs::create_dir_all(&reused).expect("test setup");
    std::fs::write(reused.join("thesis.txt"), "years of work").expect("test setup");
    assert!(worktrees(&fx.repo).contains("prunable"), "git's own view");

    let listed = core.cleanup_items(CleanupKind::Stale).await.expect("lists");
    assert!(listed.is_empty(), "{listed:?}");
    // Named by the key it would have, as a list read before the folder came back names it.
    let named = [place];
    let cleaned = core
        .cleanup_clean(CleanupKind::Stale, Some(&named), None)
        .await
        .expect("cleans");
    assert!(cleaned.deleted.is_empty(), "{cleaned:?}");
    assert_eq!(cleaned.kept.len(), 1, "{cleaned:?}");
    assert!(reused.join("thesis.txt").exists());
}

#[tokio::test]
async fn a_repository_that_is_away_lists_no_branches_and_stops_no_other_kind() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let done = new_task(&core, "done").await;
    remove(&core, "done").await;
    let removed = fx.paths.worktrees_root.join("demo/.removed");
    let left = removed.join("one-7-1700000000000000000");
    std::fs::create_dir_all(&left).expect("test setup");
    // The folder of the task just removed is there until the process that deletes it is done.
    until_left(&removed, 1).await;
    let listed = core.cleanup().await.expect("lists");
    assert_eq!(names(&listed.branches), [done.branch.as_str()]);

    // The repository is moved, or on a disk that is not there now.
    std::fs::rename(&fx.repo, fx.repo.with_file_name("moved")).expect("test setup");
    let listed = core.cleanup().await.expect("still lists");
    assert!(listed.branches.is_empty(), "{listed:?}");
    assert_eq!(names(&listed.removed), [left.to_string_lossy()]);
}

/// What `git worktree list` says of the repository.
fn worktrees(repo: &Path) -> String {
    let listed = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .expect("runs git");
    String::from_utf8_lossy(&listed.stdout).into_owned()
}

#[tokio::test]
async fn a_snapshot_being_taken_is_kept_and_one_cut_short_goes() {
    let fx = fixture();
    std::fs::write(fx.repo.join(".gitignore"), "*.cache\n").expect("test setup");
    git(&fx.repo, &["add", "."]);
    git(&fx.repo, &["commit", "--quiet", "-m", "ignore caches"]);
    write_config(&fx, "[hooks]\nsetup = \"echo built > deps.cache\"\n");
    let core = core_with_project(&fx).await;
    // Set up well, the first task is kept as the snapshot of tasks without an environment.
    new_task(&core, "one").await;
    let snapshots = fx.paths.data_dir.join("snapshots/demo");
    // A taking of another environment's that was cut short.
    let cut_short = snapshots.join("_new.staging/files");
    std::fs::create_dir_all(&cut_short).expect("test setup");
    std::fs::write(cut_short.join("deps.cache"), "half").expect("test setup");

    let listed = core
        .cleanup_items(CleanupKind::Snapshots)
        .await
        .expect("lists");
    assert_eq!(names(&listed), ["tasks without an environment", "staging"]);
    assert_eq!(listed[0].task.as_deref(), Some("one"));
    assert!(
        listed[0].since.is_some() && listed[0].bytes.is_some(),
        "{listed:?}"
    );
    assert!(listed[1].reason.contains("cut short"));

    // Another snapshot of tasks without an environment is being taken meanwhile.
    let lock = std::fs::File::open(snapshots.join("_lock._default")).expect("there");
    lock.try_lock().expect("free");
    let cleaned = core
        .cleanup_clean(CleanupKind::Snapshots, None, None)
        .await
        .expect("cleans");
    assert_eq!(cleaned.deleted, [listed[1].key.clone()]);
    assert_eq!(cleaned.kept.len(), 1, "{cleaned:?}");
    assert!(
        cleaned.kept[0].reason.contains("being taken"),
        "{cleaned:?}"
    );
    assert!(!snapshots.join("_new.staging").exists());
    assert_eq!(core.snapshots("demo").await.expect("reads").len(), 1);

    lock.unlock().expect("unlocks");
    let cleaned = core
        .cleanup_clean(CleanupKind::Snapshots, None, None)
        .await
        .expect("cleans");
    assert_eq!(cleaned.deleted, [listed[0].key.clone()]);
    assert_eq!(core.snapshots("demo").await.expect("reads"), []);
}

#[tokio::test]
async fn checkpoints_of_tasks_that_are_gone_are_listed_and_a_current_tasks_never() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let current = new_task(&core, "current").await;
    let gone = new_task(&core, "gone").await;
    remove(&core, "gone").await;
    // As a removal cut short, or one by a Swarmed that knew nothing of checkpoints, leaves them.
    for task in [&current, &gone] {
        let store = fx.paths.checkpoints(task.id).join("objects");
        std::fs::create_dir_all(&store).expect("test setup");
        std::fs::write(store.join("object"), "tree").expect("test setup");
    }
    let unknown = fx.paths.checkpoints(9_999);
    std::fs::create_dir_all(&unknown).expect("test setup");

    let listed = core
        .cleanup_items(CleanupKind::Checkpoints)
        .await
        .expect("lists");
    let mut tasks: Vec<Option<&str>> = listed.iter().map(|item| item.task.as_deref()).collect();
    tasks.sort_unstable();
    assert_eq!(tasks, [None, Some("gone")]);
    assert!(listed.iter().all(|item| !item.at_risk));

    let cleaned = core
        .cleanup_clean(CleanupKind::Checkpoints, None, None)
        .await
        .expect("cleans");
    assert_eq!(cleaned.deleted.len(), 2);
    assert!(!fx.paths.checkpoints(gone.id).exists());
    assert!(!unknown.exists());
    assert!(fx.paths.checkpoints(current.id).exists());
}

async fn put_away(core: &Core, name: &str) {
    core.task_done("demo", name, false, &hooks::discard)
        .await
        .expect("test setup");
}

#[tokio::test]
async fn tasks_put_away_are_removed_with_their_branch_and_work_goes_only_when_named() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let current = new_task(&core, "current").await;
    let done = new_task(&core, "done").await;
    let committed = new_task(&core, "committed").await;
    commit(&committed.worktree_path, "work.txt");
    let changed = new_task(&core, "changed").await;
    std::fs::write(changed.worktree_path.join("draft.txt"), "draft").expect("test setup");
    for name in ["done", "committed", "changed"] {
        put_away(&core, name).await;
    }

    let usage = core.usage().await.expect("measures");
    let mut shown: Vec<(&str, bool)> = usage
        .worktrees
        .iter()
        .map(|worktree| (worktree.task.as_str(), worktree.put_away))
        .collect();
    shown.sort_unstable();
    let expected = [
        ("changed", true),
        ("committed", true),
        ("current", false),
        ("done", true),
    ];
    assert_eq!(shown, expected);

    let listed = core
        .cleanup_items(CleanupKind::PutAway)
        .await
        .expect("lists");
    let mut tasks: Vec<&str> = listed
        .iter()
        .filter_map(|item| item.task.as_deref())
        .collect();
    tasks.sort_unstable();
    assert_eq!(tasks, ["changed", "committed", "done"]);
    let of = |task: &str| {
        let item = listed
            .iter()
            .find(|item| item.task.as_deref() == Some(task));
        item.expect("listed").clone()
    };
    assert!(!of("done").at_risk);
    assert_eq!(of("done").reason, "you put it away");
    assert!(of("done").since.is_some() && of("done").bytes.is_some());
    assert!(of("changed").at_risk);
    assert!(
        of("changed").reason.contains("never committed"),
        "{listed:?}"
    );
    // Its branch stays, so nothing is lost: only said.
    assert!(!of("committed").at_risk);
    assert!(of("committed").reason.contains("its branch"), "{listed:?}");

    // Asked for everything, what would lose work stays.
    let cleaned = core
        .cleanup_clean(CleanupKind::PutAway, None, None)
        .await
        .expect("cleans");
    let mut deleted = cleaned.deleted.clone();
    deleted.sort_unstable();
    assert_eq!(deleted, ["demo:committed", "demo:done"]);
    assert!(!done.worktree_path.exists());
    assert!(!has_branch(&fx.repo, &done.branch));
    assert!(has_branch(&fx.repo, &committed.branch));
    let said = cleaned
        .notes
        .iter()
        .any(|note| note.starts_with("demo / committed: ") && note.contains(&committed.branch));
    assert!(said, "{cleaned:?}");
    assert!(changed.worktree_path.exists());
    // Named on its own, it goes.
    let named = ["demo:changed".to_string()];
    let cleaned = core
        .cleanup_clean(CleanupKind::PutAway, Some(&named), Some(&named))
        .await
        .expect("cleans");
    assert_eq!(cleaned.deleted, named);
    assert!(!changed.worktree_path.exists());

    // A task not put away is never listed, and stays.
    let listed = core
        .cleanup_items(CleanupKind::PutAway)
        .await
        .expect("lists");
    assert_eq!(listed, []);
    assert!(current.worktree_path.exists());
    let left = core.tasks("demo", false).expect("lists");
    let left: Vec<&str> = left.iter().map(|task| task.name.as_str()).collect();
    assert_eq!(left, ["current"]);
}

/// Waits until something is at `path`.
async fn until_there(path: &Path) {
    while !path.exists() {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn a_task_put_away_brought_back_while_others_go_is_kept() {
    let fx = fixture();
    // The first removal's teardown says it began, then takes a while.
    let begun = fx.paths.data_dir.join("tearing-down");
    let teardown = format!("touch '{}' && sleep 1", begun.display());
    write_config(&fx, &format!("[hooks]\nteardown = {teardown:?}\n"));
    let core = core_with_project(&fx).await;
    for name in ["first", "back"] {
        new_task(&core, name).await;
        put_away(&core, name).await;
    }

    // Brought back while the first one is torn down, after both were listed.
    let bring_back = async {
        until_there(&begun).await;
        core.task_undone("demo", "back").expect("brings back");
    };
    let cleaning = core.cleanup_clean(CleanupKind::PutAway, None, None);
    let (cleaned, ()) = tokio::join!(cleaning, bring_back);
    let cleaned = cleaned.expect("cleans");
    assert_eq!(cleaned.deleted, ["demo:first"]);
    assert_eq!(cleaned.kept.len(), 1, "{cleaned:?}");
    assert_eq!(cleaned.kept[0].key, "demo:back");
    assert!(
        cleaned.kept[0].reason.contains("brought back"),
        "{cleaned:?}"
    );
    let left = core.tasks("demo", false).expect("lists");
    let left: Vec<&str> = left.iter().map(|task| task.name.as_str()).collect();
    assert_eq!(left, ["back"]);
}

#[tokio::test]
async fn a_clean_up_says_how_it_goes_and_no_other_begins_until_it_ends() {
    let fx = fixture();
    // Each removal's teardown says it began, then takes a while.
    let begun = fx.paths.data_dir.join("tearing-down");
    let teardown = format!("touch '{}' && sleep 1", begun.display());
    write_config(&fx, &format!("[hooks]\nteardown = {teardown:?}\n"));
    let core = core_with_project(&fx).await;
    for name in ["one", "two"] {
        new_task(&core, name).await;
        put_away(&core, name).await;
    }
    assert_eq!(core.cleanup_run(), None);
    let mut bus = core.subscribe();

    // While the first removal is torn down, the run says so, and refuses a second.
    let meanwhile = async {
        until_there(&begun).await;
        let run = core.cleanup_run().expect("under way");
        assert_eq!(
            (run.kind, run.total, run.ended),
            (CleanupKind::PutAway, 2, false)
        );
        assert!(run.current.is_some(), "{run:?}");
        let refused = core.cleanup_clean(CleanupKind::Branches, None, None).await;
        assert!(matches!(refused, Err(Error::CleanupRunning)), "{refused:?}");
    };
    let cleaning = core.cleanup_clean(CleanupKind::PutAway, None, None);
    let (cleaned, ()) = tokio::join!(cleaning, meanwhile);
    let cleaned = cleaned.expect("cleans");
    assert_eq!(cleaned.deleted.len(), 2, "{cleaned:?}");

    // How it ended stays, for a window that opens after it.
    let run = core.cleanup_run().expect("kept");
    assert_eq!((run.total, run.finished, run.ended), (2, 2, true));
    assert_eq!(
        (&run.cleaned, &run.failed, &run.current),
        (&cleaned, &None, &None)
    );
    // Heard as it went: begun, then each removal named before it and counted after it, then
    // ended, every one on session id 0.
    let heard: Vec<CleanupRun> = std::iter::from_fn(|| bus.try_recv().ok())
        .filter(|heard| heard.session_id == 0)
        .filter_map(|heard| match heard.event {
            AgentEvent::Cleanup { run } => Some(run),
            _ => None,
        })
        .collect();
    let steps: Vec<(usize, bool, bool)> = heard
        .iter()
        .map(|run| (run.finished, run.current.is_some(), run.ended))
        .collect();
    let expected = [
        (0, false, false),
        (0, false, false),
        (0, true, false),
        (1, false, false),
        (1, true, false),
        (2, false, false),
        (2, false, true),
    ];
    assert_eq!(steps, expected);
    assert_eq!(heard.last(), Some(&run));
    // Once it has ended, another begins.
    core.cleanup_clean(CleanupKind::Branches, None, None)
        .await
        .expect("begins");
}

#[tokio::test]
async fn a_clean_up_cut_short_ends_saying_so_and_lets_the_next_begin() {
    let fx = fixture();
    let begun = fx.paths.data_dir.join("tearing-down");
    let teardown = format!("touch '{}' && sleep 1", begun.display());
    write_config(&fx, &format!("[hooks]\nteardown = {teardown:?}\n"));
    let core = core_with_project(&fx).await;
    new_task(&core, "one").await;
    put_away(&core, "one").await;

    // What awaited it gives up while the removal is torn down.
    tokio::select! {
        cleaned = core.cleanup_clean(CleanupKind::PutAway, None, None) => {
            panic!("not cut short: {cleaned:?}");
        }
        () = until_there(&begun) => {}
    }
    let run = core.cleanup_run().expect("kept");
    assert!(run.ended, "{run:?}");
    assert_eq!(run.failed.as_deref(), Some("what ran it was cut short"));
    core.cleanup_clean(CleanupKind::Branches, None, None)
        .await
        .expect("begins");
}

#[tokio::test]
async fn a_folder_that_is_not_there_counts_nothing_and_its_item_is_measured() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let gone = new_task(&core, "gone").await;
    put_away(&core, "gone").await;
    // Its worktree deleted by hand, and it never had a browser or checkpoints.
    std::fs::remove_dir_all(&gone.worktree_path).expect("test setup");

    let listed = core
        .cleanup_items(CleanupKind::PutAway)
        .await
        .expect("lists");
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!((listed[0].bytes, listed[0].unmeasured), (Some(0), false));
    // A branch is not on disk: it has no size, and is not said to be unmeasured.
    let branches = core
        .cleanup_items(CleanupKind::Branches)
        .await
        .expect("lists");
    assert!(
        branches
            .iter()
            .all(|item| item.bytes.is_none() && !item.unmeasured)
    );
}

#[tokio::test]
async fn a_task_put_away_that_work_goes_on_in_is_not_listed_nor_removed() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let busy = new_task(&core, "busy").await;
    let session = core
        .session_new("demo", "busy", &SessionOptions::default())
        .expect("test setup");
    put_away(&core, "busy").await;
    // Its session goes on by itself when a usage limit resets, in an hour.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute(
        "UPDATE sessions SET continue_at = CAST(strftime('%s', 'now') AS INTEGER) + 3600 \
         WHERE id = ?1",
        [session.id],
    )
    .expect("waits for a reset");

    let listed = core
        .cleanup_items(CleanupKind::PutAway)
        .await
        .expect("lists");
    assert_eq!(listed, []);
    // Named all the same, as an old list or the command line could, it stays.
    let named = ["demo:busy".to_string()];
    let cleaned = core
        .cleanup_clean(CleanupKind::PutAway, Some(&named), None)
        .await
        .expect("cleans");
    assert_eq!(cleaned.deleted, Vec::<String>::new());
    assert_eq!(cleaned.kept.len(), 1, "{cleaned:?}");
    assert_eq!(cleaned.kept[0].key, "demo:busy");
    assert!(busy.worktree_path.exists());
}

/// A folder of stand-ins for `xcrun` and `open`, beside the fixture's data, as the device tests
/// have them (`fixtures/fake_xcrun.py`), for `core` to find them in.
fn stand_ins(fx: &common::Fixture, core: &mut Core) -> PathBuf {
    let tools = fx.paths.data_dir.with_file_name("tools");
    std::fs::create_dir_all(&tools).expect("test setup");
    let xcrun = include_str!("../fixtures/fake_xcrun.py");
    common::executable(&tools.join("xcrun"), xcrun);
    let open = include_str!("../fixtures/fake_open.py");
    common::executable(&tools.join("open"), open);
    core.set_tool_dirs(vec![tools.clone()]);
    tools
}

/// Runs the stand-in `simctl` with `args`, and says what it printed.
fn simctl(tools: &Path, args: &[&str]) -> String {
    let ran = std::process::Command::new(tools.join("xcrun"))
        .arg("simctl")
        .args(args)
        .output()
        .expect("runs");
    assert!(ran.status.success(), "simctl {args:?}");
    String::from_utf8_lossy(&ran.stdout).trim().to_string()
}

/// Whether the stand-in `simctl` has the simulator `udid`.
fn simulator_there(tools: &Path, udid: &str) -> bool {
    simctl(tools, &["list", "-j", "devices"]).contains(udid)
}

/// What the stand-in `xcrun` was asked, one JSON list a call.
fn xcrun_calls(tools: &Path) -> Vec<serde_json::Value> {
    let calls = std::fs::read_to_string(tools.join("xcrun-calls")).unwrap_or_default();
    let call = |line: &str| serde_json::from_str(line).expect("JSON");
    calls.lines().map(call).collect()
}

/// Where the default device set keeps the data of the simulator `udid`, in the fixture's home,
/// with `bytes` written into it, as a simulator's apps and files are.
fn simulator_data(fx: &common::Fixture, udid: &str, bytes: usize) -> PathBuf {
    let home = fx.paths.claude_config.parent().expect("has a parent");
    let data = home
        .join("Library/Developer/CoreSimulator/Devices")
        .join(udid);
    std::fs::create_dir_all(data.join("data")).expect("test setup");
    std::fs::write(data.join("data/app"), vec![0_u8; bytes]).expect("test setup");
    data
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("has a parent")).expect("test setup");
    std::fs::write(path, text).expect("test setup");
}

#[tokio::test]
async fn devices_of_tasks_that_are_gone_are_listed_with_their_simulator_stopped_and_deleted() {
    let fx = fixture();
    let mut core = core_with_project(&fx).await;
    let tools = stand_ins(&fx, &mut core);
    let current = new_task(&core, "current").await;
    let gone = new_task(&core, "gone").await;
    remove(&core, "gone").await;
    // As a removal cut short, or one by a Swarmed that knew nothing of devices, leaves them: the
    // gone task's simulator, booted and written down as running, and its Android virtual device.
    let made = [
        "create",
        "demo/gone (Swarmed)",
        "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro",
    ];
    let udid = simctl(&tools, &made);
    simctl(&tools, &["bootstatus", &udid, "-b"]);
    let folder = fx.paths.device(gone.id);
    write(&folder.join("ios/udid"), &format!("{udid}\n"));
    let avd = format!("android/avd/swarmed_{}.ini", gone.id);
    write(&folder.join(avd), "avd.ini.encoding=UTF-8\n");
    let running = fx
        .paths
        .data_dir
        .join(format!("run/devices/{}-ios", gone.id));
    write(&running, &format!("{udid}\nready\n"));
    simulator_data(&fx, &udid, 300_000);
    // A current task's devices, and what is left of a task nothing knows of.
    let made = [
        "create",
        "demo/current (Swarmed)",
        "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro",
    ];
    let kept = simctl(&tools, &made);
    write(&fx.paths.device(current.id).join("ios/udid"), &kept);
    let unknown = fx.paths.device(9_999);
    write(&unknown.join("android/emulator.log"), "booted\n");

    let usage = core.usage().await.expect("measures");
    assert!(usage.devices_bytes >= 300_000, "{}", usage.devices_bytes);

    let listed = core
        .cleanup_items(CleanupKind::Devices)
        .await
        .expect("lists");
    let mut tasks: Vec<Option<&str>> = listed.iter().map(|item| item.task.as_deref()).collect();
    tasks.sort_unstable();
    assert_eq!(tasks, [None, Some("gone")]);
    let of_gone = listed
        .iter()
        .find(|item| item.task.as_deref() == Some("gone"));
    let of_gone = of_gone.expect("listed");
    assert_eq!(of_gone.project, "demo");
    assert_eq!(of_gone.name, folder.to_string_lossy());
    let reason = &of_gone.reason;
    assert!(
        reason.contains("iOS Simulator") && reason.contains("Android virtual device"),
        "{reason}"
    );
    assert!(reason.contains(&udid), "{reason}");
    assert!(
        of_gone.bytes.is_some_and(|bytes| bytes >= 300_000),
        "{of_gone:?}"
    );
    assert!(listed.iter().all(|item| !item.at_risk));

    let cleaned = core
        .cleanup_clean(CleanupKind::Devices, None, None)
        .await
        .expect("cleans");
    assert_eq!(cleaned.deleted.len(), 2, "{cleaned:?}");
    assert!(!folder.exists() && !unknown.exists());
    assert!(!running.exists());
    // Shut down first, then deleted, as a removal deletes it.
    let calls = xcrun_calls(&tools);
    let call = |what: &str| {
        let asked = serde_json::json!(["simctl", what, udid]);
        calls.iter().position(|call| *call == asked)
    };
    let (shutdown, delete) = (call("shutdown"), call("delete"));
    assert!(shutdown.is_some() && shutdown < delete, "{calls:?}");
    assert!(!simulator_there(&tools, &udid));
    // A current task's devices are never listed, and stay.
    assert!(fx.paths.device(current.id).exists());
    assert!(simulator_there(&tools, &kept));
    let listed = core
        .cleanup_items(CleanupKind::Devices)
        .await
        .expect("lists");
    assert_eq!(listed, []);
}

#[tokio::test]
async fn a_task_put_away_counts_its_devices_and_goes_with_them() {
    let fx = fixture();
    let mut core = core_with_project(&fx).await;
    let tools = stand_ins(&fx, &mut core);
    let settings = Settings {
        ios_device_type: "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro".to_string(),
        ..Settings::default()
    };
    core.set_settings(&settings).expect("test setup");
    let done = new_task(&core, "done").await;
    let state = core
        .device_open(done.id, DevicePlatform::Ios)
        .await
        .expect("opens");
    let udid = state.id.expect("made");
    simulator_data(&fx, &udid, 300_000);
    put_away(&core, "done").await;

    let listed = core
        .cleanup_items(CleanupKind::PutAway)
        .await
        .expect("lists");
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert!(
        listed[0].bytes.is_some_and(|bytes| bytes >= 300_000),
        "its simulator's data counts in its size: {listed:?}"
    );

    let cleaned = core
        .cleanup_clean(CleanupKind::PutAway, None, None)
        .await
        .expect("cleans");
    assert_eq!(cleaned.deleted, ["demo:done"], "{cleaned:?}");
    assert!(!fx.paths.device(done.id).exists());
    let asked = serde_json::json!(["simctl", "delete", udid]);
    assert!(xcrun_calls(&tools).contains(&asked));
    assert!(!simulator_there(&tools, &udid));
    let listed = core
        .cleanup_items(CleanupKind::Devices)
        .await
        .expect("lists");
    assert_eq!(listed, []);
}
