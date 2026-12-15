//! A repository's GitHub issues, with a stand-in for the user's `gh`: listed with the filters
//! and read whole, the user's own marked by their login, each listed issue's comments counted
//! and the filter's total read, an empty list that says why when they cannot be asked for, a
//! task that records the issue it is for, and pull request text that closes it.

use std::path::PathBuf;
use std::sync::Arc;

use swarmed_core::agent::{FakeBackend, Namer, Naming};
use swarmed_core::{
    CHATS, Core, Error, Issue, IssueFilter, IssueState, IssueWho, NewTaskOptions, SessionOptions,
    hooks,
};

use crate::common::{self, fixture};

/// A `gh` that answers from files beside it and notes every call in `asked`. A file called
/// `refusal` holds what it says instead, failing. Without a file called `login`, it is signed
/// out for `gh api user`; without `counts.json`, GitHub fails to answer `gh api graphql`.
const GH: &str = r#"#!/bin/sh
here="$(dirname "$0")"
echo "$*" >> "$here/asked"
if [ -f "$here/refusal" ]; then cat "$here/refusal" >&2; exit 1; fi
case "$*" in
  "issue list "*) cat "$here/list.json" ;;
  "api user --jq .login")
    if [ -f "$here/login" ]; then cat "$here/login"; else echo "HTTP 401: Bad credentials" >&2; exit 1; fi ;;
  "api graphql "*|"api --hostname "*" graphql "*)
    if [ -f "$here/counts.json" ]; then cat "$here/counts.json"; else echo "HTTP 502: Bad Gateway" >&2; exit 1; fi ;;
  "issue view "*)
    file="$here/issue-$3.json"
    if [ -f "$file" ]; then cat "$file"; else echo "GraphQL: Could not resolve to an issue or pull request with the number of $3. (repository.issue)" >&2; exit 1; fi ;;
  *) echo "unexpected: $*" >&2; exit 2 ;;
esac
"#;

const LIST: &str = r#"[
    {"number": 12, "title": "Login loops", "state": "OPEN",
     "url": "https://github.com/o/r/issues/12", "updatedAt": "2026-11-20T10:00:00Z",
     "labels": [{"name": "bug"}], "assignees": [{"login": "ada"}], "author": {"login": "bob"}},
    {"number": 14, "title": "Dark mode", "state": "OPEN",
     "url": "https://github.com/o/r/issues/14", "updatedAt": "2026-11-23T10:00:00Z",
     "labels": [], "assignees": [], "author": {"login": "ada"}}
]"#;

const ISSUE_12: &str = r#"{"number": 12, "title": "Login loops", "state": "CLOSED",
    "url": "https://github.com/o/r/issues/12", "updatedAt": "2026-11-24T10:00:00Z",
    "createdAt": "2026-11-01T09:00:00Z", "labels": [{"name": "bug"}],
    "assignees": [{"login": "ada"}], "author": {"login": "bob"},
    "body": "It loops.", "comments": [{"author": {"login": "ada"}, "body": "Same.",
    "createdAt": "2026-11-02T09:00:00Z"}]}"#;

const ISSUE_14: &str = r#"{"number": 14, "title": "Dark mode", "state": "OPEN",
    "url": "https://github.com/o/r/issues/14", "updatedAt": "2026-11-23T10:00:00Z",
    "labels": [], "assignees": [], "author": {"login": "ada"}}"#;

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

    /// What it was asked since the last time, one call to a line.
    fn asked(&self) -> Vec<String> {
        let file = self.tools.join("asked");
        let asked = std::fs::read_to_string(&file).unwrap_or_default();
        std::fs::remove_file(&file).ok();
        asked.lines().map(str::to_string).collect()
    }
}

/// Writes every pull request the same way, and shows what it was given, so that a test can
/// see it. It never says which issue the branch closes.
#[derive(Debug)]
struct Writer;

impl Namer for Writer {
    fn name(&self, _prompt: String, _model: Option<String>, _account: Option<PathBuf>) -> Naming {
        Box::pin(async { None })
    }

    fn pull_message(&self, branch: String, _account: Option<PathBuf>) -> Naming {
        Box::pin(async move {
            Some(format!(
                "feat: add notes\n\nWhy.\n\n<shown>{branch}</shown>"
            ))
        })
    }
}

