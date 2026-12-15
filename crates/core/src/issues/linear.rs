//! A Linear team's issues, read through Linear's MCP server with Swarmed's sign-in
//! (`trackers.rs`), on its read-only address.
//!
//! - **A list** is `list_issues` with the team (as the user typed it: key, name or id), the
//!   latest updated first (`orderBy: updatedAt`), `assignee: "me"` for the issues assigned to
//!   the user, and the words typed as `query`. Whether an issue is open is told here, from its
//!   state's type where the answer gives one (closed once completed or canceled), else from its
//!   name; so twice the filter's limit is asked for at a time, at most 250, and the next page
//!   asked with the answer's cursor (`cursor`, `nextCursor`, `endCursor` or `pageInfo`) until
//!   the limit is filled, the answer ends, or [`MOST_PAGES`] pages were asked. A list stopped
//!   that way may be short, and says no total; one left empty by it says so in words. Linear's
//!   tools cannot pick the issues the user opened or those that mention them: the list says so
//!   instead.
//! - **An issue** is `get_issue` by its key, and its comments `list_comments` by its id; a
//!   task's issue, read for its panel, is `get_issue` alone.
//!   Descriptions and comments are Markdown already, passed on as they are.
//! - **Only this module knows these tools**, and Linear changes their names, arguments and
//!   answers without notice (it publishes none of them). An answer without the issues, or an
//!   issue without its key (`identifier`), is said to be one Swarmed cannot read, naming the
//!   tool. The rest is read as far as it goes (`answers.rs`): a state, a person or a label as a
//!   name or an object, a list bare or under `issues` or `nodes`.
//! - **The user's own**: an issue is marked assigned to the user only in a list of those
//!   assigned to them; none as opened by them. A list counts no comments and says no total.

use serde_json::{Value, json};

use super::answers::{labels_at, list_in, person_at, text_at, when};
use super::source::key_number;
use super::{
    Issue, IssueComment, IssueDetail, IssueFilter, IssueList, IssueState, IssueWho, limit_of,
    not_listed, not_read, ordered, refused, unreadable,
};
use crate::issues::Tracker;
use crate::{Core, Result};

/// The tool that lists a team's issues.
const LIST: &str = "list_issues";

/// The tool that reads one issue.
const GET: &str = "get_issue";

/// The most issues `list_issues` is asked for at once.
const MOST_ASKED: u32 = 250;

/// The most pages of `list_issues` one list asks for.
const MOST_PAGES: usize = 4;

/// The types of state a closed issue is in.
const CLOSED_TYPES: [&str; 2] = ["completed", "canceled"];

/// The names of state a closed issue is in, where its type is not given.
const CLOSED_NAMES: [&str; 5] = ["done", "completed", "canceled", "cancelled", "duplicate"];

/// What `list_issues` is asked for the issues of `team` that `filter` picks, or why Linear
/// cannot pick them.
fn list_args(team: &str, filter: &IssueFilter) -> std::result::Result<Value, String> {
    let mut args = json!({
        "team": team,
        "limit": (limit_of(filter) * 2).min(MOST_ASKED),
        "orderBy": "updatedAt",
    });
    match filter.who {
        IssueWho::Anyone => {}
        IssueWho::Assigned => args["assignee"] = Value::from("me"),
        IssueWho::Authored | IssueWho::Mentioned => {
            return Err(
                "Linear lists the issues assigned to you, not those you opened or that \
                        mention you: choose all issues or those assigned to you"
                    .to_string(),
            );
        }
    }
    let words = filter.search.trim();
    if !words.is_empty() {
        args["query"] = Value::from(words);
    }
    Ok(args)
}

/// Whether an issue, as Linear gives it, is closed: by its state's type, else its name.
fn closed(raw: &Value) -> bool {
    let state = raw.get("state").or_else(|| raw.get("status"));
    let kind = text_at(raw, &["statusType", "stateType"])
        .or_else(|| state.and_then(|state| text_at(state, &["type"])));
    if let Some(kind) = kind {
        return CLOSED_TYPES.contains(&kind.to_lowercase().as_str());
    }
    let name = state.and_then(|state| {
        state
            .as_str()
            .map(str::to_string)
            .or_else(|| text_at(state, &["name"]))
    });
    name.is_some_and(|name| CLOSED_NAMES.contains(&name.to_lowercase().as_str()))
}

