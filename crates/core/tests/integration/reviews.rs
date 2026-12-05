//! Reviewing a repository's pull requests, with a stand-in for the user's `gh`: the three
//! lists, one read whole on one head, a review sent in one call on the head read and not at
//! all once it moved, a reply, Viewed marks, what is said without `gh`, and a task for a pull
//! request, from this repository or from a fork, that leaves the repository's configuration
//! as it was.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use swarmed_core::agent::FakeBackend;
use swarmed_core::{
    CHATS, Core, DiffSide, Error, FileViewed, LineComment, NewTaskOptions, PullListKind,
    ReviewSent, ReviewToSend, Verdict, hooks,
};

use crate::common::{self, fixture, git};

/// A `gh` that answers from files beside it and notes every call in `asked`; what it is given
/// on its standard input for `--input -` goes into `input-<k>`, one file a call. A file called
/// `refusal` holds what it says instead, failing; `diff-refusal` the same for `pr diff` alone.
const GH: &str = r#"#!/bin/sh
here="$(dirname "$0")"
echo "$*" >> "$here/asked"
case "$*" in
  *"--input -"*) k=$(ls "$here" | grep -c '^input-'); cat > "$here/input-$k" ;;
esac
if [ -f "$here/refusal" ]; then cat "$here/refusal" >&2; exit 1; fi
case "$*" in
  "pr list "*) cat "$here/list.json" ;;
  "pr view "*" --json headRefOid") cat "$here/head.json" ;;
  "pr view "*" --json id") echo '{"id": "PR_kw1"}' ;;
  "pr view "*" --json headRefName,"*) cat "$here/pull-$3.json" ;;
  "pr view "*) cat "$here/view.json" ;;
  "api graphql "*"markFileAsViewed"*) echo '{"data": {}}' ;;
  "api graphql "*) cat "$here/threads.json" ;;
  "pr diff "*)
    if [ -f "$here/diff-refusal" ]; then cat "$here/diff-refusal" >&2; exit 1; fi
    cat "$here/diff.txt" ;;
  "api --method POST repos/{owner}/{repo}/pulls/12/reviews --input -")
    echo '{"id": 1, "html_url": "https://github.com/o/r/pull/12#pullrequestreview-1"}' ;;
  "api --method POST repos/{owner}/{repo}/pulls/12/comments/"*"/replies --input -")
    echo '{"id": 9}' ;;
  *) echo "unexpected: $*" >&2; exit 2 ;;
esac
"#;

const LIST: &str = r#"[
    {"number": 12, "title": "feat: export", "author": {"login": "ada"},
     "headRefName": "export", "baseRefName": "main", "isDraft": false,
     "reviewDecision": "REVIEW_REQUIRED", "updatedAt": "2026-12-01T10:00:00Z",
     "statusCheckRollup": []},
    {"number": 14, "title": "fix: typo", "author": {"login": "bob"},
     "headRefName": "patch-1", "baseRefName": "main", "isDraft": true,
     "reviewDecision": "", "updatedAt": "2026-12-03T10:00:00Z", "statusCheckRollup": []}
]"#;

const VIEW: &str = r#"{"number": 12, "title": "feat: export", "body": "Adds export.",
    "author": {"login": "ada"}, "url": "https://github.com/o/r/pull/12", "state": "OPEN",
    "isDraft": false, "isCrossRepository": false, "id": "PR_kw1", "headRefName": "export",
    "headRefOid": "abc123", "baseRefName": "main", "reviewDecision": "REVIEW_REQUIRED",
    "commits": [{"oid": "abc123", "messageHeadline": "feat: export",
                 "authors": [{"login": "ada", "name": "Ada"}]}],
    "reviews": [{"author": {"login": "bob"}, "body": "Why?", "state": "COMMENTED",
                 "submittedAt": "2026-12-02T10:00:00Z"}],
    "comments": [{"author": {"login": "ada"}, "body": "Ready.",
                  "createdAt": "2026-12-01T11:00:00Z"}]}"#;

