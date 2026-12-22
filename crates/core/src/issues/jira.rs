//! A Jira site's issues, read through Atlassian's MCP server with Swarmed's sign-in
//! (`trackers.rs`).
//!
//! - **A list** is `searchJiraIssuesUsingJql`, with the site as `cloudId`, the JQL [`jql_for`]
//!   builds, the fields a list shows, and pages of at most 100 followed by the answer's
//!   `nextPageToken`, or its issues' `pageInfo.endCursor`, up to the filter's limit. The JQL is
//!   the project (`project = "TEAM"`) or the saved JQL in brackets, then the state
//!   (`statusCategory != Done`, `= Done` for closed), the user's own (`assignee =
//!   currentUser()`, `reporter = currentUser()`), what was typed (below), and the latest
//!   changed first, as Jira orders them. Jira cannot search for the issues that mention the
//!   user: the list says so instead, before Jira is asked anything.
//! - **The words typed** go in one `text ~` clause, quotes and backslashes escaped, each word
//!   of letters and digits alone as a prefix (`text ~ "ephe* stac*"`): Jira's text search
//!   matches whole words, and takes a `*` only at a word's end. Any other word goes as typed,
//!   in its place among the others, since Jira's search reads its other characters as syntax;
//!   so do `AND`, `OR` and `NOT` in capitals, its operators (`or` is a word, made a prefix).
//! - **One key** (`team-123`), or an issue's address on the source's site
//!   (`https://<site>/browse/TEAM-123`, also under `/jira`, its query ignored), is picked by
//!   `issuekey = "TEAM-123"`, which the text search never matches. It is read first with
//!   `getJiraIssue`, because Jira refuses a JQL naming a key that does not exist or the user
//!   cannot see; one it cannot read is searched as text, which finds none without an error, as
//!   a word shaped like a key that is none (`utf-8`) should. Signed out, the list says so.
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
use url::Url;

use super::answers::{labels_at, list_in, person_at, text_at, when};
use super::source::{key_checked, key_number};
use super::{
    Issue, IssueComment, IssueDetail, IssueFilter, IssueList, IssueState, IssueWho, limit_of,
    not_listed, not_read, unreadable,
};
use crate::issues::Tracker;
use crate::trackers::TrackerFailed;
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

/// The key `words` name on `site`: one key, in any case, or an issue's address there
/// (`https://<site>/browse/<KEY>`, also under `/jira`, its query and fragment ignored),
/// upper-cased; `None` for anything else, such as several words.
fn key_typed(words: &str, site: &str) -> Option<String> {
    let words = words.trim();
    // An address takes spaces in its query or fragment, and would drop the words there.
    if words.contains(char::is_whitespace) {
        return None;
    }
    if let Ok(key) = key_checked(words) {
        return Some(key);
    }
    let address = Url::parse(words).ok()?;
    let on_site = matches!(address.scheme(), "http" | "https")
        && address
            .host_str()
            .is_some_and(|host| host.eq_ignore_ascii_case(site));
    if !on_site {
        return None;
    }
    let path = address.path();
    let path = path.strip_suffix('/').unwrap_or(path);
    let key = path
        .strip_prefix("/browse/")
        .or_else(|| path.strip_prefix("/jira/browse/"))?;
    key_checked(key).ok()
}

/// The operators of Jira's text search, which are words only in capitals.
const OPERATORS: [&str; 3] = ["AND", "OR", "NOT"];

