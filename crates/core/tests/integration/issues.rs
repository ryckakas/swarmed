//! A repository's issues, with a stand-in for the user's `gh`.
//!
//! GitHub's: listed with the filters and read whole, the user's own marked by their login, each
//! listed issue's comments counted and the filter's total read, an empty list that says why
//! when they cannot be asked for, a task that records the issue it is for, and pull request text
//! that closes it.
//!
//! A tracker's, with a stand-in for its MCP server answering recorded, made-up JSON: a
//! repository's source set, checked and read back, one a newer Swarmed kept costing only the
//! list, a Linear team's and a Jira site's issues listed and read whole, a Jira key or address
//! typed read first and picked by itself, what each tool was asked, a list that says why and
//! whom to sign in to when Swarmed is signed out or the answer cannot be read, the sign-ins
//! listed and signed out of, a task that records a tracker's issue and reads it, and pull
//! request text that names it. Nothing reaches the network.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use swarmed_core::agent::{Auth, FakeBackend, Namer, Naming};
use swarmed_core::secrets::{MemorySecrets, SecretStore};
use swarmed_core::{
    CHATS, Core, Error, FirstSession, Issue, IssueFilter, IssueRef, IssueSource, IssueState,
    IssueWho, JiraSite, NewTaskOptions, SessionOptions, Tracker, TrackerAnswer, TrackerCalls,
    TrackerFailed, TrackerIssue, TrackerSignIn, hooks,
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

    let detail = core
        .project_issue("demo", &IssueRef::Number(12))
        .await
        .expect("reads");
    assert_eq!(detail.issue.state, IssueState::Closed);
    assert_eq!(detail.body, "It loops.");
    assert_eq!(detail.comments.len(), 1);
    assert!(gh.asked()[0].starts_with("issue view 12 --json "));
    // One that is not there is refused in `gh`'s words.
    let missing = core.project_issue("demo", &IssueRef::Number(99)).await;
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
    let detail = core
        .project_issue("demo", &IssueRef::Number(12))
        .await
        .expect("reads");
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
    let unread = core.project_issue("demo", &IssueRef::Number(12)).await;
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
    core.task_commit(
        "demo",
        "fix-login",
        "feat: notes\n\nWhy notes.",
        false,
        &hooks::discard,
    )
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

fn linear_team(team: &str) -> IssueSource {
    IssueSource::Linear {
        team: team.to_string(),
    }
}

fn jira_project(project: &str) -> IssueSource {
    IssueSource::Jira {
        site: "example.atlassian.net".to_string(),
        project: Some(project.to_string()),
        jql: None,
    }
}

fn jira_jql(jql: &str) -> IssueSource {
    IssueSource::Jira {
        site: "example.atlassian.net".to_string(),
        project: None,
        jql: Some(jql.to_string()),
    }
}

#[tokio::test]
async fn a_repository_reads_its_issues_from_github_until_another_source_is_set() {
    let (_gh, core, fx) = scene().await;
    assert_eq!(
        core.issue_source("demo").expect("reads"),
        IssueSource::Github
    );
    // Kept as it is checked: without the space around it, a site as its hostname, a project's
    // key upper-cased.
    let kept = core
        .issue_source_set("demo", &linear_team(" BON "))
        .expect("sets");
    assert_eq!(kept, linear_team("BON"));
    assert_eq!(
        core.issue_source("demo").expect("reads"),
        linear_team("BON")
    );
    let pasted = IssueSource::Jira {
        site: "https://Example.atlassian.net/jira/your-work".to_string(),
        project: Some("team".to_string()),
        jql: None,
    };
    let kept = core.issue_source_set("demo", &pasted).expect("sets");
    assert_eq!(kept, jira_project("TEAM"));
    // What cannot be kept is refused, and the source stays as it was.
    for wrong in [
        jira_jql("project = TEAM ORDER BY created"),
        IssueSource::Jira {
            site: "example.atlassian.net".to_string(),
            project: None,
            jql: None,
        },
        IssueSource::Jira {
            site: "not a site".to_string(),
            project: Some("TEAM".to_string()),
            jql: None,
        },
        linear_team(" "),
    ] {
        let refused = core.issue_source_set("demo", &wrong);
        assert!(
            matches!(refused, Err(Error::Issue(_))),
            "{wrong:?}: {refused:?}"
        );
    }
    assert_eq!(
        core.issue_source("demo").expect("reads"),
        jira_project("TEAM")
    );
    core.issue_source_set("demo", &IssueSource::Github)
        .expect("sets");
    assert_eq!(
        core.issue_source("demo").expect("reads"),
        IssueSource::Github
    );

    // A source a newer Swarmed kept costs only the list, which says so.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute(
        "UPDATE projects SET issue_source = '{\"kind\":\"gitlab\",\"group\":\"g\"}' \
         WHERE name = 'demo'",
        [],
    )
    .expect("writes");
    let listed = core
        .project_issues("demo", &IssueFilter::default())
        .await
        .expect("no error");
    assert_eq!(listed.issues, Vec::new());
    let why = listed.unavailable.expect("says why");
    assert!(why.contains("a newer Swarmed"), "{why}");
    assert!(matches!(core.issue_source("demo"), Err(Error::Issue(_))));
    // GitHub's issues, by number, are read as before.
    let detail = core
        .project_issue("demo", &IssueRef::Number(12))
        .await
        .expect("reads");
    assert_eq!(detail.issue.key, None);
    // And the source can be set again.
    core.issue_source_set("demo", &linear_team("BON"))
        .expect("sets");

    // The chats have no repository, and so no source.
    core.task_new(CHATS, "hello", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes a chat");
    assert!(matches!(core.issue_source(CHATS), Err(Error::NoRepository)));
    let set = core.issue_source_set(CHATS, &linear_team("BON"));
    assert!(matches!(set, Err(Error::NoRepository)), "{set:?}");
}

/// What a stand-in server answers each tool of each tracker with, in turn.
type Answers = HashMap<(Tracker, &'static str), Vec<Result<Value, TrackerFailed>>>;

/// A tracker's MCP server, answering each tool from what a test gave it, in turn, the last
/// answer again once the others are taken; and noting what it was asked. A tool it was given
/// nothing for fails.
#[derive(Debug, Default)]
struct Server {
    answers: Mutex<Answers>,
    asked: Mutex<Vec<(Tracker, String, Value)>>,
}

impl Server {
    fn answers(&self, tracker: Tracker, tool: &'static str, answer: Result<Value, TrackerFailed>) {
        let mut answers = self.answers.lock().expect("not poisoned");
        answers.entry((tracker, tool)).or_default().push(answer);
    }

    /// Answers `tool` of `tracker` with `answer` alone from now on.
    fn only(&self, tracker: Tracker, tool: &'static str, answer: Result<Value, TrackerFailed>) {
        let mut answers = self.answers.lock().expect("not poisoned");
        answers.insert((tracker, tool), vec![answer]);
    }

    /// What it was asked since the last time: the tool and its arguments.
    fn asked(&self) -> Vec<(String, Value)> {
        let asked = std::mem::take(&mut *self.asked.lock().expect("not poisoned"));
        asked
            .into_iter()
            .map(|(_, tool, args)| (tool, args))
            .collect()
    }
}

impl TrackerCalls for Server {
    fn call(&self, tracker: Tracker, tool: &'static str, arguments: Value) -> TrackerAnswer<'_> {
        let mut asked = self.asked.lock().expect("not poisoned");
        asked.push((tracker, tool.to_string(), arguments));
        let mut answers = self.answers.lock().expect("not poisoned");
        let queued = answers.get_mut(&(tracker, tool));
        let answer = match queued {
            Some(queued) if queued.len() > 1 => queued.remove(0),
            Some(queued) => queued
                .first()
                .cloned()
                .unwrap_or_else(|| Err(TrackerFailed::Failed("nothing".to_string()))),
            None => Err(TrackerFailed::Failed(format!("no tool `{tool}`"))),
        };
        Box::pin(async move { answer })
    }
}

/// Made-up issues of a made-up Linear team.
fn linear_listed() -> Value {
    json!({"issues": [
        {"id": "a1", "identifier": "BON-12", "title": "Login loops",
         "url": "https://linear.app/example/issue/BON-12/login-loops",
         "status": "In Progress", "statusType": "started", "labels": ["bug"],
         "assignee": "Ada Example", "updatedAt": "2026-11-20T10:00:00.000Z"},
        {"id": "a2", "identifier": "BON-14", "title": "Dark mode", "status": "Done",
         "statusType": "completed", "updatedAt": "2026-11-23T10:00:00.000Z"}
    ]})
}

fn linear_12() -> Value {
    json!({"id": "a1", "identifier": "BON-12", "title": "Login loops",
        "url": "https://linear.app/example/issue/BON-12/login-loops",
        "state": {"name": "Done", "type": "completed"}, "createdBy": "Bob Example",
        "description": "It loops.", "createdAt": "2026-11-01T09:00:00.000Z",
        "updatedAt": "2026-11-24T10:00:00.000Z"})
}

/// Made-up issues of a made-up Jira site.
fn jira_page(keys: &[&str], next: Option<&str>) -> Value {
    let issue = |key: &&str| {
        json!({"key": key, "fields": {"summary": format!("Issue {key}"),
            "status": {"name": "To Do", "statusCategory": {"key": "new"}},
            "assignee": {"displayName": "Ada Example"}, "labels": ["export"],
            "updated": "2026-11-21T10:00:00.000+0100"}})
    };
    let issues: Vec<Value> = keys.iter().map(issue).collect();
    json!({"issues": issues, "nextPageToken": next, "isLast": next.is_none()})
}

/// The scene, with a stand-in for the trackers' servers.
async fn trackers() -> (Gh, Core, Arc<Server>, common::Fixture) {
    let (gh, mut core, fx) = scene().await;
    let server = Arc::new(Server::default());
    core.set_tracker_calls(Arc::<Server>::clone(&server));
    (gh, core, server, fx)
}

#[tokio::test]
async fn a_linear_teams_issues_are_listed_and_read_through_its_server() {
    let (gh, core, server, _fx) = trackers().await;
    core.issue_source_set("demo", &linear_team("Mobile Apps"))
        .expect("sets");
    server.answers(Tracker::Linear, "list_issues", Ok(linear_listed()));
    let listed = core
        .project_issues("demo", &IssueFilter::default())
        .await
        .expect("lists");
    assert_eq!(
        (listed.unavailable.as_deref(), listed.sign_in),
        (None, None)
    );
    assert_eq!(listed.source, linear_team("Mobile Apps"));
    let keys: Vec<&str> = listed
        .issues
        .iter()
        .filter_map(|i| i.key.as_deref())
        .collect();
    assert_eq!(keys, ["BON-12"], "the open ones");
    assert_eq!(listed.issues[0].number, 12);
    assert_eq!(listed.total, None);
    assert_eq!(
        server.asked(),
        [(
            "list_issues".to_string(),
            json!({"team": "Mobile Apps", "limit": 100, "orderBy": "updatedAt"})
        )]
    );
    let mine = IssueFilter {
        who: IssueWho::Assigned,
        search: "login".to_string(),
        ..IssueFilter::default()
    };
    let listed = core.project_issues("demo", &mine).await.expect("lists");
    assert!(listed.issues.iter().all(|issue| issue.assigned_to_me));
    let (_, args) = &server.asked()[0];
    assert_eq!(
        (args["assignee"].as_str(), args["query"].as_str()),
        (Some("me"), Some("login"))
    );
    // What Linear cannot pick by is said, and its server is not asked.
    let authored = IssueFilter {
        who: IssueWho::Authored,
        ..IssueFilter::default()
    };
    let listed = core.project_issues("demo", &authored).await.expect("lists");
    assert!(
        listed
            .unavailable
            .is_some_and(|why| why.contains("not those you opened"))
    );
    assert_eq!(server.asked(), Vec::new());

    // Read whole by its key, whatever its case, its comments by its id.
    server.answers(Tracker::Linear, "get_issue", Ok(linear_12()));
    server.answers(
        Tracker::Linear,
        "list_comments",
        Ok(
            json!([{"body": "Same.", "createdAt": "2026-11-02T09:00:00.000Z",
                   "user": {"name": "Ada Example"}}]),
        ),
    );
    let detail = core
        .project_issue("demo", &IssueRef::Key("bon-12".to_string()))
        .await
        .expect("reads");
    assert_eq!(detail.issue.key.as_deref(), Some("BON-12"));
    assert_eq!(
        (detail.issue.state, detail.issue.author.as_str()),
        (IssueState::Closed, "Bob Example")
    );
    assert_eq!(
        (detail.body.as_str(), detail.comments.len()),
        ("It loops.", 1)
    );
    assert_eq!(detail.comments[0].author, "Ada Example");
    assert_eq!(
        server.asked(),
        [
            ("get_issue".to_string(), json!({"id": "BON-12"})),
            ("list_comments".to_string(), json!({"issueId": "a1"}))
        ]
    );
    // A number is GitHub's, whatever the repository's source.
    gh.asked();
    core.project_issue("demo", &IssueRef::Number(12))
        .await
        .expect("reads");
    assert!(gh.asked()[0].starts_with("issue view 12 --json "));
    assert_eq!(server.asked(), Vec::new());
}

#[tokio::test]
async fn a_jira_sites_issues_are_listed_by_jql_a_page_at_a_time() {
    let (_gh, core, server, _fx) = trackers().await;
    core.issue_source_set("demo", &jira_project("TEAM"))
        .expect("sets");
    let tool = "searchJiraIssuesUsingJql";
    server.answers(
        Tracker::Jira,
        tool,
        Ok(jira_page(&["TEAM-7", "TEAM-8"], Some("p2"))),
    );
    server.answers(Tracker::Jira, tool, Ok(jira_page(&["TEAM-3"], None)));
    let listed = core
        .project_issues("demo", &IssueFilter::default())
        .await
        .expect("lists");
    let keys: Vec<&str> = listed
        .issues
        .iter()
        .filter_map(|i| i.key.as_deref())
        .collect();
    assert_eq!(
        keys,
        ["TEAM-7", "TEAM-8", "TEAM-3"],
        "in Jira's order, both pages"
    );
    let export = &listed.issues[0];
    assert_eq!(export.url, "https://example.atlassian.net/browse/TEAM-7");
    assert_eq!(export.updated_at, "2026-11-21T09:00:00Z");
    let asked = server.asked();
    assert_eq!(asked.len(), 2);
    let (_, first) = &asked[0];
    assert_eq!(first["cloudId"], "example.atlassian.net");
    assert_eq!(
        first["jql"],
        r#"project = "TEAM" AND statusCategory != Done ORDER BY updated DESC"#
    );
    assert_eq!(
        (
            first["maxResults"].as_u64(),
            first["responseContentFormat"].as_str()
        ),
        (Some(50), Some("markdown"))
    );
    let (_, second) = &asked[1];
    assert_eq!(
        (
            second["nextPageToken"].as_str(),
            second["maxResults"].as_u64()
        ),
        (Some("p2"), Some(48))
    );

    // A saved JQL, in brackets, the filter's own conditions after it.
    core.issue_source_set("demo", &jira_jql("labels = ui"))
        .expect("sets");
    let mine = IssueFilter {
        who: IssueWho::Authored,
        state: IssueState::Closed,
        ..IssueFilter::default()
    };
    let listed = core.project_issues("demo", &mine).await.expect("lists");
    assert!(
        listed
            .issues
            .iter()
            .all(|i| i.opened_by_me && i.state == IssueState::Closed)
    );
    let (_, args) = &server.asked()[0];
    assert_eq!(
        args["jql"],
        "(labels = ui) AND statusCategory = Done AND reporter = currentUser() ORDER BY updated DESC"
    );

    // What Jira cannot search for is said, and its server is not asked.
    let mentioned = IssueFilter {
        who: IssueWho::Mentioned,
        ..IssueFilter::default()
    };
    let listed = core
        .project_issues("demo", &mentioned)
        .await
        .expect("lists");
    assert!(
        listed
            .unavailable
            .is_some_and(|why| why.contains("mention you"))
    );
    assert_eq!(server.asked(), Vec::new());
}

#[tokio::test]
async fn a_jira_key_or_its_address_is_read_first_and_picked_by_itself() {
    let (_gh, core, server, _fx) = trackers().await;
    core.issue_source_set("demo", &jira_project("TEAM"))
        .expect("sets");
    let searched = |search: &str| IssueFilter {
        search: search.to_string(),
        ..IssueFilter::default()
    };
    let tool = "searchJiraIssuesUsingJql";
    server.answers(
        Tracker::Jira,
        "getJiraIssue",
        Ok(json!({"key": "TEAM-7", "fields": {"summary": "Issue TEAM-7"}})),
    );
    server.answers(Tracker::Jira, tool, Ok(jira_page(&["TEAM-7"], None)));
    // A key in any case, or the issue's address on the site, its query left out.
    let picked = r#"project = "TEAM" AND statusCategory != Done AND issuekey = "TEAM-7" ORDER BY updated DESC"#;
    for typed in [
        "team-7",
        "https://example.atlassian.net/browse/TEAM-7?focusedCommentId=1",
    ] {
        let listed = core
            .project_issues("demo", &searched(typed))
            .await
            .expect("lists");
        let keys: Vec<&str> = listed
            .issues
            .iter()
            .filter_map(|i| i.key.as_deref())
            .collect();
        assert_eq!(keys, ["TEAM-7"], "{typed}");
        let asked = server.asked();
        let tools: Vec<&str> = asked.iter().map(|(tool, _)| tool.as_str()).collect();
        assert_eq!(tools, ["getJiraIssue", tool], "{typed}");
        assert_eq!(asked[0].1["issueIdOrKey"], "TEAM-7");
        assert_eq!(asked[1].1["jql"], picked);
    }

    // One Jira cannot read is searched as text, which finds none, without an error.
    let refused = "Issue does not exist or you do not have permission to see it.";
    server.only(
        Tracker::Jira,
        "getJiraIssue",
        Err(TrackerFailed::Failed(refused.to_string())),
    );
    server.only(Tracker::Jira, tool, Ok(jira_page(&[], None)));
    let listed = core
        .project_issues("demo", &searched("TEAM-999"))
        .await
        .expect("lists");
    assert_eq!(
        (listed.issues.len(), listed.unavailable.as_deref()),
        (0, None)
    );
    let asked = server.asked();
    let tools: Vec<&str> = asked.iter().map(|(tool, _)| tool.as_str()).collect();
    assert_eq!(tools, ["getJiraIssue", tool]);
    let jql = asked[1].1["jql"].as_str().unwrap_or_default();
    assert!(jql.contains(r#" AND text ~ "TEAM-999" ORDER BY"#), "{jql}");

    // Signed out: the list offers to sign in, and nothing is searched.
    server.only(Tracker::Jira, "getJiraIssue", Err(TrackerFailed::SignedOut));
    let listed = core
        .project_issues("demo", &searched("TEAM-7"))
        .await
        .expect("lists");
    assert_eq!(
        (listed.issues.len(), listed.sign_in),
        (0, Some(Tracker::Jira))
    );
    let tools: Vec<String> = server.asked().into_iter().map(|(tool, _)| tool).collect();
    assert_eq!(tools, ["getJiraIssue"]);

    // A filter Jira cannot pick by asks nothing, a key typed or not.
    let mentioned = IssueFilter {
        who: IssueWho::Mentioned,
        ..searched("TEAM-7")
    };
    let listed = core
        .project_issues("demo", &mentioned)
        .await
        .expect("lists");
    assert!(
        listed
            .unavailable
            .is_some_and(|why| why.contains("mention you"))
    );
    assert_eq!(server.asked(), Vec::new());
}

#[tokio::test]
async fn a_jira_issue_is_read_whole_with_its_comments() {
    let (_gh, core, server, _fx) = trackers().await;
    core.issue_source_set("demo", &jira_project("TEAM"))
        .expect("sets");
    // Read whole: the issue in its evidence view, then its comments, oldest first.
    server.answers(
        Tracker::Jira,
        "getJiraIssue",
        Ok(
            json!({"key": "TEAM-7", "fields": {"summary": "Export fails",
            "status": {"statusCategory": {"key": "indeterminate"}},
            "description": "The export **fails**", "created": "2026-11-01T09:00:00.000+0100"}}),
        ),
    );
    server.answers(
        Tracker::Jira,
        "listJiraIssueComments",
        Ok(
            json!({"comments": [{"author": {"displayName": "Ada Example"},
            "body": "Seen it too", "created": "2026-11-02T09:00:00.000+0100"}], "isLast": true}),
        ),
    );
    let detail = core
        .project_issue("demo", &IssueRef::Key("team-7".to_string()))
        .await
        .expect("reads");
    assert_eq!(detail.body, "The export **fails**");
    assert_eq!(detail.created_at, "2026-11-01T08:00:00Z");
    assert_eq!(detail.comments[0].body, "Seen it too");
    let asked = server.asked();
    assert_eq!(asked[0].0, "getJiraIssue");
    assert_eq!(
        (
            asked[0].1["issueIdOrKey"].as_str(),
            asked[0].1["view"].as_str()
        ),
        (Some("TEAM-7"), Some("evidence"))
    );
    assert_eq!(
        (asked[1].0.as_str(), asked[1].1["orderBy"].as_str()),
        ("listJiraIssueComments", Some("created"))
    );
}

#[tokio::test]
async fn a_tracker_list_says_why_and_whom_to_sign_in_to() {
    let (_gh, core, server, _fx) = trackers().await;
    core.issue_source_set("demo", &linear_team("BON"))
        .expect("sets");
    let list = async || {
        core.project_issues("demo", &IssueFilter::default())
            .await
            .expect("no error")
    };
    // Signed out: said, and the tracker named, never an error.
    server.only(
        Tracker::Linear,
        "list_issues",
        Err(TrackerFailed::SignedOut),
    );
    let listed = list().await;
    assert_eq!(listed.issues, Vec::new());
    assert_eq!(listed.sign_in, Some(Tracker::Linear));
    assert_eq!(
        listed.unavailable.as_deref(),
        Some("Sign in to Linear to list its issues")
    );
    server.only(Tracker::Linear, "get_issue", Err(TrackerFailed::SignedOut));
    let read = core
        .project_issue("demo", &IssueRef::Key("BON-12".to_string()))
        .await;
    assert!(
        matches!(&read, Err(Error::Issue(why)) if why.contains("not signed in to Linear")),
        "{read:?}"
    );
    // In the server's own words.
    let refused = TrackerFailed::Failed("Team BON was not found".to_string());
    server.only(Tracker::Linear, "list_issues", Err(refused));
    let listed = list().await;
    assert_eq!(
        (listed.unavailable.as_deref(), listed.sign_in),
        (Some("Team BON was not found"), None)
    );
    // In a shape Swarmed cannot read, the tool named.
    server.only(
        Tracker::Linear,
        "list_issues",
        Ok(json!("Here are your issues: ...")),
    );
    let listed = list().await;
    let why = listed.unavailable.expect("says why");
    assert_eq!(
        why,
        "Linear's `list_issues` answered in a shape Swarmed cannot read"
    );
    server.only(
        Tracker::Linear,
        "list_issues",
        Ok(json!([{"title": "no key"}])),
    );
    assert!(list().await.unavailable.is_some());
}

#[tokio::test]
async fn sign_ins_are_listed_without_the_keychain_and_signed_out_of() {
    let (_gh, mut core, _server, fx) = trackers().await;
    let nobody = [
        TrackerSignIn {
            tracker: Tracker::Linear,
            who: None,
        },
        TrackerSignIn {
            tracker: Tracker::Jira,
            who: None,
        },
    ];
    assert_eq!(core.tracker_sign_ins().expect("lists"), nobody);
    // Without the macOS keychain there is nowhere to keep one: signing in says so.
    let start = core.tracker_sign_in_start(Tracker::Linear).await;
    assert!(
        matches!(&start, Err(Error::Tracker(why)) if why.contains("keychain")),
        "{start:?}"
    );
    let finish = core.tracker_sign_in_finish("linear-0-1").await;
    assert!(matches!(&finish, Err(Error::Tracker(why)) if why.contains("no longer waiting")));

    // Signed in, as a sign-in would have left it: tokens in the keychain, the name in the table.
    let secrets = Arc::new(MemorySecrets::default());
    let store: Arc<dyn SecretStore> = Arc::<MemorySecrets>::clone(&secrets);
    core.set_tracker_secrets(Some(store));
    secrets
        .set("tracker.linear", "{\"client_id\": \"c\"}")
        .expect("sets");
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    db.execute(
        "INSERT INTO tracker_sign_ins (tracker, who) VALUES ('linear', 'Ada Example'), \
         ('asana', 'x')",
        [],
    )
    .expect("writes");
    let listed = core.tracker_sign_ins().expect("lists");
    assert_eq!(listed[0].who.as_deref(), Some("Ada Example"));
    assert_eq!(listed[1].who, None);
    core.tracker_sign_out(Tracker::Linear).expect("signs out");
    assert_eq!(core.tracker_sign_ins().expect("lists"), nobody);
    assert_eq!(secrets.get("tracker.linear").expect("reads"), None);
    // Not signed in is no error.
    core.tracker_sign_out(Tracker::Jira).expect("signs out");
    // And it holds at once, through the real calls, without the network: the list names the
    // tracker to sign in to, and the Jira sites are refused.
    core.issue_source_set("demo", &linear_team("BON"))
        .expect("sets");
    let listed = core
        .project_issues("demo", &IssueFilter::default())
        .await
        .expect("no error");
    assert_eq!(listed.sign_in, Some(Tracker::Linear));
    assert_eq!(
        listed.unavailable.as_deref(),
        Some("Sign in to Linear to list its issues")
    );
    let sites = core.jira_sites().await;
    assert!(
        matches!(&sites, Err(Error::Tracker(why)) if why == "Swarmed is not signed in to Jira"),
        "{sites:?}"
    );

    // A call answered signed out takes the name out too.
    let server = Arc::new(Server::default());
    core.set_tracker_calls(Arc::<Server>::clone(&server));
    db.execute(
        "INSERT INTO tracker_sign_ins (tracker, who) VALUES ('jira', 'Ada')",
        [],
    )
    .expect("writes");
    let tool = "getAccessibleAtlassianResources";
    server.only(Tracker::Jira, tool, Err(TrackerFailed::SignedOut));
    let sites = core.jira_sites().await;
    assert!(matches!(&sites, Err(Error::Tracker(why)) if why.contains("not signed in to Jira")));
    assert_eq!(core.tracker_sign_ins().expect("lists"), nobody);
    server.only(
        Tracker::Jira,
        tool,
        Ok(json!([{"id": "c1", "name": "Example", "url": "https://example.atlassian.net"}])),
    );
    assert_eq!(
        core.jira_sites().await.expect("lists"),
        [JiraSite {
            id: "c1".to_string(),
            name: "Example".to_string(),
            url: "https://example.atlassian.net".to_string(),
        }]
    );
}

#[tokio::test]
async fn a_task_records_its_tracker_issue_and_its_pull_request_names_it() {
    let (gh, core, server, fx) = trackers().await;
    core.issue_source_set("demo", &linear_team("BON"))
        .expect("sets");
    let for_issue = |tracker: Tracker, key: &str| NewTaskOptions {
        tracker_issue: Some(TrackerIssue {
            tracker,
            key: key.to_string(),
        }),
        ..NewTaskOptions::default()
    };
    let task = core
        .task_new(
            "demo",
            "fix-login",
            for_issue(Tracker::Linear, " bon-12 "),
            &hooks::discard,
        )
        .await
        .expect("makes the task");
    let recorded = Some(TrackerIssue {
        tracker: Tracker::Linear,
        key: "BON-12".to_string(),
    });
    assert_eq!((task.issue, &task.tracker_issue), (None, &recorded));
    // Kept: read again, and in the tree.
    let (_, kept) = core.task("demo", "fix-login").expect("there");
    assert_eq!(kept.tracker_issue, recorded);
    let overview = core.overview().expect("reads");
    assert_eq!(overview[0].tasks[0].task.tracker_issue, recorded);
    // A task made without one has none, as every task made before.
    core.task_new("demo", "other", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("makes the task");
    assert_eq!(
        core.task("demo", "other").expect("there").1.tracker_issue,
        None
    );
    assert_eq!(core.task_issue("demo", "other").await.expect("reads"), None);
    // A key that is not one is refused before anything is made.
    let wrong = core
        .task_new(
            "demo",
            "wrong",
            for_issue(Tracker::Linear, "--team=x"),
            &hooks::discard,
        )
        .await;
    assert!(matches!(wrong, Err(Error::Issue(_))), "{wrong:?}");
    assert!(core.task("demo", "wrong").is_err());

    // Read from its tracker, before a GitHub issue it records beside it, and `gh` not asked.
    let both = NewTaskOptions {
        issue: Some(12),
        ..for_issue(Tracker::Linear, "BON-12")
    };
    core.task_new("demo", "both", both, &hooks::discard)
        .await
        .expect("makes the task");
    server.answers(Tracker::Linear, "get_issue", Ok(linear_12()));
    gh.asked();
    server.asked();
    for name in ["fix-login", "both"] {
        let issue = core.task_issue("demo", name).await.expect("reads");
        let issue = issue.expect("has one");
        assert_eq!(
            (issue.key.as_deref(), issue.state),
            (Some("BON-12"), IssueState::Closed)
        );
        assert_eq!(issue.comment_count, None);
    }
    assert_eq!(gh.asked(), Vec::<String>::new());
    // Without its comments: one call each, the issue alone.
    let tools: Vec<String> = server.asked().into_iter().map(|(tool, _)| tool).collect();
    assert_eq!(tools, ["get_issue", "get_issue"]);

    // Its pull request text fixes it; the title is its own.
    std::fs::write(task.worktree_path.join("notes.txt"), "one\n").expect("writes");
    core.task_commit(
        "demo",
        "fix-login",
        "feat: notes\n\nWhy notes.",
        false,
        &hooks::discard,
    )
    .await
    .expect("commits");
    let draft = core
        .task_pull_draft("demo", "fix-login")
        .await
        .expect("drafts");
    assert_eq!(draft.title, "feat: notes");
    assert_eq!(draft.body, "Why notes.\n\nFixes BON-12");
    drop(fx);
}

#[tokio::test]
async fn a_linear_list_follows_its_pages_and_says_when_none_held_its_state() {
    let (_gh, core, server, _fx) = trackers().await;
    core.issue_source_set("demo", &linear_team("BON"))
        .expect("sets");
    let page = |issues: Value, cursor: Option<&str>| json!({"issues": issues, "cursor": cursor, "hasNextPage": cursor.is_some()});
    let issue = |key: &str, kind: &str, at: &str| json!({"identifier": key, "title": key, "statusType": kind, "updatedAt": at});
    let tool = "list_issues";
    let first = json!([
        issue("BON-20", "started", "2026-11-25T00:00:00Z"),
        issue("BON-19", "completed", "2026-11-24T00:00:00Z")
    ]);
    server.answers(Tracker::Linear, tool, Ok(page(first, Some("c2"))));
    let second = json!([issue("BON-9", "canceled", "2026-11-01T00:00:00Z")]);
    server.answers(Tracker::Linear, tool, Ok(page(second, None)));
    let closed = IssueFilter {
        state: IssueState::Closed,
        ..IssueFilter::default()
    };
    let listed = core.project_issues("demo", &closed).await.expect("lists");
    let keys: Vec<&str> = listed
        .issues
        .iter()
        .filter_map(|i| i.key.as_deref())
        .collect();
    assert_eq!(keys, ["BON-19", "BON-9"], "both pages, the closed ones");
    assert_eq!(listed.total, None);
    let asked = server.asked();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0].1.get("cursor"), None);
    assert_eq!(asked[1].1["cursor"], "c2");

    // Filled before the answer ends: no page more is asked.
    let both_open = json!([
        issue("BON-20", "started", "2026-11-25T00:00:00Z"),
        issue("BON-21", "started", "2026-11-26T00:00:00Z")
    ]);
    server.only(Tracker::Linear, tool, Ok(page(both_open, Some("c2"))));
    let one = IssueFilter {
        limit: 1,
        ..IssueFilter::default()
    };
    let listed = core.project_issues("demo", &one).await.expect("lists");
    assert_eq!(listed.issues.len(), 1);
    assert_eq!(server.asked().len(), 1);

    // None of the pages it may ask holds a closed one: said in words, never as all there is.
    let open = json!([issue("BON-20", "started", "2026-11-25T00:00:00Z")]);
    server.only(Tracker::Linear, tool, Ok(page(open, Some("c9"))));
    let listed = core.project_issues("demo", &closed).await.expect("lists");
    assert_eq!(listed.issues, Vec::new());
    let why = listed.unavailable.expect("says why");
    assert!(
        why.contains("in 4 pages") && why.contains("closed"),
        "{why}"
    );
    assert_eq!(server.asked().len(), 4);
}

#[tokio::test]
async fn a_key_names_an_issue_of_the_tracker_the_repository_reads() {
    let (_gh, core, _server, _fx) = trackers().await;
    let on_github = core.tracker_issue_of("demo", "ENG-7");
    assert!(
        matches!(&on_github, Err(Error::Issue(why)) if why.contains("on GitHub")),
        "{on_github:?}"
    );
    core.issue_source_set("demo", &linear_team("ENG"))
        .expect("sets");
    assert_eq!(
        core.tracker_issue_of("demo", " eng-7 ").expect("Linear's"),
        TrackerIssue {
            tracker: Tracker::Linear,
            key: "ENG-7".to_string(),
        }
    );
    assert!(matches!(
        core.tracker_issue_of("demo", "seven"),
        Err(Error::Issue(_))
    ));
    // A task for another tracker's issue is refused before anything is made.
    let core = Arc::new(core);
    let options = NewTaskOptions {
        tracker_issue: Some(TrackerIssue {
            tracker: Tracker::Jira,
            key: "ENG-7".to_string(),
        }),
        ..NewTaskOptions::default()
    };
    let first = FirstSession {
        prompt: "Fix it".to_string(),
        ..FirstSession::default()
    };
    let start = core
        .task_start(
            "demo",
            "wrong",
            options,
            first,
            Auth::Subscription,
            &hooks::discard,
        )
        .await;
    assert!(
        matches!(&start, Err(Error::Issue(why)) if why.contains("come from Linear")),
        "{:?}",
        start.err()
    );
    assert!(core.task("demo", "wrong").is_err());
}

#[tokio::test]
async fn a_jira_tasks_issue_is_read_on_the_site_its_repository_names() {
    let (_gh, core, server, _fx) = trackers().await;
    core.issue_source_set("demo", &jira_project("TEAM"))
        .expect("sets");
    let options = NewTaskOptions {
        tracker_issue: Some(TrackerIssue {
            tracker: Tracker::Jira,
            key: "TEAM-7".to_string(),
        }),
        ..NewTaskOptions::default()
    };
    core.task_new("demo", "export", options, &hooks::discard)
        .await
        .expect("makes the task");
    server.answers(
        Tracker::Jira,
        "getJiraIssue",
        Ok(json!({"key": "TEAM-7", "fields": {"summary": "Export fails"}})),
    );
    let issue = core.task_issue("demo", "export").await.expect("reads");
    assert_eq!(issue.expect("has one").title, "Export fails");
    let asked = server.asked();
    assert_eq!(asked.len(), 1, "the issue alone: {asked:?}");
    assert_eq!(
        (asked[0].0.as_str(), &asked[0].1["cloudId"]),
        ("getJiraIssue", &json!("example.atlassian.net"))
    );
    // Once its repository reads no Jira site, there is none to read it on.
    core.issue_source_set("demo", &IssueSource::Github)
        .expect("sets");
    let read = core.task_issue("demo", "export").await;
    assert!(
        matches!(&read, Err(Error::Issue(why)) if why.contains("no longer read from a Jira site")),
        "{read:?}"
    );
}

#[tokio::test]
async fn a_jira_tasks_pull_request_names_its_key_in_the_title_and_the_description() {
    let (_gh, core, _fx) = scene().await;
    core.issue_source_set("demo", &jira_project("TEAM"))
        .expect("sets");
    let options = NewTaskOptions {
        tracker_issue: Some(TrackerIssue {
            tracker: Tracker::Jira,
            key: "TEAM-7".to_string(),
        }),
        ..NewTaskOptions::default()
    };
    let task = core
        .task_new("demo", "export", options, &hooks::discard)
        .await
        .expect("makes the task");
    std::fs::write(task.worktree_path.join("notes.txt"), "one\n").expect("writes");
    core.task_commit(
        "demo",
        "export",
        "feat: notes\n\nWhy notes.",
        false,
        &hooks::discard,
    )
    .await
    .expect("commits");
    let draft = core
        .task_pull_draft("demo", "export")
        .await
        .expect("drafts");
    assert_eq!(draft.title, "feat: notes (TEAM-7)");
    assert_eq!(draft.body, "Why notes.\n\nJira: TEAM-7");
    let session = core
        .session_new("demo", "export", &SessionOptions::default())
        .expect("new");
    let written = core
        .task_pull_message("demo", "export", Some(session.id))
        .await
        .expect("written");
    // The writer was told, and its title has the key although it left it out. Its text names
    // the key already (it shows what it was told), so no line is added.
    assert!(
        written
            .body
            .contains("This branch is for Jira issue TEAM-7: name the key in the title."),
        "{}",
        written.body
    );
    assert_eq!(written.title, "feat: add notes (TEAM-7)");
    assert!(!written.body.contains("Jira: TEAM-7"), "{}", written.body);
}