const THREADS: &str = r#"{"data": {"repository": {"pullRequest": {"headRefOid": "abc123",
    "reviewThreads": {"totalCount": 1, "pageInfo": {"hasNextPage": false}, "nodes": [
        {"id": "T1", "path": "src/a.rs", "line": 2, "startLine": null, "originalLine": 2,
         "diffSide": "RIGHT", "isOutdated": false, "isResolved": false, "viewerCanReply": true,
         "comments": {"nodes": [{"databaseId": 501, "author": {"login": "bob"},
            "body": "Why two?", "createdAt": "2026-12-02T10:00:00Z"}]}}]},
    "files": {"totalCount": 1, "pageInfo": {"hasNextPage": false}, "nodes": [
        {"path": "src/a.rs", "additions": 2, "deletions": 0, "viewerViewedState": "VIEWED"}]}
}}}}"#;

const DIFF: &str = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n\
                    @@ -1 +1,3 @@\n one\n+two\n+three\n";

struct Gh {
    tools: PathBuf,
}

impl Gh {
    fn says(&self, file: &str, text: &str) {
        std::fs::write(self.tools.join(file), text).expect("writes");
    }

    fn quiet(&self, file: &str) {
        std::fs::remove_file(self.tools.join(file)).ok();
    }

    /// The head it reports for pull request 12 from now on.
    fn head(&self, oid: &str) {
        self.says("head.json", &format!(r#"{{"headRefOid": "{oid}"}}"#));
    }

    /// What it was asked since the last time, one call to a line.
    fn asked(&self) -> Vec<String> {
        let file = self.tools.join("asked");
        let asked = std::fs::read_to_string(&file).unwrap_or_default();
        std::fs::remove_file(&file).ok();
        asked.lines().map(str::to_string).collect()
    }

    /// What it was given on its standard input, call by call, as JSON.
    fn inputs(&self) -> Vec<serde_json::Value> {
        let mut inputs = Vec::new();
        while let Ok(text) =
            std::fs::read_to_string(self.tools.join(format!("input-{}", inputs.len())))
        {
            inputs.push(serde_json::from_str(&text).expect("JSON"));
        }
        inputs
    }
}

async fn scene() -> (Gh, Core, common::Fixture) {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    std::fs::create_dir_all(&tools).expect("dir");
    common::executable(&tools.join("gh"), GH);
    let gh = Gh { tools };
    gh.says("list.json", LIST);
    gh.says("view.json", VIEW);
    gh.says("threads.json", THREADS);
    gh.says("diff.txt", DIFF);
    gh.head("abc123");
    let mut core =
        Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens");
    core.set_tool_dirs(vec![gh.tools.clone()]);
    core.project_add(&fx.repo, None).await.expect("adds");
    (gh, core, fx)
}

#[tokio::test]
async fn each_list_is_asked_of_gh_its_own_way() {
    let (gh, core, _fx) = scene().await;
    let listed = core
        .project_review_list("demo", PullListKind::Requested)
        .await
        .expect("lists");
    assert_eq!(listed.unavailable, None);
    let numbers: Vec<u64> = listed.pulls.iter().map(|pull| pull.number).collect();
    assert_eq!(numbers, [14, 12], "the latest changed first");
    assert_eq!(listed.pulls[1].review.as_deref(), Some("review_required"));
    let asked = gh.asked();
    assert!(
        asked[0].starts_with("pr list --json number,title,"),
        "{asked:?}"
    );
    assert!(
        asked[0].ends_with(" --limit 50 --search=review-requested:@me"),
        "{asked:?}"
    );
    core.project_review_list("demo", PullListKind::Mine)
        .await
        .expect("lists");
    assert!(gh.asked()[0].ends_with(" --limit 50 --author @me"));
    core.project_review_list("demo", PullListKind::Open)
        .await
        .expect("lists");
    assert!(gh.asked()[0].ends_with(" --limit 50"));
}

#[tokio::test]
async fn a_pull_request_is_read_whole_on_one_head() {
    let (gh, core, _fx) = scene().await;
    let pull = core.project_review_pull("demo", 12).await.expect("reads");
    assert_eq!((pull.number, pull.head_oid.as_str()), (12, "abc123"));
    assert_eq!(pull.conversation.len(), 2);
    assert_eq!(pull.files[0].viewed, FileViewed::Viewed);
    assert_eq!(pull.threads[0].comments[0].id, 501);
    assert_eq!(pull.diff, DIFF);
    assert_eq!((pull.diff_refused, pull.cut), (None, None));
    let asked = gh.asked();
    assert_eq!(asked.len(), 4, "view, threads, diff, head: {asked:?}");
    assert!(asked[1].starts_with("api graphql -F owner={owner} -F name={repo} -F number=12"));
    assert_eq!(asked[2], "pr diff 12 --color=never");
    assert_eq!(asked[3], "pr view 12 --json headRefOid");

    // The head moved while it was read: read once more.
    gh.head("def456");
    core.project_review_pull("demo", 12).await.expect("reads");
    assert_eq!(gh.asked().len(), 8);
    gh.head("abc123");

    // A diff GitHub refuses is said, and the rest is read all the same.
    gh.says(
        "diff-refusal",
        "could not find pull request diff: HTTP 406: Sorry, the diff exceeded the maximum \
         number of files (300).",
    );
    let pull = core.project_review_pull("demo", 12).await.expect("reads");
    assert_eq!(pull.diff, "");
    let why = pull.diff_refused.expect("says why");
    assert!(why.contains("exceeded the maximum"), "{why}");
    assert_eq!(pull.files.len(), 1);
}

fn review(verdict: Verdict, summary: &str) -> ReviewToSend {
    ReviewToSend {
        head_oid: "abc123".to_string(),
        verdict,
        summary: summary.to_string(),
        comments: vec![LineComment {
            path: "src/a.rs".to_string(),
            line: 3,
            side: DiffSide::Right,
            body: "Three?".to_string(),
        }],
    }
}

#[tokio::test]
async fn a_review_goes_in_one_call_on_the_head_read_and_not_once_it_moved() {
    let (gh, core, _fx) = scene().await;
    // Moved since the files were read: nothing is sent.
    gh.head("def456");
    let moved = core
        .project_review_send("demo", 12, &review(Verdict::Comment, ""))
        .await
        .expect("answers");
    assert_eq!(
        moved,
        ReviewSent::HeadMoved {
            now: "def456".to_string()
        }
    );
    assert_eq!(gh.asked(), ["pr view 12 --json headRefOid"]);
    assert_eq!(gh.inputs(), Vec::<serde_json::Value>::new());

    gh.head("abc123");
    let sent = core
        .project_review_send("demo", 12, &review(Verdict::RequestChanges, "Needs tests."))
        .await
        .expect("sends");
    assert_eq!(
        sent,
        ReviewSent::Sent {
            url: "https://github.com/o/r/pull/12#pullrequestreview-1".to_string()
        }
    );
    let asked = gh.asked();
    let posts: Vec<&String> = asked.iter().filter(|line| line.contains("POST")).collect();
    assert_eq!(
        posts,
        ["api --method POST repos/{owner}/{repo}/pulls/12/reviews --input -"]
    );
    assert_eq!(
        gh.inputs(),
        [serde_json::json!({
            "commit_id": "abc123", "event": "REQUEST_CHANGES", "body": "Needs tests.",
            "comments": [{"path": "src/a.rs", "line": 3, "side": "RIGHT", "body": "Three?"}]
        })]
    );

    // Asking for changes without saying which is refused before `gh` is asked.
    let mut bare = review(Verdict::RequestChanges, " ");
    bare.comments.clear();
    let refused = core.project_review_send("demo", 12, &bare).await;
    assert!(matches!(refused, Err(Error::Review(_))), "{refused:?}");
    assert_eq!(gh.asked(), Vec::<String>::new());
}

#[tokio::test]
async fn a_reply_and_viewed_marks_go_to_github() {
    let (gh, core, _fx) = scene().await;
    core.project_review_reply("demo", 12, 501, "Done in abc124.")
        .await
        .expect("replies");
    assert_eq!(
        gh.asked(),
        ["api --method POST repos/{owner}/{repo}/pulls/12/comments/501/replies --input -"]
    );
    assert_eq!(
        gh.inputs(),
        [serde_json::json!({"body": "Done in abc124."})]
    );
    let blank = core.project_review_reply("demo", 12, 501, "  ").await;
    assert!(matches!(blank, Err(Error::Review(_))), "{blank:?}");

    core.project_review_viewed("demo", 12, "src/a.rs", true)
        .await
        .expect("marks");
    let asked = gh.asked();
    assert_eq!(asked[0], "pr view 12 --json id");
    assert!(
        asked[1].starts_with("api graphql -f query=mutation"),
        "{asked:?}"
    );
    assert!(asked[1].contains(" markFileAsViewed(input:"), "{asked:?}");
    assert!(
        asked[1].ends_with(" -f id=PR_kw1 -f path=src/a.rs"),
        "{asked:?}"
    );
    core.project_review_viewed("demo", 12, "src/a.rs", false)
        .await
        .expect("unmarks");
    assert!(gh.asked()[1].contains(" unmarkFileAsViewed(input:"));
}

#[tokio::test]
async fn without_gh_or_github_nothing_is_listed_and_that_is_said() {
    let (gh, mut core, _fx) = scene().await;
    gh.says(
        "refusal",
        "none of the git remotes configured for this repository point to a known GitHub host\n\
         hint: add a remote first\n",
    );
    let listed = core
        .project_review_list("demo", PullListKind::Open)
        .await
        .expect("no error");
    assert_eq!(listed.pulls, Vec::new());
    assert_eq!(
        listed.unavailable.as_deref(),
        Some("none of the git remotes configured for this repository point to a known GitHub host")
    );
    let unread = core.project_review_pull("demo", 12).await;
    assert!(
        matches!(&unread, Err(Error::Review(why)) if why.contains("known GitHub host")),
        "{unread:?}"
    );
    gh.quiet("refusal");

    core.set_tool_dirs(vec![]);
    let listed = core
        .project_review_list("demo", PullListKind::Open)
        .await
        .expect("no error");
    let why = listed.unavailable.expect("says why");
    assert!(why.contains("`gh` is not installed"), "{why}");
    let head = core.project_review_head("demo", 12).await;
    assert!(matches!(head, Err(Error::Review(_))), "{head:?}");

    // The chats have no repository, and so no pull requests.
    core.task_new(CHATS, "hello", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes a chat");
    let chats = core.project_review_list(CHATS, PullListKind::Open).await;
    assert!(matches!(chats, Err(Error::NoRepository)), "{chats:?}");
    let for_pull = NewTaskOptions {
        pull: Some(12),
        ..NewTaskOptions::default()
    };
    let chat = core
        .task_new(CHATS, "other", for_pull, &hooks::discard)
        .await;
    assert!(matches!(chat, Err(Error::NoRepository)), "{chat:?}");
}

/// What `git` prints in `dir` for `args`, trimmed.
fn git_says(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git runs");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Gives the fixture an `origin`: a bare repository with `main`, a branch `export` for a pull
/// request from this repository, and a contributor's commit at `refs/pull/7/head` for one from
/// a fork. Returns that commit.
fn origin_with_pulls(fx: &common::Fixture) -> String {
    let origin = fx.repo.with_file_name("origin.git");
    git(
        fx.repo.parent().expect("has one"),
        &["init", "--quiet", "--bare", "origin.git"],
    );
    let url = origin.to_string_lossy();
    git(&fx.repo, &["remote", "add", "origin", &url]);
    git(&fx.repo, &["push", "--quiet", "origin", "main"]);
    for (branch, file) in [("export", "export.txt"), ("contributor", "fix.txt")] {
        git(&fx.repo, &["switch", "--quiet", "-c", branch, "main"]);
        std::fs::write(fx.repo.join(file), "x\n").expect("writes");
        git(&fx.repo, &["add", "."]);
        git(&fx.repo, &["commit", "--quiet", "-m", branch]);
    }
    git(&fx.repo, &["push", "--quiet", "origin", "export"]);
    git(
        &fx.repo,
        &["push", "--quiet", "origin", "contributor:refs/pull/7/head"],
    );
    let commit = git_says(&fx.repo, &["rev-parse", "contributor"]);
    git(&fx.repo, &["switch", "--quiet", "main"]);
    git(
        &fx.repo,
        &["branch", "--quiet", "-D", "export", "contributor"],
    );
    commit
}

#[tokio::test]
async fn a_task_for_a_pull_request_is_made_on_its_branch_and_a_forks_on_a_copy() {
    let (gh, core, fx) = scene().await;
    let contributors = origin_with_pulls(&fx);
    gh.says(
        "pull-7.json",
        r#"{"headRefName": "patch-1", "baseRefName": "main", "isCrossRepository": true}"#,
    );
    gh.says(
        "pull-12.json",
        r#"{"headRefName": "export", "baseRefName": "main", "isCrossRepository": false}"#,
    );
    let config = fx.repo.join(".git/config");
    let config_before = std::fs::read(&config).expect("reads");
    let for_pull = |number| NewTaskOptions {
        pull: Some(number),
        ..NewTaskOptions::default()
    };

    // From a fork: its head in a branch of the task's own, and nothing added to the config.
    let fork = core
        .task_new("demo", "review-7", for_pull(7), &hooks::discard)
        .await
        .expect("makes the task");
    assert_eq!(fork.branch, "pr-7");
    assert_eq!(fork.base_ref, "origin/main");
    assert_eq!(
        git_says(&fork.worktree_path, &["rev-parse", "HEAD"]),
        contributors
    );
    assert_eq!(std::fs::read(&config).expect("reads"), config_before);
    assert_eq!(git_says(&fx.repo, &["remote"]), "origin");
    let asked = gh.asked();
    assert_eq!(
        asked,
        ["pr view 7 --json headRefName,baseRefName,isCrossRepository"]
    );
    let work = core.project_review_work("demo", 7).await.expect("reads");
    assert_eq!(
        (work.head.as_str(), work.fork, work.task.as_deref()),
        ("patch-1", true, Some("review-7"))
    );
    // Another task for it gets a branch of its own.
    let again = core
        .task_new("demo", "review-7-again", for_pull(7), &hooks::discard)
        .await
        .expect("makes the task");
    assert_eq!(again.branch, "pr-7-2");

    // From this repository: its own branch, which the task did not make.
    let work = core.project_review_work("demo", 12).await.expect("reads");
    assert_eq!((work.fork, work.task), (false, None));
    let own = core
        .task_new("demo", "review-12", for_pull(12), &hooks::discard)
        .await
        .expect("makes the task");
    assert_eq!(own.branch, "export");
    let work = core.project_review_work("demo", 12).await.expect("reads");
    assert_eq!(work.task.as_deref(), Some("review-12"));

    // Not with a branch of its own to check out or start from.
    let mixed = NewTaskOptions {
        pull: Some(12),
        from: Some("main"),
        ..NewTaskOptions::default()
    };
    let refused = core.task_new("demo", "mixed", mixed, &hooks::discard).await;
    assert!(matches!(refused, Err(Error::Review(_))), "{refused:?}");
}
