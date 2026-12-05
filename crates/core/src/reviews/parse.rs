//! What `gh` prints for a pull request under review, read into the shapes front ends get, and
//! what it is sent.
//!
//! GitHub leaves fields out or null for an account that is gone, a thread on a whole file, a
//! line an outdated thread no longer has: every field is read leniently, as missing.

use serde::{Deserialize, Deserializer, Serialize};

use super::{
    ConversationItem, DiffSide, FileViewed, GitHubRepo, PullCommit, PullUnderReview, ReviewFile,
    ReviewListEntry, ReviewThread, ReviewToSend, ThreadComment, Verdict,
};
use crate::Result;
use crate::pulls::PullState;

/// A value GitHub may print as `null`, read as its default.
fn nullable<'de, D, T>(deserializer: D) -> std::result::Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Default, Deserialize)]
struct RawLogin {
    #[serde(default, deserialize_with = "nullable")]
    login: String,
}

fn login(raw: Option<RawLogin>) -> String {
    raw.map_or_default(|raw| raw.login)
}

/// A review decision as front ends get it, as `pulls.rs` words it: `approved`,
/// `changes_requested`, `review_required`, or nothing when no review is asked for.
fn decision(raw: &str) -> Option<String> {
    (!raw.is_empty()).then(|| raw.to_lowercase())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawListed {
    number: u64,
    #[serde(default, deserialize_with = "nullable")]
    title: String,
    #[serde(default)]
    author: Option<RawLogin>,
    #[serde(default, deserialize_with = "nullable")]
    head_ref_name: String,
    #[serde(default, deserialize_with = "nullable")]
    base_ref_name: String,
    #[serde(default, deserialize_with = "nullable")]
    is_draft: bool,
    #[serde(default, deserialize_with = "nullable")]
    review_decision: String,
    #[serde(default, deserialize_with = "nullable")]
    updated_at: String,
    #[serde(default, deserialize_with = "nullable")]
    url: String,
}

/// Reads what `gh pr list --json` printed, the latest changed first, and of two changed at
/// the same moment the newer, their checks not yet counted; and the repository their
/// addresses name, from the first that names one.
pub(super) fn listed(json: &str) -> Result<(Vec<ReviewListEntry>, Option<GitHubRepo>)> {
    let raw: Vec<RawListed> = serde_json::from_str(json)?;
    let repo = raw.iter().find_map(|raw| GitHubRepo::of_pull_url(&raw.url));
    let mut pulls: Vec<ReviewListEntry> = raw
        .into_iter()
        .map(|raw| ReviewListEntry {
            number: raw.number,
            title: raw.title,
            author: login(raw.author),
            head: raw.head_ref_name,
            base: raw.base_ref_name,
            draft: raw.is_draft,
            review: decision(&raw.review_decision),
            updated_at: raw.updated_at,
            checks: None,
        })
        .collect();
    pulls.sort_by(|a, b| (&b.updated_at, b.number).cmp(&(&a.updated_at, a.number)));
    Ok((pulls, repo))
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAuthor {
    #[serde(default, deserialize_with = "nullable")]
    login: String,
    #[serde(default, deserialize_with = "nullable")]
    name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCommit {
    #[serde(default, deserialize_with = "nullable")]
    oid: String,
    #[serde(default, deserialize_with = "nullable")]
    message_headline: String,
    #[serde(default, deserialize_with = "nullable")]
    authors: Vec<RawAuthor>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawReview {
    #[serde(default)]
    author: Option<RawLogin>,
    #[serde(default, deserialize_with = "nullable")]
    body: String,
    #[serde(default, deserialize_with = "nullable")]
    submitted_at: String,
    #[serde(default, deserialize_with = "nullable")]
    state: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawComment {
    #[serde(default)]
    author: Option<RawLogin>,
    #[serde(default, deserialize_with = "nullable")]
    body: String,
    #[serde(default, deserialize_with = "nullable")]
    created_at: String,
    #[serde(default, deserialize_with = "nullable")]
    is_minimized: bool,
}

/// What `gh pr view` is asked for when a pull request is read for review.
pub(super) const VIEW_FIELDS: &str = "number,title,body,author,url,state,isDraft,\
                                      isCrossRepository,id,headRefName,headRefOid,baseRefName,\
                                      reviewDecision,commits,reviews,comments";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RawView {
    number: u64,
    #[serde(default, deserialize_with = "nullable")]
    title: String,
    #[serde(default, deserialize_with = "nullable")]
    body: String,
    #[serde(default)]
    author: Option<RawLogin>,
    #[serde(default, deserialize_with = "nullable")]
    pub(super) url: String,
    #[serde(default, deserialize_with = "nullable")]
    state: String,
    #[serde(default, deserialize_with = "nullable")]
    is_draft: bool,
    #[serde(default, deserialize_with = "nullable")]
    is_cross_repository: bool,
    #[serde(default, deserialize_with = "nullable")]
    id: String,
    #[serde(default, deserialize_with = "nullable")]
    head_ref_name: String,
    #[serde(default, deserialize_with = "nullable")]
    pub(super) head_ref_oid: String,
    #[serde(default, deserialize_with = "nullable")]
    base_ref_name: String,
    #[serde(default, deserialize_with = "nullable")]
    review_decision: String,
    #[serde(default, deserialize_with = "nullable")]
    commits: Vec<RawCommit>,
    #[serde(default, deserialize_with = "nullable")]
    reviews: Vec<RawReview>,
    #[serde(default, deserialize_with = "nullable")]
    comments: Vec<RawComment>,
}

/// Reads what `gh pr view --json` printed, asked for [`VIEW_FIELDS`].
pub(super) fn view(json: &str) -> Result<RawView> {
    Ok(serde_json::from_str(json)?)
}

/// What `gh pr view --json` printed when asked for one field of a pull request.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RawHead {
    #[serde(default, deserialize_with = "nullable")]
    pub(super) head_ref_oid: String,
    #[serde(default, deserialize_with = "nullable")]
    pub(super) head_ref_name: String,
    #[serde(default, deserialize_with = "nullable")]
    pub(super) base_ref_name: String,
    #[serde(default, deserialize_with = "nullable")]
    pub(super) is_cross_repository: bool,
    #[serde(default, deserialize_with = "nullable")]
    pub(super) id: String,
    #[serde(default, deserialize_with = "nullable")]
    pub(super) url: String,
}

/// Reads what `gh pr view --json` printed when asked for some of a pull request's heads.
pub(super) fn head(json: &str) -> Result<RawHead> {
    Ok(serde_json::from_str(json)?)
}

fn state(raw: &str) -> PullState {
    match raw {
        "MERGED" => PullState::Merged,
        "CLOSED" => PullState::Closed,
        _ => PullState::Open,
    }
}

fn commit(raw: RawCommit) -> PullCommit {
    let author = raw.authors.into_iter().next().unwrap_or_default();
    PullCommit {
        oid: raw.oid,
        headline: raw.message_headline,
        author: if author.login.is_empty() {
            author.name
        } else {
            author.login
        },
    }
}

/// A pull request's reviews and comments as one conversation, oldest first. A comment GitHub
/// hides (as spam, off-topic, outdated) is left out, as its own page folds it away; a review
/// not sent yet, which only its writer sees, too.
fn conversation(reviews: Vec<RawReview>, comments: Vec<RawComment>) -> Vec<ConversationItem> {
    let reviews = reviews
        .into_iter()
        .filter(|review| review.state != "PENDING")
        .map(|review| ConversationItem {
            author: login(review.author),
            body: review.body,
            created_at: review.submitted_at,
            verdict: decision(&review.state),
        });
    let comments = comments
        .into_iter()
        .filter(|comment| !comment.is_minimized)
        .map(|comment| ConversationItem {
            author: login(comment.author),
            body: comment.body,
            created_at: comment.created_at,
            verdict: None,
        });
    let mut items: Vec<ConversationItem> = reviews.chain(comments).collect();
    // Stable: of two at the same moment, the review first, as GitHub lists them.
    items.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    items
}

/// What is read of a pull request beside `gh pr view`: its threads and files, through GraphQL,
/// and its diff.
pub(super) struct Beside {
    pub(super) threads: Threads,
    pub(super) diff: String,
    pub(super) diff_refused: Option<String>,
}

/// A pull request under review, from what `gh` printed of it.
pub(super) fn under_review(view: RawView, beside: Beside) -> PullUnderReview {
    let Beside {
        threads,
        diff,
        diff_refused,
    } = beside;
    PullUnderReview {
        number: view.number,
        title: view.title,
        body: view.body,
        author: login(view.author),
        url: view.url,
        state: state(&view.state),
        draft: view.is_draft,
        fork: view.is_cross_repository,
        node_id: view.id,
        head: view.head_ref_name,
        head_oid: view.head_ref_oid,
        base: view.base_ref_name,
        review: decision(&view.review_decision),
        commits: view.commits.into_iter().map(commit).collect(),
        conversation: conversation(view.reviews, view.comments),
        files: threads.files,
        threads: threads.list,
        diff,
        diff_refused,
        cut: threads.cut,
    }
}

/// The GraphQL query that reads a pull request's threads and files, and its head, which tells
/// whether it moved since `gh pr view` was asked. On one line, as `gh` is asked it.
pub(super) const THREADS_QUERY: &str = "query($owner: String!, $name: String!, $number: Int!) { \
    repository(owner: $owner, name: $name) { pullRequest(number: $number) { headRefOid \
    reviewThreads(first: 100) { totalCount pageInfo { hasNextPage } nodes { id path line \
    startLine originalLine diffSide isOutdated isResolved viewerCanReply \
    comments(first: 100) { nodes { databaseId author { login } body createdAt } } } } \
    files(first: 100) { totalCount pageInfo { hasNextPage } nodes { path additions deletions \
    viewerViewedState } } } } }";

/// The GraphQL mutations that mark a file of a pull request as viewed, and take the mark off.
pub(super) const MARK_VIEWED: &str = "mutation($id: ID!, $path: String!) { \
    markFileAsViewed(input: {pullRequestId: $id, path: $path}) { clientMutationId } }";
pub(super) const UNMARK_VIEWED: &str = "mutation($id: ID!, $path: String!) { \
    unmarkFileAsViewed(input: {pullRequestId: $id, path: $path}) { clientMutationId } }";

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPageInfo {
    #[serde(default, deserialize_with = "nullable")]
    has_next_page: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", bound(deserialize = "T: Deserialize<'de>"))]
struct RawConnection<T> {
    #[serde(default, deserialize_with = "nullable")]
    total_count: u32,
    #[serde(default, deserialize_with = "nullable")]
    page_info: RawPageInfo,
    #[serde(default = "Vec::new", deserialize_with = "nullable")]
    nodes: Vec<T>,
}

// By hand: derived, it would want its nodes to have a default too.
impl<T> Default for RawConnection<T> {
    fn default() -> Self {
        Self {
            total_count: 0,
            page_info: RawPageInfo::default(),
            nodes: Vec::new(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawThreadComment {
    #[serde(default, deserialize_with = "nullable")]
    database_id: u64,
    #[serde(default)]
    author: Option<RawLogin>,
    #[serde(default, deserialize_with = "nullable")]
    body: String,
    #[serde(default, deserialize_with = "nullable")]
    created_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawThread {
    #[serde(default, deserialize_with = "nullable")]
    id: String,
    #[serde(default, deserialize_with = "nullable")]
    path: String,
    #[serde(default)]
    line: Option<u32>,
    #[serde(default)]
    start_line: Option<u32>,
    #[serde(default)]
    original_line: Option<u32>,
    #[serde(default, deserialize_with = "nullable")]
    diff_side: String,
    #[serde(default, deserialize_with = "nullable")]
    is_outdated: bool,
    #[serde(default, deserialize_with = "nullable")]
    is_resolved: bool,
    #[serde(default, deserialize_with = "nullable")]
    viewer_can_reply: bool,
    #[serde(default, deserialize_with = "nullable")]
    comments: RawConnection<RawThreadComment>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawFile {
    #[serde(default, deserialize_with = "nullable")]
    path: String,
    #[serde(default, deserialize_with = "nullable")]
    additions: u32,
    #[serde(default, deserialize_with = "nullable")]
    deletions: u32,
    #[serde(default, deserialize_with = "nullable")]
    viewer_viewed_state: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawThreadsPull {
    #[serde(default, deserialize_with = "nullable")]
    head_ref_oid: String,
    #[serde(default, deserialize_with = "nullable")]
    review_threads: RawConnection<RawThread>,
    #[serde(default, deserialize_with = "nullable")]
    files: RawConnection<RawFile>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRepository {
    pull_request: Option<RawThreadsPull>,
}

#[derive(Debug, Deserialize)]
struct RawData {
    repository: Option<RawRepository>,
}

#[derive(Debug, Deserialize)]
struct RawGraphql {
    data: Option<RawData>,
}

/// A pull request's threads and files as GraphQL gave them, with its head then.
pub(super) struct Threads {
    pub(super) head: String,
    pub(super) list: Vec<ReviewThread>,
    pub(super) files: Vec<ReviewFile>,
    /// What was left out, when there were more than a hundred threads or files.
    pub(super) cut: Option<String>,
}

fn side(raw: &str) -> DiffSide {
    if raw == "LEFT" {
        DiffSide::Left
    } else {
        DiffSide::Right
    }
}

fn viewed(raw: &str) -> FileViewed {
    match raw {
        "VIEWED" => FileViewed::Viewed,
        "DISMISSED" => FileViewed::Dismissed,
        _ => FileViewed::Unviewed,
    }
}

fn thread(raw: RawThread) -> ReviewThread {
    ReviewThread {
        id: raw.id,
        path: raw.path,
        line: raw.line,
        start_line: raw.start_line,
        side: side(&raw.diff_side),
        original_line: raw.original_line,
        outdated: raw.is_outdated,
        resolved: raw.is_resolved,
        can_reply: raw.viewer_can_reply,
        comments: raw
            .comments
            .nodes
            .into_iter()
            .map(|comment| ThreadComment {
                id: comment.database_id,
                author: login(comment.author),
                body: comment.body,
                created_at: comment.created_at,
            })
            .collect(),
    }
}

/// What is left out of a connection read a hundred at a time, as `the first 100 of 140 files`.
fn left_out<T>(connection: &RawConnection<T>, what: &str) -> Option<String> {
    let shown = connection.nodes.len();
    let total = usize::try_from(connection.total_count).unwrap_or(usize::MAX);
    let more = connection.page_info.has_next_page || total > shown;
    more.then(|| format!("the first {shown} of {total} {what}"))
}

/// Reads what `gh api graphql` printed for [`THREADS_QUERY`].
pub(super) fn threads(json: &str) -> Result<Threads> {
    let raw: RawGraphql = serde_json::from_str(json)?;
    let pull = raw
        .data
        .and_then(|data| data.repository)
        .and_then(|repository| repository.pull_request)
        .ok_or_else(|| crate::Error::Review("GitHub found no such pull request".to_string()))?;
    let cut: Vec<String> = [
        left_out(&pull.files, "files"),
        left_out(&pull.review_threads, "threads"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let cut = (!cut.is_empty()).then(|| format!("Only {} are shown.", cut.join(" and ")));
    Ok(Threads {
        head: pull.head_ref_oid,
        list: pull.review_threads.nodes.into_iter().map(thread).collect(),
        files: pull
            .files
            .nodes
            .into_iter()
            .map(|file| ReviewFile {
                viewed: viewed(&file.viewer_viewed_state),
                path: file.path,
                additions: file.additions,
                deletions: file.deletions,
            })
            .collect(),
        cut,
    })
}

#[derive(Debug, Serialize)]
struct LineBody<'a> {
    path: &'a str,
    line: u32,
    side: &'static str,
    body: &'a str,
}

#[derive(Debug, Serialize)]
struct ReviewBody<'a> {
    commit_id: &'a str,
    event: &'static str,
    #[serde(skip_serializing_if = "str::is_empty")]
    body: &'a str,
    comments: Vec<LineBody<'a>>,
}

/// The body of the one `POST .../pulls/{n}/reviews` call that sends `review`: on the head it
/// was written on, with its verdict, its summary and its comments on lines.
pub(super) fn review_body(review: &ReviewToSend) -> Result<String> {
    let event = match review.verdict {
        Verdict::Comment => "COMMENT",
        Verdict::Approve => "APPROVE",
        Verdict::RequestChanges => "REQUEST_CHANGES",
    };
    let comments = review
        .comments
        .iter()
        .map(|comment| LineBody {
            path: &comment.path,
            line: comment.line,
            side: match comment.side {
                DiffSide::Left => "LEFT",
                DiffSide::Right => "RIGHT",
            },
            body: &comment.body,
        })
        .collect();
    let body = ReviewBody {
        commit_id: &review.head_oid,
        event,
        body: review.summary.trim(),
        comments,
    };
    Ok(serde_json::to_string(&body)?)
}

/// The body of a reply to a thread.
pub(super) fn reply_body(body: &str) -> Result<String> {
    Ok(serde_json::to_string(&serde_json::json!({ "body": body }))?)
}

#[derive(Debug, Deserialize)]
struct RawSent {
    #[serde(default, deserialize_with = "nullable")]
    html_url: String,
}

/// Where a review just sent is on GitHub, from what `gh api` printed.
pub(super) fn sent_url(json: &str) -> Result<String> {
    let sent: RawSent = serde_json::from_str(json)?;
    Ok(sent.html_url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reviews::LineComment;

    #[test]
    fn a_list_is_read_and_put_in_order() {
        let printed = r#"[
            {"number": 15, "title": "wip", "author": null, "headRefName": "wip",
             "baseRefName": "main", "isDraft": true, "reviewDecision": "",
             "updatedAt": "2026-12-03T10:00:00Z", "url": null},
            {"number": 12, "title": "feat: export", "author": {"login": "ada", "is_bot": false},
             "headRefName": "export", "baseRefName": "main", "isDraft": false,
             "reviewDecision": "REVIEW_REQUIRED", "updatedAt": "2026-12-01T10:00:00Z",
             "url": "https://ghe.example/team/api/pull/12"}
        ]"#;
        let (pulls, repo) = listed(printed).expect("parses");
        let repo = repo.expect("named by an address, though the first gives none");
        assert_eq!(
            (repo.host.as_str(), repo.owner.as_str(), repo.name.as_str()),
            ("ghe.example", "team", "api")
        );
        let numbers: Vec<u64> = pulls.iter().map(|pull| pull.number).collect();
        assert_eq!(numbers, [15, 12], "the latest changed first");
        assert_eq!(pulls[0].author, "", "an account that is gone");
        assert!(pulls[0].draft);
        assert_eq!(pulls[0].review, None);
        assert_eq!(pulls[0].checks, None, "counted later");
        assert_eq!(pulls[1].review.as_deref(), Some("review_required"));
        assert_eq!(
            (pulls[1].head.as_str(), pulls[1].base.as_str()),
            ("export", "main")
        );
        assert!(listed("no pull requests match your search").is_err());
        assert_eq!(listed("[]").expect("parses"), (Vec::new(), None));
    }

    const VIEWED: &str = r#"{
        "number": 12, "title": "feat: export", "body": "Adds <img src=x onerror=alert(1)>",
        "author": {"login": "ada"}, "url": "https://github.com/o/r/pull/12", "state": "OPEN",
        "isDraft": false, "isCrossRepository": true, "id": "PR_kw1",
        "headRefName": "patch-1", "headRefOid": "abc123", "baseRefName": "main",
        "reviewDecision": "CHANGES_REQUESTED",
        "commits": [{"oid": "abc123", "messageHeadline": "feat: export",
                     "authors": [{"login": "", "name": "Ada L"}]}],
        "reviews": [
            {"author": {"login": "bob"}, "body": "Needs tests", "state": "CHANGES_REQUESTED",
             "submittedAt": "2026-12-02T10:00:00Z"},
            {"author": {"login": "me"}, "body": "", "state": "PENDING", "submittedAt": null}
        ],
        "comments": [
            {"author": {"login": "ada"}, "body": "Thanks", "createdAt": "2026-12-03T10:00:00Z",
             "isMinimized": false},
            {"author": {"login": "spam"}, "body": "Buy", "createdAt": "2026-12-01T10:00:00Z",
             "isMinimized": true},
            {"author": null, "body": "First", "createdAt": "2026-12-01T09:00:00Z"}
        ]
    }"#;

    const THREADS: &str = r#"{"data": {"repository": {"pullRequest": {
        "headRefOid": "abc123",
        "reviewThreads": {"totalCount": 4, "pageInfo": {"hasNextPage": false}, "nodes": [
            {"id": "T1", "path": "src/a.rs", "line": 10, "startLine": 8, "originalLine": 10,
             "diffSide": "RIGHT", "isOutdated": false, "isResolved": false, "viewerCanReply": true,
             "comments": {"nodes": [{"databaseId": 501, "author": {"login": "bob"},
                "body": "Why?", "createdAt": "2026-12-02T10:00:00Z"}]}},
            {"id": "T2", "path": "src/a.rs", "line": 3, "startLine": null, "originalLine": 3,
             "diffSide": "LEFT", "isOutdated": false, "isResolved": true, "viewerCanReply": true,
             "comments": {"nodes": []}},
            {"id": "T3", "path": "src/b.rs", "line": null, "startLine": null, "originalLine": 7,
             "diffSide": "RIGHT", "isOutdated": true, "isResolved": false, "viewerCanReply": false,
             "comments": {"nodes": [{"databaseId": 502, "author": null, "body": "Old",
                "createdAt": "2026-12-01T10:00:00Z"}]}},
            {"id": "T4", "path": "README.md", "line": null, "startLine": null,
             "originalLine": null, "diffSide": "RIGHT", "isOutdated": false,
             "isResolved": false, "viewerCanReply": true, "comments": {"nodes": []}}
        ]},
        "files": {"totalCount": 140, "pageInfo": {"hasNextPage": true}, "nodes": [
            {"path": "src/a.rs", "additions": 5, "deletions": 1, "viewerViewedState": "VIEWED"},
            {"path": "src/b.rs", "additions": 0, "deletions": 9, "viewerViewedState": "UNVIEWED"},
            {"path": "README.md", "additions": 2, "deletions": 0,
             "viewerViewedState": "DISMISSED"}
        ]}
    }}}}"#;

    #[test]
    fn a_pull_request_is_read_whole() {
        let threads = threads(THREADS).expect("parses");
        assert_eq!(threads.head, "abc123");
        let beside = Beside {
            threads,
            diff: "diff --git a/x b/x\n".to_string(),
            diff_refused: None,
        };
        let pull = under_review(view(VIEWED).expect("parses"), beside);
        assert_eq!((pull.number, pull.state), (12, PullState::Open));
        assert!(pull.fork);
        assert_eq!(pull.node_id, "PR_kw1");
        assert_eq!(
            (pull.head.as_str(), pull.head_oid.as_str()),
            ("patch-1", "abc123")
        );
        assert_eq!(pull.review.as_deref(), Some("changes_requested"));
        // Handed on as it is written: front ends draw it as text.
        assert!(pull.body.contains("<img"));
        // A commit's author without a login goes by name.
        assert_eq!(pull.commits[0].author, "Ada L");
        // Oldest first, the hidden comment and the review not sent left out.
        let said: Vec<(&str, &str, Option<&str>)> = pull
            .conversation
            .iter()
            .map(|item| {
                (
                    item.author.as_str(),
                    item.body.as_str(),
                    item.verdict.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            said,
            [
                ("", "First", None),
                ("bob", "Needs tests", Some("changes_requested")),
                ("ada", "Thanks", None),
            ]
        );
        assert_eq!(pull.diff, "diff --git a/x b/x\n");
        assert_eq!(
            pull.cut.as_deref(),
            Some("Only the first 3 of 140 files are shown.")
        );
    }

    #[test]
    fn threads_and_viewed_marks_are_read() {
        let read = threads(THREADS).expect("parses");
        let [open, resolved, outdated, whole_file] = read.list.as_slice() else {
            panic!("four threads: {:?}", read.list);
        };
        assert_eq!(
            (open.line, open.start_line, open.side),
            (Some(10), Some(8), DiffSide::Right)
        );
        assert!(open.can_reply && !open.resolved && !open.outdated);
        assert_eq!(open.comments[0].id, 501);
        assert_eq!(open.comments[0].author, "bob");
        assert!(resolved.resolved);
        assert_eq!(resolved.side, DiffSide::Left);
        assert!(outdated.outdated);
        assert_eq!((outdated.line, outdated.original_line), (None, Some(7)));
        assert_eq!(outdated.comments[0].author, "");
        // On a whole file: no line, then or now.
        assert_eq!((whole_file.line, whole_file.original_line), (None, None));
        let marks: Vec<FileViewed> = read.files.iter().map(|file| file.viewed).collect();
        assert_eq!(
            marks,
            [
                FileViewed::Viewed,
                FileViewed::Unviewed,
                FileViewed::Dismissed
            ]
        );
        assert_eq!((read.files[1].additions, read.files[1].deletions), (0, 9));
        let missing = threads(r#"{"data": {"repository": {"pullRequest": null}}}"#);
        assert!(missing.is_err());
    }

    #[test]
    fn a_review_is_one_body_on_the_head_read() {
        let review = ReviewToSend {
            head_oid: "abc123".to_string(),
            verdict: Verdict::RequestChanges,
            summary: "  Needs tests.\n".to_string(),
            comments: vec![LineComment {
                path: "src/a.rs".to_string(),
                line: 10,
                side: DiffSide::Left,
                body: "Why \"this\"?".to_string(),
            }],
        };
        let body: serde_json::Value =
            serde_json::from_str(&review_body(&review).expect("builds")).expect("JSON");
        assert_eq!(
            body,
            serde_json::json!({
                "commit_id": "abc123", "event": "REQUEST_CHANGES", "body": "Needs tests.",
                "comments": [{"path": "src/a.rs", "line": 10, "side": "LEFT",
                              "body": "Why \"this\"?"}]
            })
        );
        // An approval without words sends none.
        let approve = ReviewToSend {
            verdict: Verdict::Approve,
            summary: " ".to_string(),
            comments: vec![],
            ..review
        };
        let body: serde_json::Value =
            serde_json::from_str(&review_body(&approve).expect("builds")).expect("JSON");
        assert_eq!(
            body,
            serde_json::json!({"commit_id": "abc123", "event": "APPROVE", "comments": []})
        );
        assert_eq!(
            sent_url(r#"{"id": 1, "html_url": "https://github.com/o/r/pull/12#r1"}"#)
                .expect("reads"),
            "https://github.com/o/r/pull/12#r1"
        );
    }
}
