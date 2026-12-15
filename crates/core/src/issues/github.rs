//! A repository's GitHub issues, as the user's own `gh` reports them.
//!
//! Swarmed holds no GitHub token: it asks `gh` in the repository and shows what that says.
//! Without `gh`, or in a repository that is not on GitHub, a repository has no issues to list,
//! and the list says why instead of failing, as a task without a pull request is no error
//! (`pulls.rs`).
//!
//! Each issue listed or read says whether it is the user's own: assigned to them, or opened by
//! them. That takes the user's login, which `gh api user` says once per run, when an issue is
//! first asked for (`Core::github_login`, shared with the follower and the watches), never on a
//! timer. Logins are compared whatever their case, as GitHub's are. Without a login (no `gh`,
//! signed out, not on GitHub) no issue is the user's, and nothing fails for it.
//!
//! A list says how many comments each issue has, and how many issues its filter picks in all,
//! beyond the most it holds; both are asked of GitHub in one query after the list, and when
//! that fails the list is shown without them (`counts.rs`).

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{
    Issue, IssueComment, IssueDetail, IssueFilter, IssueList, IssueState, IssueWho, counts,
    limit_of, ordered, refused,
};
use crate::agent_setup::find_program;
use crate::merging::gh_words;
use crate::pulls::{GhFailed, ask_gh};
use crate::reviews::GitHubRepo;
use crate::{Core, Result};

/// What `gh issue list` is asked for, and `gh issue view` for a task's issue.
///
/// Never `comments`, which reads what every comment says only for a list to count them: the
/// counts are asked for alone (`counts.rs`).
const LIST_FIELDS: &str = "number,title,state,labels,assignees,author,updatedAt,url";

/// What `gh issue view` is asked for when an issue is read whole.
const VIEW_FIELDS: &str =
    "number,title,state,labels,assignees,author,updatedAt,url,body,comments,createdAt";

/// Why there is no `gh` to ask.
const NO_GH: &str = "the GitHub CLI `gh` is not installed: https://cli.github.com";

#[derive(Debug, Deserialize)]
struct RawLogin {
    #[serde(default)]
    login: String,
}

