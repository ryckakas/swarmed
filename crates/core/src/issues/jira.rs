//! A Jira site's issues, read through Atlassian's MCP server with Swarmed's sign-in
//! (`trackers.rs`).
//!
//! - **A list** is `searchJiraIssuesUsingJql`, with the site as `cloudId`, the JQL [`jql_for`]
//!   builds, the fields a list shows, and pages of at most 100 followed by the answer's
//!   `nextPageToken`, or its issues' `pageInfo.endCursor`, up to the filter's limit. The JQL is
//!   the project (`project = "TEAM"`) or the saved JQL in brackets, then the state
//!   (`statusCategory != Done`, `= Done` for closed), the user's own (`assignee =
//!   currentUser()`, `reporter = currentUser()`), the words typed (`text ~ "..."`, quotes and
//!   backslashes escaped), and the latest changed first, as Jira orders them. Jira cannot
//!   search for the issues that mention the user: the list says so instead.
//! - **An issue** is `getJiraIssue` (its `evidence` view, which has the description), and its
//!   comments `listJiraIssueComments`, oldest first, at most 100; a task's issue, read for its
//!   panel, is `getJiraIssue` alone.
//! - **Bodies come as Markdown**, asked with `responseContentFormat: markdown`, or as HTML when
//!   Markdown cannot hold them (Atlassian decides per issue): passed on as they are, and drawn
//!   as any issue's, as untrusted Markdown.
//! - **Only this module knows these tools**, and Atlassian changes their names and answers
//!   without notice. An answer comes bare or under `data`, its issues as a list or as a
//!   connection's `nodes` (`{"issues": {"nodes": [...], "pageInfo": {...}}}`), and
//!   `getJiraIssue`'s one issue bare, under `issue` or as the first of such issues: each is read.
//!   An answer without the issues, or an issue without its key, is said to be one Swarmed
//!   cannot read, naming the tool. The rest is read as far as it goes
//!   (`answers.rs`). An issue's address is `https://<site>/browse/<KEY>`; its times RFC 3339, in
//!   UTC.
//! - **The user's own**: an issue is marked assigned to the user only in a list of those
//!   assigned to them, and opened by them only in a list of those they opened. A list counts no
//!   comments and says no total.

use serde_json::{Value, json};

use super::answers::{labels_at, list_in, person_at, text_at, when};
use super::source::key_number;
use super::{
    Issue, IssueComment, IssueDetail, IssueFilter, IssueList, IssueState, IssueWho, limit_of,
    not_listed, not_read, unreadable,
};
use crate::issues::Tracker;
use crate::{Core, Result};

/// The fields a list shows.
const LIST_FIELDS: [&str; 7] = [
    "summary", "status", "assignee", "reporter", "labels", "created", "updated",
];

/// The most issues one page of a search holds.
const PAGE: u32 = 100;