/// An issue as Linear gives it, or `None` without its key.
fn issue_of(raw: &Value) -> Option<Issue> {
    let key = text_at(raw, &["identifier", "key"])?.to_uppercase();
    let assignee = person_at(raw, &["assignee"]);
    Some(Issue {
        number: key_number(&key),
        title: text_at(raw, &["title"]).unwrap_or_default(),
        state: if closed(raw) {
            IssueState::Closed
        } else {
            IssueState::Open
        },
        url: text_at(raw, &["url"]).unwrap_or_default(),
        labels: labels_at(raw, "labels"),
        assignees: (!assignee.is_empty())
            .then_some(assignee)
            .into_iter()
            .collect(),
        author: person_at(raw, &["createdBy", "creator"]),
        updated_at: when(text_at(raw, &["updatedAt"])),
        assigned_to_me: false,
        opened_by_me: false,
        comment_count: None,
        key: Some(key),
    })
}

/// The cursor of the page after `answer`, where it says there is one: under `nextCursor`,
/// `cursor`, `endCursor` or `pageInfo.endCursor`, unless `hasNextPage` says there is none.
fn next_cursor(answer: &Value) -> Option<String> {
    let more = answer
        .get("hasNextPage")
        .or_else(|| answer.pointer("/pageInfo/hasNextPage"))
        .and_then(Value::as_bool);
    if more == Some(false) {
        return None;
    }
    let cursor = text_at(answer, &["nextCursor", "cursor", "endCursor"]).or_else(|| {
        let end = answer.pointer("/pageInfo/endCursor")?;
        end.as_str().map(str::to_string)
    });
    cursor.filter(|cursor| !cursor.is_empty())
}

/// The issues of one page of `list_issues` that `filter` picks, marked as the user's under it,
/// and the cursor of the next page; `None` for an answer without them, or one without its key.
fn page_of(answer: &Value, filter: &IssueFilter) -> Option<(Vec<Issue>, Option<String>)> {
    let raw = list_in(answer, &["issues", "nodes", "data"])?;
    let issues: Option<Vec<Issue>> = raw.iter().map(issue_of).collect();
    let picked = issues?
        .into_iter()
        .filter(|issue| issue.state == filter.state)
        .map(|mut issue| {
            issue.assigned_to_me = filter.who == IssueWho::Assigned;
            issue
        })
        .collect();
    Some((picked, next_cursor(answer)))
}

/// `issues` as a list shows them: the latest changed first, at most as many as `filter` says.
fn cut(issues: Vec<Issue>, filter: &IssueFilter) -> Vec<Issue> {
    let mut issues = ordered(issues);
    issues.truncate(usize::try_from(limit_of(filter)).unwrap_or(usize::MAX));
    issues
}

/// The comments `list_comments` answered, oldest first; `None` for another shape.
fn comments_of(answer: &Value) -> Option<Vec<IssueComment>> {
    let raw = list_in(answer, &["comments", "nodes"])?;
    let mut comments: Vec<IssueComment> = raw
        .iter()
        .map(|raw| IssueComment {
            author: person_at(raw, &["user", "author", "createdBy", "externalUser"]),
            body: text_at(raw, &["body"]).unwrap_or_default(),
            created_at: when(text_at(raw, &["createdAt"])),
            hidden: None,
        })
        .collect();
    comments.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    Some(comments)
}

/// The issues `list_issues` gives that `filter` picks, asked with `args` and then each next
/// page's cursor, until they fill the filter's limit, the answer ends, or [`MOST_PAGES`] were
/// asked; with whether that last stopped it while there were pages left. Or the list there is
/// when one could not be read, boxed.
async fn pages(
    core: &Core,
    mut args: Value,
    filter: &IssueFilter,
) -> std::result::Result<(Vec<Issue>, bool), Box<IssueList>> {
    let want = usize::try_from(limit_of(filter)).unwrap_or(usize::MAX);
    let mut issues = Vec::new();
    for _ in 0..MOST_PAGES {
        let answer = core.tracker_call(Tracker::Linear, LIST, args.clone()).await;
        let answer = answer.map_err(|failed| Box::new(not_listed(Tracker::Linear, failed)))?;
        let unread = || Box::new(IssueList::none(unreadable(Tracker::Linear, LIST)));
        let (page, next) = page_of(&answer, filter).ok_or_else(unread)?;
        issues.extend(page);
        let Some(next) = next.filter(|_| issues.len() < want) else {
            return Ok((issues, false));
        };
        args["cursor"] = Value::from(next);
    }
    Ok((issues, true))
}