/// The words of `search` as Jira's text search takes them, or `None` for none: each made of
/// letters and digits alone as a prefix (`ephe*`), any other, and an operator, as typed.
fn prefixes(search: &str) -> Option<String> {
    let words: Vec<String> = search
        .split_whitespace()
        .map(|word| {
            if word.chars().all(char::is_alphanumeric) && !OPERATORS.contains(&word) {
                format!("{word}*")
            } else {
                word.to_string()
            }
        })
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// The JQL that picks the issues of `scope` that `filter` picks, the latest changed first, or
/// why Jira cannot pick them. With `key`, the issue of that key in place of the words typed.
pub(super) fn jql_for(
    scope: Scope<'_>,
    filter: &IssueFilter,
    key: Option<&str>,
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
    if let Some(key) = key {
        parts.push(format!("issuekey = {}", quoted(key)));
    } else if let Some(words) = prefixes(&filter.search) {
        parts.push(format!("text ~ {}", quoted(&words)));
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
    let Some(scope) = scope else {
        return IssueList::none("a Jira source names no project".to_string());
    };
    // Built before Jira is asked anything: a filter it cannot pick by is said at once.
    let words = match jql_for(scope, filter, None) {
        Ok(jql) => jql,
        Err(why) => return IssueList::none(why),
    };
    let jql = match readable_key(core, site, &filter.search).await {
        Ok(Some(key)) => jql_for(scope, filter, Some(&key)).unwrap_or(words),
        Ok(None) => words,
        Err(failed) => return not_listed(Tracker::Jira, failed),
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

/// The key a list picks by: the one `search` names on `site` ([`key_typed`]), when Jira reads
/// that issue; `None` for none, or for one Jira cannot read, which is then searched as text.
/// Signed out, why there is no list.
async fn readable_key(
    core: &Core,
    site: &str,
    search: &str,
) -> std::result::Result<Option<String>, TrackerFailed> {
    let Some(key) = key_typed(search, site) else {
        return Ok(None);
    };
    match core
        .tracker_call(Tracker::Jira, GET, get_args(site, &key))
        .await
    {
        Ok(_) => Ok(Some(key)),
        Err(TrackerFailed::SignedOut) => Err(TrackerFailed::SignedOut),
        // Not there, or not the user's to see: Jira would refuse `issuekey`.
        Err(TrackerFailed::Failed(_)) => Ok(None),
    }
}

/// The tool that reads one issue.
const GET: &str = "getJiraIssue";

/// What `getJiraIssue` is asked for issue `key` of `site`: its evidence view, which has the
/// description.
fn get_args(site: &str, key: &str) -> Value {
    json!({
        "cloudId": site,
        "issueIdOrKey": key,
        "view": "evidence",
        "responseContentFormat": "markdown",
    })
}

/// What `getJiraIssue` answers for issue `key` of `site`, in its evidence view.
async fn got(core: &Core, site: &str, key: &str) -> Result<Value> {
    let answer = core
        .tracker_call(Tracker::Jira, GET, get_args(site, key))
        .await;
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
        let plain = jql_for(Scope::Project("TEAM"), &IssueFilter::default(), None).expect("jql");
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
        let jql = jql_for(Scope::Jql("project = A OR labels = ui"), &mine, None).expect("jql");
        assert_eq!(
            jql,
            r#"(project = A OR labels = ui) AND statusCategory = Done AND assignee = currentUser() AND text ~ "login* \"loops\" \\" ORDER BY updated DESC"#
        );
        let authored = IssueFilter {
            who: IssueWho::Authored,
            ..IssueFilter::default()
        };
        let jql = jql_for(Scope::Project("TEAM"), &authored, None).expect("jql");
        assert!(jql.contains(" AND reporter = currentUser() "), "{jql}");
        let mentioned = IssueFilter {
            who: IssueWho::Mentioned,
            ..IssueFilter::default()
        };
        assert!(jql_for(Scope::Project("TEAM"), &mentioned, Some("TEAM-7")).is_err());
        assert_eq!(Scope::of(None, Some("x")), Some(Scope::Jql("x")));
        assert_eq!(Scope::of(None, None), None);
    }

    #[test]
    fn words_are_searched_as_prefixes_and_a_key_by_itself() {
        let searched = |search: &str, key: Option<&str>| {
            let filter = IssueFilter {
                search: search.to_string(),
                ..IssueFilter::default()
            };
            jql_for(Scope::Project("TEAM"), &filter, key).expect("jql")
        };
        assert_eq!(
            searched(" ephe  stac ", None),
            r#"project = "TEAM" AND statusCategory != Done AND text ~ "ephe* stac*" ORDER BY updated DESC"#
        );
        // Words Jira's search reads as syntax go as typed, in their place among the others.
        let special = searched("-foo e2e-suite & login", None);
        assert!(
            special.contains(r#" AND text ~ "-foo e2e-suite & login*" ORDER BY"#),
            "{special}"
        );
        // Letters and digits of any script.
        let unicode = searched("über 2026", None);
        assert!(unicode.contains(r#"text ~ "über* 2026*""#), "{unicode}");
        // Jira's operators are kept in capitals alone; in other cases they are words.
        let operators = searched("login OR checkout NOT AND or Not", None);
        assert!(
            operators.contains(r#"text ~ "login* OR checkout* NOT AND or* Not*""#),
            "{operators}"
        );
        // A key, in place of the words.
        assert_eq!(
            searched("team-7", Some("TEAM-7")),
            r#"project = "TEAM" AND statusCategory != Done AND issuekey = "TEAM-7" ORDER BY updated DESC"#
        );
        assert!(!searched(" \t ", None).contains("text ~"));
    }

    #[test]
    fn a_key_is_typed_bare_or_as_an_address_on_the_site() {
        let typed = |words: &str| key_typed(words, "example.atlassian.net");
        for words in [
            " team-123 ",
            "TEAM-123",
            "https://example.atlassian.net/browse/TEAM-123",
            "https://example.atlassian.net/jira/browse/team-123",
            "https://example.atlassian.net/browse/TEAM-123?focusedCommentId=1",
            "https://example.atlassian.net/browse/TEAM-123#comment-1",
            "http://example.atlassian.net/browse/TEAM-123",
            "https://Example.Atlassian.net/browse/TEAM-123/",
        ] {
            assert_eq!(typed(words).as_deref(), Some("TEAM-123"), "{words}");
        }
        for words in [
            "https://other.atlassian.net/browse/TEAM-123",
            "https://example.atlassian.net/issues/TEAM-123",
            "https://example.atlassian.net/browse/TEAM-123/comments",
            "ftp://example.atlassian.net/browse/TEAM-123",
            "TEAM-1 TEAM-2",
            "https://example.atlassian.net/browse/TEAM-123?x login",
            "https://example.atlassian.net/browse/TEAM-123#c login",
            "utf 8",
            "ephe",
        ] {
            assert_eq!(typed(words), None, "{words}");
        }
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