/// The issues a Jira source holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope<'a> {
    /// A project's, by its key.
    Project(&'a str),
    /// Those a saved JQL picks.
    Jql(&'a str),
}

impl<'a> Scope<'a> {
    /// The scope a Jira source names: its project, else its JQL; `None` for neither.
    pub(super) fn of(project: Option<&'a str>, jql: Option<&'a str>) -> Option<Self> {
        project.map(Self::Project).or_else(|| jql.map(Self::Jql))
    }
}

/// `text` as a JQL string, in double quotes, its quotes and backslashes escaped and its line
/// breaks made spaces.
fn quoted(text: &str) -> String {
    let mut quoted = String::from('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                quoted.push('\\');
                quoted.push(c);
            }
            c if c.is_control() => quoted.push(' '),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// The JQL that picks the issues of `scope` that `filter` picks, the latest changed first, or
/// why Jira cannot pick them.
pub(super) fn jql_for(
    scope: Scope<'_>,
    filter: &IssueFilter,
) -> std::result::Result<String, String> {
    let mut parts = vec![match scope {
        Scope::Project(project) => format!("project = {}", quoted(project)),
        Scope::Jql(jql) => format!("({jql})"),
    }];
    parts.push(
        match filter.state {
            IssueState::Open => "statusCategory != Done",
            IssueState::Closed => "statusCategory = Done",
        }
        .to_string(),
    );
    match filter.who {
        IssueWho::Anyone => {}
        IssueWho::Assigned => parts.push("assignee = currentUser()".to_string()),
        IssueWho::Authored => parts.push("reporter = currentUser()".to_string()),
        IssueWho::Mentioned => {
            return Err(
                "Jira cannot search for the issues that mention you: choose all \
                        issues, those assigned to you or those you opened"
                    .to_string(),
            );
        }
    }
    let words = filter.search.trim();
    if !words.is_empty() {
        parts.push(format!("text ~ {}", quoted(words)));
    }
    Ok(format!("{} ORDER BY updated DESC", parts.join(" AND ")))
}

/// What `searchJiraIssuesUsingJql` is asked for a page of at most `most` issues `jql` picks on
/// `site`, after the page `token` names.
fn search_args(site: &str, jql: &str, most: u32, token: Option<&str>) -> Value {
    let mut args = json!({
        "cloudId": site,
        "jql": jql,
        "fields": LIST_FIELDS,
        "maxResults": most.clamp(1, PAGE),
        "responseContentFormat": "markdown",
    });
    if let Some(token) = token {
        args["nextPageToken"] = Value::from(token);
    }
    args
}

/// Whether a status, as Jira gives it, is one of the Done category: by its category's key, or
/// by its name when no category is given.
fn done(status: Option<&Value>) -> bool {
    let Some(status) = status else {
        return false;
    };
    let category = status
        .pointer("/statusCategory/key")
        .or_else(|| status.get("statusCategory"))
        .and_then(Value::as_str);
    if let Some(category) = category {
        return category.eq_ignore_ascii_case("done");
    }
    let name = status.as_str().or_else(|| status.get("name")?.as_str());
    name.is_some_and(|name| ["done", "closed", "resolved"].contains(&name.to_lowercase().as_str()))
}

/// An issue of `site` as Jira gives it (`{key, fields: {...}}`, or its fields beside its key),
/// or `None` without a key.
fn issue_of(raw: &Value, site: &str) -> Option<Issue> {
    let key = text_at(raw, &["key"])?.to_uppercase();
    let fields = raw.get("fields").unwrap_or(raw);
    let assignee = person_at(fields, &["assignee"]);
    Some(Issue {
        number: key_number(&key),
        url: format!("https://{site}/browse/{key}"),
        title: text_at(fields, &["summary"]).unwrap_or_default(),
        state: if done(fields.get("status")) {
            IssueState::Closed
        } else {
            IssueState::Open
        },
        labels: labels_at(fields, "labels"),
        assignees: (!assignee.is_empty())
            .then_some(assignee)
            .into_iter()
            .collect(),
        author: person_at(fields, &["reporter", "creator"]),
        updated_at: when(text_at(fields, &["updated"])),
        assigned_to_me: false,
        opened_by_me: false,
        comment_count: None,
        key: Some(key),
    })
}

/// What an answer says: under `data`, where Atlassian wraps it, else the answer itself.
fn body(answer: &Value) -> &Value {
    answer
        .get("data")
        .filter(|data| data.is_object())
        .unwrap_or(answer)
}

/// The issues an answer holds under `issues`: a list, or a connection's `nodes`.
fn issues_in(answer: &Value) -> Option<&Vec<Value>> {
    let answer = body(answer);
    list_in(answer, &["issues"]).or_else(|| list_in(answer.get("issues")?, &["nodes"]))
}

/// The token of the page after a search's: its `nextPageToken`, or its issues'
/// `pageInfo.endCursor`; `None` when `isLast` or `hasNextPage` says this page is the last.
fn next_token(answer: &Value) -> Option<String> {
    let answer = body(answer);
    let paged = answer.pointer("/issues/pageInfo");
    let flag = |at: Option<&Value>, key: &str| at?.get(key)?.as_bool();
    if flag(Some(answer), "isLast") == Some(true) || flag(paged, "hasNextPage") == Some(false) {
        return None;
    }
    text_at(answer, &["nextPageToken"]).or_else(|| text_at(paged?, &["endCursor"]))
}

/// The issue `getJiraIssue` answered: under `issue`, the first of its `issues`, or the answer
/// itself.
fn issue_in(answer: &Value) -> &Value {
    let answer = body(answer);
    let first = || issues_in(answer)?.first();
    answer.get("issue").or_else(first).unwrap_or(answer)
}

/// A page of a search: its issues, marked as the user's under `filter`, and the token of the
/// next page, if there is one; `None` for an answer without its issues, or one without a key.
fn page_of(
    answer: &Value,
    site: &str,
    filter: &IssueFilter,
) -> Option<(Vec<Issue>, Option<String>)> {
    let raw = issues_in(answer)?;
    let mark = |mut issue: Issue| {
        issue.assigned_to_me = filter.who == IssueWho::Assigned;
        issue.opened_by_me = filter.who == IssueWho::Authored;
        // The JQL picked them by their state.
        issue.state = filter.state;
        issue
    };
    let issues: Option<Vec<Issue>> = raw
        .iter()
        .map(|raw| issue_of(raw, site).map(mark))
        .collect();
    Some((issues?, next_token(answer)))
}

/// The comments `listJiraIssueComments` answered, oldest first; `None` for another shape.
fn comments_of(answer: &Value) -> Option<Vec<IssueComment>> {
    let raw = list_in(body(answer), &["comments", "values"])?;
    let comment = |raw: &Value| IssueComment {
        author: person_at(raw, &["author"]),
        body: text_at(raw, &["body", "renderedBody"]).unwrap_or_default(),
        created_at: when(text_at(raw, &["created"])),
        hidden: None,
    };
    Some(raw.iter().map(comment).collect())
}

/// The issues of `scope` on `site` that `filter` picks, the latest changed first; or none, and
/// why: not signed in, the tracker's own words, a filter Jira cannot pick by, or an answer
/// Swarmed cannot read.
pub(super) async fn list(
    core: &Core,
    site: &str,
    scope: Option<Scope<'_>>,
    filter: &IssueFilter,
) -> IssueList {
    let jql = scope.ok_or_else(|| "a Jira source names no project".to_string());
    let jql = match jql.and_then(|scope| jql_for(scope, filter)) {
        Ok(jql) => jql,
        Err(why) => return IssueList::none(why),
    };
    let want = usize::try_from(limit_of(filter)).unwrap_or(usize::MAX);
    let mut issues: Vec<Issue> = Vec::new();
    let mut token: Option<String> = None;
    while issues.len() < want {
        let most = u32::try_from(want - issues.len()).unwrap_or(PAGE);
        let args = search_args(site, &jql, most, token.as_deref());
        let tool = "searchJiraIssuesUsingJql";
        let answer = match core.tracker_call(Tracker::Jira, tool, args).await {
            Ok(answer) => answer,
            Err(failed) => return not_listed(Tracker::Jira, failed),
        };
        let Some((page, next)) = page_of(&answer, site, filter) else {
            return IssueList::none(unreadable(Tracker::Jira, tool));
        };
        let empty = page.is_empty();
        issues.extend(page);
        token = next.filter(|_| !empty);
        if token.is_none() {
            break;
        }
    }
    issues.truncate(want);
    IssueList::listed(issues)
}

/// The tool that reads one issue.
const GET: &str = "getJiraIssue";

/// What `getJiraIssue` answers for issue `key` of `site`, in its evidence view, which has the
/// description.
async fn got(core: &Core, site: &str, key: &str) -> Result<Value> {
    let args = json!({
        "cloudId": site,
        "issueIdOrKey": key,
        "view": "evidence",
        "responseContentFormat": "markdown",
    });
    let answer = core.tracker_call(Tracker::Jira, GET, args).await;
    answer.map_err(|failed| not_read(Tracker::Jira, failed))
}

/// Issue `key` of `site` without its comments: what a task's panel shows of it. Refused with
/// the reason when it cannot be read.
pub(super) async fn one(core: &Core, site: &str, key: &str) -> Result<Issue> {
    let answer = got(core, site, key).await?;
    issue_of(issue_in(&answer), site).ok_or_else(|| super::refused(unreadable(Tracker::Jira, GET)))
}

/// Issue `key` of `site` read whole, with its comments, oldest first. Refused with the reason
/// when it cannot be read.
pub(super) async fn read(core: &Core, site: &str, key: &str) -> Result<IssueDetail> {
    let answer = got(core, site, key).await?;
    let raw = issue_in(&answer);
    let issue =
        issue_of(raw, site).ok_or_else(|| super::refused(unreadable(Tracker::Jira, GET)))?;
    let fields = raw.get("fields").unwrap_or(raw);
    let body = text_at(fields, &["description"]).unwrap_or_default();
    let created_at = when(text_at(fields, &["created"]));
    let tool = "listJiraIssueComments";
    let args = json!({
        "cloudId": site,
        "issueIdOrKey": key,
        "maxResults": PAGE,
        "orderBy": "created",
        "responseContentFormat": "markdown",
    });
    let answer = core
        .tracker_call(Tracker::Jira, tool, args)
        .await
        .map_err(|failed| not_read(Tracker::Jira, failed))?;
    let comments =
        comments_of(&answer).ok_or_else(|| super::refused(unreadable(Tracker::Jira, tool)))?;
    let mut issue = issue;
    issue.comment_count = u32::try_from(comments.len()).ok();
    Ok(IssueDetail {
        issue,
        created_at,
        body,
        comments,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filter_becomes_jql() {
        let plain = jql_for(Scope::Project("TEAM"), &IssueFilter::default()).expect("jql");
        assert_eq!(
            plain,
            r#"project = "TEAM" AND statusCategory != Done ORDER BY updated DESC"#
        );
        let mine = IssueFilter {
            who: IssueWho::Assigned,
            state: IssueState::Closed,
            search: r#" login "loops" \ "#.to_string(),
            limit: 10,
        };
        let jql = jql_for(Scope::Jql("project = A OR labels = ui"), &mine).expect("jql");
        assert_eq!(
            jql,
            r#"(project = A OR labels = ui) AND statusCategory = Done AND assignee = currentUser() AND text ~ "login \"loops\" \\" ORDER BY updated DESC"#
        );
        let authored = IssueFilter {
            who: IssueWho::Authored,
            ..IssueFilter::default()
        };
        let jql = jql_for(Scope::Project("TEAM"), &authored).expect("jql");
        assert!(jql.contains(" AND reporter = currentUser() "), "{jql}");
        let mentioned = IssueFilter {
            who: IssueWho::Mentioned,
            ..IssueFilter::default()
        };
        assert!(jql_for(Scope::Project("TEAM"), &mentioned).is_err());
        assert_eq!(Scope::of(None, Some("x")), Some(Scope::Jql("x")));
        assert_eq!(Scope::of(None, None), None);
    }

    #[test]
    fn a_search_is_asked_a_page_at_a_time() {
        let first = search_args("example.atlassian.net", "project = \"T\"", 250, None);
        assert_eq!(first["cloudId"], "example.atlassian.net");
        assert_eq!(first["maxResults"], 100);
        assert_eq!(first["responseContentFormat"], "markdown");
        assert_eq!(first["fields"][0], "summary");
        assert!(first.get("nextPageToken").is_none());
        let next = search_args("example.atlassian.net", "x", 7, Some("t2"));
        assert_eq!(
            (next["maxResults"].as_u64(), next["nextPageToken"].as_str()),
            (Some(7), Some("t2"))
        );
    }

    #[test]
    fn a_page_and_an_issue_are_read_as_far_as_they_go() {
        let answer = json!({"issues": [
            {"key": "team-7", "id": "10007", "fields": {"summary": "Export fails",
                "status": {"name": "To Do", "statusCategory": {"key": "new"}},
                "assignee": {"displayName": "Ada Example"}, "reporter": {"displayName": "Bob Example"},
                "labels": ["export"], "updated": "2026-11-21T10:00:00.000+0100"}},
            {"key": "TEAM-9", "fields": {"summary": "Bare"}}
        ], "nextPageToken": "p2", "isLast": false});
        let mine = IssueFilter {
            who: IssueWho::Authored,
            ..IssueFilter::default()
        };
        let (issues, next) = page_of(&answer, "example.atlassian.net", &mine).expect("reads");
        assert_eq!(next.as_deref(), Some("p2"));
        let export = &issues[0];
        assert_eq!((export.key.as_deref(), export.number), (Some("TEAM-7"), 7));
        assert_eq!(export.url, "https://example.atlassian.net/browse/TEAM-7");
        assert_eq!(export.updated_at, "2026-11-21T09:00:00Z");
        assert_eq!(
            (export.assignees.as_slice(), export.author.as_str()),
            (&["Ada Example".to_string()][..], "Bob Example")
        );
        assert!(
            issues
                .iter()
                .all(|issue| issue.opened_by_me && !issue.assigned_to_me)
        );
        assert_eq!(issues[1].author, "");
        let last = json!({"issues": [], "nextPageToken": "p3", "isLast": true});
        assert_eq!(page_of(&last, "s", &mine), Some((Vec::new(), None)));
        // Without its issues, or an issue without its key: not an answer Swarmed reads.
        assert_eq!(page_of(&json!({"errorMessages": ["no"]}), "s", &mine), None);
        assert_eq!(
            page_of(&json!({"issues": [{"fields": {}}]}), "s", &mine),
            None
        );
        // One issue's state is its own.
        let read = issue_of(
            &json!({"key": "T-1", "fields": {"status": {"statusCategory": {"key": "done"}}}}),
            "s",
        );
        assert_eq!(read.map(|issue| issue.state), Some(IssueState::Closed));
        assert!(done(Some(&json!("Resolved"))));
        assert!(!done(Some(&json!({"name": "In Review"}))));
    }

    #[test]
    fn atlassians_connection_shaped_answers_are_read() {
        // A search, as Atlassian's server answers it now.
        let answer = json!({"issues": {"nodes": [
            {"id": "1", "key": "PM-7", "fields": {"summary": "Export fails",
                "status": {"name": "Open", "statusCategory": {"key": "new"}}},
             "webUrl": "https://example.atlassian.net/browse/PM-7"}
        ], "pageInfo": {"hasNextPage": true, "endCursor": "c2"}}});
        let filter = IssueFilter::default();
        let (issues, next) = page_of(&answer, "example.atlassian.net", &filter).expect("reads");
        assert_eq!(issues[0].key.as_deref(), Some("PM-7"));
        assert_eq!(issues[0].title, "Export fails");
        assert_eq!(next.as_deref(), Some("c2"));
        let last = json!({"issues": {"nodes": [],
            "pageInfo": {"hasNextPage": false, "endCursor": "c3"}}});
        assert_eq!(page_of(&last, "s", &filter), Some((Vec::new(), None)));
        assert_eq!(
            page_of(&json!({"data": {"issues": []}}), "s", &filter),
            Some((Vec::new(), None))
        );
        // One issue: the first of such issues, under `issue`, or the answer itself.
        let one = json!({"issues": {"nodes": [{"key": "PM-8", "fields": {"summary": "One"}}]}});
        assert_eq!(issue_in(&one)["key"], "PM-8");
        assert_eq!(issue_in(&json!({"issue": {"key": "PM-9"}}))["key"], "PM-9");
        assert_eq!(issue_in(&json!({"key": "PM-10"}))["key"], "PM-10");
        // Comments, under `data`.
        let comments = json!({"data": {"comments": [
            {"author": {"displayName": "Ada Example"}, "body": "Seen it",
             "created": "2026-12-15T16:29+0100"}
        ], "isLast": true}});
        let read = comments_of(&comments).expect("reads");
        assert_eq!(
            (read[0].author.as_str(), read[0].body.as_str()),
            ("Ada Example", "Seen it")
        );
        // Comments come to the minute.
        assert_eq!(read[0].created_at, "2026-12-15T15:29:00Z");
    }

    #[test]
    fn comments_are_read_with_their_bodies_as_given() {
        let answer = json!({"comments": [
            {"author": {"displayName": "Ada Example"}, "created": "2026-11-02T09:00:00.000+0000",
             "body": "Seen it **too**"},
            {"author": null, "body": "<p>As HTML</p>"}
        ], "total": 2, "isLast": true});
        let comments = comments_of(&answer).expect("reads");
        assert_eq!(comments[0].author, "Ada Example");
        assert_eq!(comments[0].body, "Seen it **too**");
        assert_eq!(comments[0].created_at, "2026-11-02T09:00:00Z");
        assert_eq!(comments[1].body, "<p>As HTML</p>");
        assert_eq!(comments_of(&json!("none")), None);
    }
}