/// The issues of `team` that `filter` picks, the latest changed first; or none, and why: not
/// signed in, the tracker's own words, a filter Linear cannot pick by, an answer Swarmed cannot
/// read, or none of the pages asked holding one of the filter's state.
pub(super) async fn list(core: &Core, team: &str, filter: &IssueFilter) -> IssueList {
    let args = match list_args(team, filter) {
        Ok(args) => args,
        Err(why) => return IssueList::none(why),
    };
    let (issues, capped) = match pages(core, args, filter).await {
        Ok(paged) => paged,
        Err(list) => return *list,
    };
    if capped && issues.is_empty() {
        let state = filter.state.name();
        return IssueList::none(format!(
            "none of the latest issues Linear gave, in {MOST_PAGES} pages, is {state}: words to \
             search for reach older ones"
        ));
    }
    IssueList::listed(cut(issues, filter))
}

/// What `get_issue` answers for issue `key`.
async fn got(core: &Core, key: &str) -> Result<Value> {
    let answer = core
        .tracker_call(Tracker::Linear, GET, json!({"id": key}))
        .await;
    answer.map_err(|failed| not_read(Tracker::Linear, failed))
}

/// Issue `key` without its comments: what a task's panel shows of it. Refused with the reason
/// when it cannot be read.
pub(super) async fn one(core: &Core, key: &str) -> Result<Issue> {
    let answer = got(core, key).await?;
    let raw = answer.get("issue").unwrap_or(&answer);
    issue_of(raw).ok_or_else(|| refused(unreadable(Tracker::Linear, GET)))
}