#[derive(Debug, Deserialize)]
struct RawLabel {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawIssue {
    number: u64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    labels: Vec<RawLabel>,
    #[serde(default)]
    assignees: Vec<RawLogin>,
    #[serde(default)]
    author: Option<RawLogin>,
    #[serde(default)]
    updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawComment {
    #[serde(default)]
    author: Option<RawLogin>,
    #[serde(default)]
    body: String,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    is_minimized: bool,
    #[serde(default)]
    minimized_reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawDetail {
    #[serde(flatten)]
    issue: RawIssue,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    comments: Vec<RawComment>,
}

fn login(raw: Option<RawLogin>) -> String {
    raw.map_or_default(|raw| raw.login)
}

fn issue(raw: RawIssue) -> Issue {
    Issue {
        number: raw.number,
        // GitHub's issues are named by their number.
        key: None,
        title: raw.title,
        // GitHub has no state but these two.
        state: if raw.state == "CLOSED" {
            IssueState::Closed
        } else {
            IssueState::Open
        },
        url: raw.url,
        labels: raw.labels.into_iter().map(|label| label.name).collect(),
        assignees: raw.assignees.into_iter().map(|raw| raw.login).collect(),
        author: login(raw.author),
        updated_at: raw.updated_at,
        // Told apart once the user's login is known (`mark_mine`).
        assigned_to_me: false,
        opened_by_me: false,
        // Counted for a list (`count_comments`), or read whole for one issue.
        comment_count: None,
    }
}

/// Marks `issue` as the user's where it is, whose login is `me`: assigned to them, opened by
/// them. GitHub's logins are the same whatever their case.
fn mark_mine(issue: &mut Issue, me: &str) {
    let mine = |login: &str| !login.is_empty() && login.eq_ignore_ascii_case(me);
    issue.assigned_to_me = issue.assignees.iter().any(|login| mine(login));
    issue.opened_by_me = mine(&issue.author);
}

fn comment(raw: RawComment) -> IssueComment {
    let hidden = raw.is_minimized.then(|| {
        let reason = raw.minimized_reason.to_lowercase().replace('_', " ");
        if reason.is_empty() {
            "hidden".to_string()
        } else {
            reason
        }
    });
    IssueComment {
        author: login(raw.author),
        body: if hidden.is_some() {
            String::new()
        } else {
            raw.body
        },
        created_at: raw.created_at,
        hidden,
    }
}

/// Reads what `gh issue list --json` printed.
fn parse_list(json: &str) -> Result<Vec<Issue>> {
    let raw: Vec<RawIssue> = serde_json::from_str(json)?;
    Ok(raw.into_iter().map(issue).collect())
}

/// Reads what `gh issue view --json` printed, asked for [`LIST_FIELDS`].
fn parse_one(json: &str) -> Result<Issue> {
    Ok(issue(serde_json::from_str(json)?))
}

/// Reads what `gh issue view --json` printed, asked for [`VIEW_FIELDS`].
fn parse_detail(json: &str) -> Result<IssueDetail> {
    let raw: RawDetail = serde_json::from_str(json)?;
    let comments: Vec<IssueComment> = raw.comments.into_iter().map(comment).collect();
    let mut issue = issue(raw.issue);
    issue.comment_count = u32::try_from(comments.len()).ok();
    Ok(IssueDetail {
        issue,
        created_at: raw.created_at,
        body: raw.body,
        comments,
    })
}

/// What `gh` is asked to list the issues `filter` picks.
fn list_args(filter: &IssueFilter) -> Vec<String> {
    let limit = limit_of(filter);
    let mut args: Vec<String> = ["issue", "list", "--json", LIST_FIELDS, "--state"]
        .map(String::from)
        .into();
    args.push(filter.state.name().to_string());
    args.extend(["--limit".to_string(), limit.to_string()]);
    let who = match filter.who {
        IssueWho::Anyone => None,
        IssueWho::Assigned => Some("--assignee"),
        IssueWho::Authored => Some("--author"),
        IssueWho::Mentioned => Some("--mention"),
    };
    if let Some(who) = who {
        args.extend([who.to_string(), "@me".to_string()]);
    }
    let words = filter.search.trim();
    if !words.is_empty() {
        // In one piece, so that words starting with a dash (`-label:bug`) are never taken
        // for an option of `gh`'s.
        args.push(format!("--search={words}"));
    }
    args
}

impl Core {
    /// The GitHub issues of the repository at `repo` that `filter` picks, as
    /// [`Core::project_issues`] lists them: through the user's own `gh`, the latest changed
    /// first, those that are the user's own marked so; empty and saying why when they cannot
    /// be asked for.
    pub(super) async fn github_issues(
        &self,
        repo: &Path,
        filter: &IssueFilter,
    ) -> Result<IssueList> {
        let Some(gh) = find_program("gh", &self.tool_dirs) else {
            return Ok(IssueList::none(NO_GH.to_string()));
        };
        let args = list_args(filter);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        match ask_gh(&gh, repo, &args).await {
            Ok(printed) => {
                let mut issues = ordered(parse_list(&printed)?);
                self.mark_own(&gh, repo, &mut issues).await;
                let total = count_comments(&gh, repo, filter, &mut issues).await;
                Ok(IssueList {
                    total,
                    ..IssueList::listed(issues)
                })
            }
            Err(GhFailed(said)) => Ok(IssueList::none(gh_words(&said))),
        }
    }

    /// GitHub issue `number` of the repository at `repo`, read whole with its comments through
    /// the user's own `gh`. Refused with the reason when it cannot be read: no `gh`, no such
    /// issue, or whatever `gh` says.
    pub(super) async fn github_issue(&self, repo: &Path, number: u64) -> Result<IssueDetail> {
        let gh = self.issue_gh()?;
        let printed = ask_issue(&gh, repo, number, VIEW_FIELDS).await?;
        let mut detail = parse_detail(&printed)?;
        self.mark_own(&gh, repo, std::slice::from_mut(&mut detail.issue))
            .await;
        Ok(detail)
    }

    /// GitHub issue `number` of the repository at `repo`, read now without its comments: its
    /// title, and whether it is still open. Refused with the reason when it cannot be read.
    pub(super) async fn github_one(&self, repo: &Path, number: u64) -> Result<Issue> {
        let gh = self.issue_gh()?;
        let printed = ask_issue(&gh, repo, number, LIST_FIELDS).await?;
        let mut issue = parse_one(&printed)?;
        self.mark_own(&gh, repo, std::slice::from_mut(&mut issue))
            .await;
        Ok(issue)
    }

    /// The user's `gh`, to read an issue with, or why there is none.
    fn issue_gh(&self) -> Result<PathBuf> {
        find_program("gh", &self.tool_dirs).ok_or_else(|| refused(NO_GH))
    }

    /// Marks those of `issues` that are the user's, by their login as `gh` says it in `repo`.
    /// The login is asked for only when there is an issue to mark, and once per run; without
    /// it (signed out, say) none is marked.
    async fn mark_own(&self, gh: &Path, repo: &Path, issues: &mut [Issue]) {
        if issues.is_empty() {
            return;
        }
        let Some(me) = self.github_login(gh, repo).await else {
            return;
        };
        for issue in issues {
            mark_mine(issue, &me);
        }
    }
}

/// Counts the comments of `issues`, listed for `filter` in `repo`, in one query, and returns how
/// many issues `filter` picks in all. A list with fewer than it asked for holds them all, and
/// GitHub's search is asked only for a full one. Whatever cannot be read stays `None`, the
/// list as it is.
async fn count_comments(
    gh: &Path,
    repo: &Path,
    filter: &IssueFilter,
    issues: &mut [Issue],
) -> Option<u32> {
    let listed = u32::try_from(issues.len()).ok()?;
    let full = listed >= limit_of(filter);
    let known = (!full).then_some(listed);
    if issues.is_empty() {
        return known;
    }
    let Some(github) = issues
        .iter()
        .find_map(|issue| GitHubRepo::of_issue_url(&issue.url))
    else {
        return known;
    };
    let numbers: Vec<u64> = issues.iter().map(|issue| issue.number).collect();
    let owner = format!("owner={}", github.owner);
    let name = format!("name={}", github.name);
    let query = format!("query={}", counts::query(&numbers, full));
    let search = format!("search={}", counts::search(&github, filter));
    let mut graphql = vec!["graphql", "-f", &owner, "-f", &name, "-f", &query];
    if full {
        graphql.extend(["-f", &search]);
    }
    let args = github.api_args(&graphql);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let Ok(printed) = ask_gh(gh, repo, &args).await else {
        return known;
    };
    let Ok(counted) = counts::counted(&printed) else {
        return known;
    };
    for issue in issues {
        issue.comment_count = counted.comments.get(&issue.number).copied();
    }
    // Search's index can trail the list a little: never fewer than are listed.
    known.or_else(|| counted.total.map(|total| total.max(listed)))
}

/// What `gh issue view` printed of issue `number` in `repo`, asked for `fields`.
async fn ask_issue(gh: &Path, repo: &Path, number: u64, fields: &str) -> Result<String> {
    let number = number.to_string();
    let args = ["issue", "view", &number, "--json", fields];
    ask_gh(gh, repo, &args)
        .await
        .map_err(|GhFailed(said)| refused(gh_words(&said)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTED: &str = r#"[
        {"number": 12, "title": "Login loops", "state": "OPEN",
         "url": "https://github.com/o/r/issues/12", "updatedAt": "2026-11-20T10:00:00Z",
         "labels": [{"id": "L1", "name": "bug", "color": "d73a4a", "description": "x"}],
         "assignees": [{"id": "U1", "login": "ada", "name": "Ada"}],
         "author": {"id": "U2", "login": "bob", "name": "Bob", "is_bot": false}},
        {"number": 9, "title": "Old", "state": "CLOSED", "url": "u9",
         "updatedAt": "2026-11-22T08:00:00Z", "labels": [], "assignees": [], "author": null},
        {"number": 15, "title": "Newer, same moment", "state": "OPEN", "url": "u15",
         "updatedAt": "2026-11-20T10:00:00Z"}
    ]"#;

    #[test]
    fn what_gh_lists_is_read_and_put_in_order() {
        let issues = ordered(parse_list(LISTED).expect("parses"));
        let numbers: Vec<u64> = issues.iter().map(|issue| issue.number).collect();
        // The latest changed first; of two changed at once, the newer.
        assert_eq!(numbers, [9, 15, 12]);
        let login_loops = &issues[2];
        assert_eq!(login_loops.state, IssueState::Open);
        assert_eq!(login_loops.labels, ["bug"]);
        assert_eq!(login_loops.assignees, ["ada"]);
        assert_eq!(login_loops.author, "bob");
        // Named by its number alone.
        assert_eq!(login_loops.key, None);
        // An account that is gone has no login, and a field left out is empty.
        assert_eq!(issues[0].state, IssueState::Closed);
        assert_eq!(issues[0].author, "");
        assert_eq!(issues[1].labels, Vec::<String>::new());
        // Counted after, by a query of their own.
        assert!(issues.iter().all(|issue| issue.comment_count.is_none()));
        assert!(!LIST_FIELDS.contains("comments"));
        assert!(parse_list("no issues match your search").is_err());
    }

    #[test]
    fn the_users_own_issues_are_told_by_their_login_whatever_its_case() {
        let mut issues = parse_list(LISTED).expect("parses");
        // Not the user's until their login is known.
        assert!(
            issues
                .iter()
                .all(|issue| !issue.assigned_to_me && !issue.opened_by_me)
        );
        let marks = |issues: &[Issue]| -> Vec<(u64, bool, bool)> {
            let mark = |issue: &Issue| (issue.number, issue.assigned_to_me, issue.opened_by_me);
            issues.iter().map(mark).collect()
        };
        for issue in &mut issues {
            mark_mine(issue, "ADA");
        }
        assert_eq!(
            marks(&issues),
            [(12, true, false), (9, false, false), (15, false, false)]
        );
        for issue in &mut issues {
            mark_mine(issue, "Bob");
        }
        assert_eq!(
            marks(&issues),
            [(12, false, true), (9, false, false), (15, false, false)]
        );
        // An account that is gone is nobody's, the user's least of all.
        mark_mine(&mut issues[1], "");
        assert!(!issues[1].opened_by_me);
        // Read without the marks, or without a key: none is the user's, and it has no key.
        let older = r#"{"number": 3, "title": "t", "state": "open", "url": "u", "labels": [],
            "assignees": [], "author": "a", "updated_at": ""}"#;
        let older: Issue = serde_json::from_str(older).expect("reads");
        assert!(!older.assigned_to_me && !older.opened_by_me);
        assert_eq!(older.key, None);
    }

    #[test]
    fn an_issue_is_read_whole_and_a_hidden_comment_is_left_out() {
        let printed = r#"{"number": 12, "title": "Login loops", "state": "OPEN", "url": "u",
            "updatedAt": "2026-11-20T10:00:00Z", "createdAt": "2026-11-01T09:00:00Z",
            "body": "Steps:\n\n1. Log in\n<script>alert(1)</script>",
            "comments": [
                {"author": {"login": "ada"}, "body": "Same here", "createdAt": "2026-11-02T09:00:00Z",
                 "isMinimized": false, "minimizedReason": ""},
                {"author": {"login": "spammer"}, "body": "Buy now", "createdAt": "2026-11-03T09:00:00Z",
                 "isMinimized": true, "minimizedReason": "OFF_TOPIC"}
            ]}"#;
        let detail = parse_detail(printed).expect("parses");
        assert_eq!(detail.issue.number, 12);
        assert_eq!(detail.created_at, "2026-11-01T09:00:00Z");
        // Handed on as it is written: front ends draw it as text.
        assert!(detail.body.contains("<script>"));
        assert_eq!(detail.comments.len(), 2);
        // Read whole, its comments are counted as they are read, the hidden one too.
        assert_eq!(detail.issue.comment_count, Some(2));
        assert_eq!(detail.comments[0].body, "Same here");
        assert_eq!(detail.comments[0].hidden, None);
        assert_eq!(detail.comments[1].author, "spammer");
        assert_eq!(detail.comments[1].body, "");
        assert_eq!(detail.comments[1].hidden.as_deref(), Some("off topic"));
    }

    #[test]
    fn the_filter_becomes_what_gh_is_asked() {
        let plain = list_args(&IssueFilter::default());
        assert_eq!(
            plain,
            [
                "issue",
                "list",
                "--json",
                LIST_FIELDS,
                "--state",
                "open",
                "--limit",
                "50"
            ]
        );
        let mine = IssueFilter {
            who: IssueWho::Assigned,
            state: IssueState::Closed,
            search: "  -label:wontfix login ".to_string(),
            limit: 1000,
        };
        let asked = list_args(&mine);
        assert_eq!(
            asked[4..],
            [
                "--state",
                "closed",
                "--limit",
                "200",
                "--assignee",
                "@me",
                "--search=-label:wontfix login"
            ]
        );
        let who = |who: IssueWho| {
            let filter = IssueFilter {
                who,
                limit: 0,
                ..IssueFilter::default()
            };
            list_args(&filter)[7..].to_vec()
        };
        assert_eq!(who(IssueWho::Authored), ["1", "--author", "@me"]);
        assert_eq!(who(IssueWho::Mentioned), ["1", "--mention", "@me"]);
    }
}