async fn scene() -> (Gh, Core, common::Fixture) {
    let fx = fixture();
    let tools = fx.paths.data_dir.join("tools");
    std::fs::create_dir_all(&tools).expect("dir");
    common::executable(&tools.join("gh"), GH);
    let gh = Gh { tools };
    gh.says("list.json", LIST);
    gh.says("issue-12.json", ISSUE_12);
    let backend = Arc::new(FakeBackend::default());
    let mut core = Core::with_backend(fx.paths.clone(), backend).expect("opens");
    core.set_tool_dirs(vec![gh.tools.clone()]);
    core.set_namer(Arc::new(Writer));
    core.project_add(&fx.repo, None).await.expect("adds");
    (gh, core, fx)
}

#[tokio::test]
async fn issues_are_listed_with_the_filters_and_read_whole() {
    let (gh, core, _fx) = scene().await;
    let listed = core
        .project_issues("demo", &IssueFilter::default())
        .await
        .expect("lists");
    assert_eq!(listed.unavailable, None);
    let numbers: Vec<u64> = listed.issues.iter().map(|issue| issue.number).collect();
    assert_eq!(numbers, [14, 12], "the latest changed first");
    assert_eq!(listed.issues[1].assignees, ["ada"]);
    let asked = gh.asked();
    // And the user's login, to mark their own, which this `gh` signed out does not give, and
    // the comment counts, which GitHub fails to give here.
    assert_eq!(asked.len(), 3, "{asked:?}");
    assert!(asked[0].starts_with("issue list --json "), "{asked:?}");
    assert!(asked[0].ends_with(" --state open --limit 50"), "{asked:?}");
    assert_eq!(asked[1], "api user --jq .login");
    assert!(asked[2].starts_with("api graphql "), "{asked:?}");

    let mine = IssueFilter {
        who: IssueWho::Authored,
        state: IssueState::Closed,
        search: "login".to_string(),
        limit: 20,
    };
    core.project_issues("demo", &mine).await.expect("lists");
    let asked = gh.asked();
    assert!(
        asked[0].ends_with(" --state closed --limit 20 --author @me --search=login"),
        "{asked:?}"
    );

    let detail = core.project_issue("demo", 12).await.expect("reads");
    assert_eq!(detail.issue.state, IssueState::Closed);
    assert_eq!(detail.body, "It loops.");
    assert_eq!(detail.comments.len(), 1);
    assert!(gh.asked()[0].starts_with("issue view 12 --json "));
    // One that is not there is refused in `gh`'s words.
    let missing = core.project_issue("demo", 99).await;
    assert!(
        matches!(&missing, Err(Error::Issue(why)) if why.contains("Could not resolve to an issue")),
        "{missing:?}"
    );
}

const COUNTS: &str = r#"{"data": {"repository": {
    "i12": {"comments": {"totalCount": 4}},
    "i14": {"comments": {"totalCount": 0}}
}, "total": {"issueCount": 230}}}"#;

#[tokio::test]
async fn each_issue_has_its_comments_counted_and_a_full_list_its_total() {
    let (gh, core, _fx) = scene().await;
    gh.says("counts.json", COUNTS);
    let count = |list: &swarmed_core::IssueList| -> Vec<(u64, Option<u32>)> {
        let issues = list.issues.iter();
        issues
            .map(|issue| (issue.number, issue.comment_count))
            .collect()
    };
    // A list with fewer than it asked for holds them all: its length is the total, and
    // GitHub's search is not asked.
    let listed = core
        .project_issues("demo", &IssueFilter::default())
        .await
        .expect("lists");
    assert_eq!(count(&listed), [(14, Some(0)), (12, Some(4))]);
    assert_eq!(listed.total, Some(2));
    let asked = gh.asked();
    let graphql = asked.last().expect("asked");
    assert!(
        graphql.starts_with("api graphql -f owner=o -f name=r -f query=query("),
        "{graphql}"
    );
    assert!(
        graphql.contains("i14: issue(number: 14) { comments { totalCount } }"),
        "{graphql}"
    );
    assert!(!graphql.contains("search"), "{graphql}");

    // A full one may stand for more: the search says how many, with the filter's words.
    let full = IssueFilter {
        who: IssueWho::Authored,
        search: "-label:wontfix login".to_string(),
        limit: 2,
        ..IssueFilter::default()
    };
    let listed = core.project_issues("demo", &full).await.expect("lists");
    assert_eq!(listed.total, Some(230));
    assert_eq!(count(&listed), [(14, Some(0)), (12, Some(4))]);
    let asked = gh.asked();
    let graphql = asked.last().expect("asked");
    assert!(
        graphql.ends_with(" -f search=repo:o/r is:issue is:open author:@me -label:wontfix login"),
        "{graphql}"
    );
    // Search trailing the list says too few: never fewer than are listed.
    gh.says(
        "counts.json",
        r#"{"data": {"repository": {}, "total": {"issueCount": 1}}}"#,
    );
    let listed = core.project_issues("demo", &full).await.expect("lists");
    assert_eq!(listed.total, Some(2));
    assert_eq!(count(&listed), [(14, None), (12, None)], "not counted");

    // On a GitHub Enterprise host, `gh api` is told which.
    gh.says(
        "list.json",
        &LIST.replace("https://github.com/", "https://ghe.corp/"),
    );
    gh.asked();
    core.project_issues("demo", &IssueFilter::default())
        .await
        .expect("lists");
    let asked = gh.asked();
    let graphql = asked.last().expect("asked");
    assert!(
        graphql.starts_with("api --hostname ghe.corp graphql "),
        "{graphql}"
    );
}