/// Issue `key` read whole, with its comments, oldest first. Refused with the reason when it
/// cannot be read.
pub(super) async fn read(core: &Core, key: &str) -> Result<IssueDetail> {
    let answer = got(core, key).await?;
    let raw = answer.get("issue").unwrap_or(&answer);
    let mut issue = issue_of(raw).ok_or_else(|| refused(unreadable(Tracker::Linear, GET)))?;
    let body = text_at(raw, &["description"]).unwrap_or_default();
    let created_at = when(text_at(raw, &["createdAt"]));
    let id = text_at(raw, &["id"]).unwrap_or_else(|| key.to_string());
    let tool = "list_comments";
    let answer = core
        .tracker_call(Tracker::Linear, tool, json!({"issueId": id}))
        .await
        .map_err(|failed| not_read(Tracker::Linear, failed))?;
    let comments =
        comments_of(&answer).ok_or_else(|| refused(unreadable(Tracker::Linear, tool)))?;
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

    /// One page's issues as a list shows them.
    fn parse_list(answer: &Value, filter: &IssueFilter) -> Option<Vec<Issue>> {
        page_of(answer, filter).map(|(issues, _)| cut(issues, filter))
    }

    #[test]
    fn the_next_page_is_named_by_the_answers_cursor() {
        assert_eq!(
            next_cursor(&json!({"issues": [], "cursor": "c2"})).as_deref(),
            Some("c2")
        );
        let relay = json!({"nodes": [], "pageInfo": {"hasNextPage": true, "endCursor": "e2"}});
        assert_eq!(next_cursor(&relay).as_deref(), Some("e2"));
        assert_eq!(
            next_cursor(&json!({"cursor": "c2", "hasNextPage": false})),
            None
        );
        assert_eq!(next_cursor(&json!({"issues": [], "cursor": ""})), None);
        assert_eq!(next_cursor(&json!([])), None);
    }

    /// Made-up issues of a made-up team, in a shape Linear's tools may answer in.
    fn listed() -> Value {
        json!({"issues": [
            {"id": "a1", "identifier": "BON-12", "title": "Login loops",
             "url": "https://linear.app/example/issue/BON-12/login-loops",
             "status": "In Progress", "statusType": "started",
             "labels": ["bug"], "assignee": "Ada Example", "createdBy": "Bob Example",
             "createdAt": "2026-11-01T09:00:00.000Z", "updatedAt": "2026-11-20T10:00:00.000Z"},
            {"id": "a2", "identifier": "BON-14", "title": "Dark mode",
             "state": {"name": "Backlog", "type": "backlog"}, "assignee": null,
             "labels": [{"name": "ui"}], "updatedAt": "2026-11-23T10:00:00.000Z"},
            {"id": "a3", "identifier": "BON-9", "title": "Old", "status": "Done",
             "updatedAt": "2026-11-24T10:00:00.000Z"}
        ], "hasNextPage": false})
    }

    #[test]
    fn what_linear_lists_is_read_open_or_closed_and_latest_first() {
        let issues = parse_list(&listed(), &IssueFilter::default()).expect("reads");
        let keys: Vec<&str> = issues.iter().filter_map(|i| i.key.as_deref()).collect();
        assert_eq!(keys, ["BON-14", "BON-12"]);
        let login = &issues[1];
        assert_eq!(login.number, 12);
        assert_eq!(login.labels, ["bug"]);
        assert_eq!(login.assignees, ["Ada Example"]);
        assert_eq!(login.author, "Bob Example");
        assert_eq!(login.updated_at, "2026-11-20T10:00:00Z");
        assert_eq!(issues[0].labels, ["ui"]);
        assert!(issues.iter().all(|i| !i.assigned_to_me && !i.opened_by_me));
    }

    #[test]
    fn a_list_holds_the_state_and_as_many_as_its_filter_says() {
        let closed = IssueFilter {
            state: IssueState::Closed,
            ..IssueFilter::default()
        };
        let issues = parse_list(&listed(), &closed).expect("reads");
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].key.as_deref(), Some("BON-9"));
        // At most as many as the filter says, and the user's under Assigned.
        let few = IssueFilter {
            who: IssueWho::Assigned,
            limit: 1,
            ..IssueFilter::default()
        };
        let issues = parse_list(&listed(), &few).expect("reads");
        assert_eq!(issues.len(), 1);
        assert!(issues[0].assigned_to_me);
        // A bare list reads too; one without a key, or no list, does not.
        assert!(parse_list(&json!([]), &IssueFilter::default()).is_some());
        assert!(parse_list(&json!([{"title": "x"}]), &IssueFilter::default()).is_none());
        assert!(parse_list(&json!("No issues"), &IssueFilter::default()).is_none());
    }

    #[test]
    fn the_filter_becomes_what_list_issues_is_asked() {
        let plain = list_args("BON", &IssueFilter::default()).expect("asks");
        assert_eq!(
            plain,
            json!({"team": "BON", "limit": 100, "orderBy": "updatedAt"})
        );
        let mine = IssueFilter {
            who: IssueWho::Assigned,
            search: "  login loops ".to_string(),
            limit: 200,
            ..IssueFilter::default()
        };
        let asked = list_args("Mobile Apps", &mine).expect("asks");
        assert_eq!(
            asked,
            json!({"team": "Mobile Apps", "limit": 250, "orderBy": "updatedAt",
                   "assignee": "me", "query": "login loops"})
        );
        for who in [IssueWho::Authored, IssueWho::Mentioned] {
            let filter = IssueFilter {
                who,
                ..IssueFilter::default()
            };
            assert!(list_args("BON", &filter).is_err());
        }
    }

    #[test]
    fn comments_are_read_oldest_first() {
        let answer = json!({"comments": [
            {"body": "Second", "createdAt": "2026-11-03T09:00:00.000Z", "user": {"name": "Bob"}},
            {"body": "First", "createdAt": "2026-11-02T09:00:00.000Z", "user": {"displayName": "ada"}}
        ]});
        let comments = comments_of(&answer).expect("reads");
        assert_eq!(comments[0].body, "First");
        assert_eq!(comments[0].author, "ada");
        assert_eq!(comments[1].author, "Bob");
        assert!(comments_of(&json!("none")).is_none());
        assert!(closed(&json!({"state": {"type": "canceled"}})));
        assert!(closed(&json!({"status": {"name": "Duplicate"}})));
        assert!(!closed(&json!({"status": "In Review"})));
    }
}