#[tokio::test]
async fn a_list_whose_counts_cannot_be_read_is_shown_without_them() {
    let (gh, core, _fx) = scene().await;
    // GitHub fails to answer the query: the list is as it was, nothing counted as 0.
    gh.quiet("counts.json");
    let listed = core
        .project_issues("demo", &IssueFilter::default())
        .await
        .expect("lists");
    assert_eq!(listed.unavailable, None);
    let numbers: Vec<u64> = listed.issues.iter().map(|issue| issue.number).collect();
    assert_eq!(numbers, [14, 12]);
    assert!(
        listed
            .issues
            .iter()
            .all(|issue| issue.comment_count.is_none())
    );
    // Not full, so its length is the total all the same; a full one's is unread.
    assert_eq!(listed.total, Some(2));
    let full = IssueFilter {
        limit: 2,
        ..IssueFilter::default()
    };
    let listed = core.project_issues("demo", &full).await.expect("lists");
    assert_eq!(listed.issues.len(), 2);
    assert_eq!(listed.total, None);

    // An answer that is not GitHub's, or addresses that name no repository: the same.
    gh.says("counts.json", "<html>Unicorn!</html>");
    let listed = core.project_issues("demo", &full).await.expect("lists");
    assert!(
        listed
            .issues
            .iter()
            .all(|issue| issue.comment_count.is_none())
    );
    assert_eq!(listed.total, None);
    gh.says(
        "list.json",
        &LIST.replace("https://github.com/o/r/issues/", "u"),
    );
    gh.asked();
    let listed = core.project_issues("demo", &full).await.expect("lists");
    assert_eq!((listed.issues.len(), listed.total), (2, None));
    let asked = gh.asked();
    assert!(
        !asked.iter().any(|line| line.contains("graphql")),
        "nothing to ask it of: {asked:?}"
    );
}

#[tokio::test]
async fn the_users_own_issues_are_marked_by_their_login() {
    let (gh, core, _fx) = scene().await;
    let marks = |issues: &[Issue]| -> Vec<(u64, bool, bool)> {
        let mark = |issue: &Issue| (issue.number, issue.assigned_to_me, issue.opened_by_me);
        issues.iter().map(mark).collect()
    };
    // An empty list has nothing to mark: the login is not asked for.
    gh.says("list.json", "[]");
    let listed = core
        .project_issues("demo", &IssueFilter::default())
        .await
        .expect("lists");
    assert_eq!(listed.issues, Vec::new());
    assert_eq!(gh.asked().len(), 1);

    // Signed out of `gh api user`: no issue is the user's, and nothing fails.
    gh.says("list.json", LIST);
    let listed = core
        .project_issues("demo", &IssueFilter::default())
        .await
        .expect("lists");
    assert_eq!(
        marks(&listed.issues),
        [(14, false, false), (12, false, false)]
    );
    gh.asked();

    // Signed in, with the login in another case than GitHub's lists write it.
    gh.says("login", "Ada\n");
    let listed = core
        .project_issues("demo", &IssueFilter::default())
        .await
        .expect("lists");
    assert_eq!(
        marks(&listed.issues),
        [(14, false, true), (12, true, false)]
    );
    let detail = core.project_issue("demo", 12).await.expect("reads");
    assert!(detail.issue.assigned_to_me && !detail.issue.opened_by_me);
    gh.says("issue-14.json", ISSUE_14);
    let for_issue = NewTaskOptions {
        issue: Some(14),
        ..NewTaskOptions::default()
    };
    core.task_new("demo", "dark", for_issue, &hooks::discard)
        .await
        .expect("makes the task");
    let issue = core.task_issue("demo", "dark").await.expect("reads");
    assert!(issue.expect("has one").opened_by_me);
    // The login was asked for once, and kept.
    let asked = gh.asked();
    let logins = asked.iter().filter(|line| line.starts_with("api user"));
    assert_eq!(logins.count(), 1, "{asked:?}");
}

#[tokio::test]
async fn without_gh_or_github_the_list_is_empty_and_says_why() {
    let (gh, mut core, _fx) = scene().await;
    // Not on GitHub: `gh`'s words, without its hints.
    gh.says(
        "refusal",
        "none of the git remotes configured for this repository point to a known GitHub host\n\
         hint: add a remote first\n",
    );
    let listed = core
        .project_issues("demo", &IssueFilter::default())
        .await
        .expect("no error");
    assert_eq!(listed.issues, Vec::new());
    assert_eq!(
        listed.unavailable.as_deref(),
        Some("none of the git remotes configured for this repository point to a known GitHub host")
    );
    gh.quiet("refusal");

    // No `gh` at all.
    core.set_tool_dirs(vec![]);
    let listed = core
        .project_issues("demo", &IssueFilter::default())
        .await
        .expect("no error");
    assert_eq!(listed.issues, Vec::new());
    let why = listed.unavailable.expect("says why");
    assert!(why.contains("`gh` is not installed"), "{why}");
    let unread = core.project_issue("demo", 12).await;
    assert!(matches!(unread, Err(Error::Issue(_))), "{unread:?}");

    // The chats have no repository, and so no issues.
    core.task_new(CHATS, "hello", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes a chat");
    let chats = core.project_issues(CHATS, &IssueFilter::default()).await;
    assert!(matches!(chats, Err(Error::NoRepository)), "{chats:?}");
}

#[tokio::test]
async fn a_task_records_its_issue_and_its_pull_request_text_closes_it() {
    let (gh, core, fx) = scene().await;
    let for_issue = NewTaskOptions {
        issue: Some(12),
        ..NewTaskOptions::default()
    };
    let task = core
        .task_new("demo", "fix-login", for_issue, &hooks::discard)
        .await
        .expect("makes the task");
    assert_eq!(task.issue, Some(12));
    // Kept: read again, and in the tree.
    assert_eq!(
        core.task("demo", "fix-login").expect("there").1.issue,
        Some(12)
    );
    let overview = core.overview().expect("reads");
    assert_eq!(overview[0].tasks[0].task.issue, Some(12));
    // Read when asked: the issue was closed meanwhile.
    gh.asked();
    let issue = core.task_issue("demo", "fix-login").await.expect("reads");
    let issue = issue.expect("has one");
    assert_eq!((issue.number, issue.state), (12, IssueState::Closed));
    assert!(gh.asked()[0].starts_with("issue view 12 --json "));

    // A task for no issue has none, and `gh` is not asked.
    core.task_new("demo", "other", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes the task");
    assert_eq!(core.task_issue("demo", "other").await.expect("reads"), None);
    assert_eq!(gh.asked(), Vec::<String>::new());

    // The pull request text, from the commits or written, closes the issue.
    std::fs::write(task.worktree_path.join("notes.txt"), "one\n").expect("writes");
    core.task_commit("demo", "fix-login", "feat: notes\n\nWhy notes.")
        .await
        .expect("commits");
    let draft = core
        .task_pull_draft("demo", "fix-login")
        .await
        .expect("drafts");
    assert_eq!(draft.body, "Why notes.\n\nCloses #12");
    let session = core
        .session_new("demo", "fix-login", &SessionOptions::default())
        .expect("new");
    let written = core
        .task_pull_message("demo", "fix-login", Some(session.id))
        .await
        .expect("written");
    // The writer was told, and the line is there even though it left it out.
    assert!(
        written.body.contains("This branch closes issue #12."),
        "{}",
        written.body
    );
    assert!(written.body.ends_with("\n\nCloses #12"), "{}", written.body);
    drop(fx);
}
