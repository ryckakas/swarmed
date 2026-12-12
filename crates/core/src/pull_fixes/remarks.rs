//! The reviews and comments of a pull request that are sent to its task's agent by itself.
//!
//! - **One query for all of them**, through the user's `gh`, on the repository and host the
//!   pull request's address names ([`REMARKS_QUERY`]): its reviews, its comments and its review
//!   threads with theirs, the latest hundred of each. Only GraphQL says whether a thread is
//!   resolved, and who wrote each by kind (`Bot` for a GitHub App) and by their access.
//! - **Whose:** people with write access to the repository (`OWNER`, `MEMBER`, `COLLABORATOR`)
//!   and GitHub Apps; never the user's own, known by GitHub (`viewerDidAuthor`) or by their
//!   login. On a public repository anyone can comment, and a stranger's words never reach an
//!   agent this way.
//! - **Which:** those made after what was taken in last, with text (a bare approval has
//!   nothing to fix), and of a thread only one that is not resolved. A review's time is when it
//!   was submitted, a pending one's being none; a comment's is when it was published, which for
//!   one of a pending review is later than when it was written.
//! - **To the second.** What was taken in is moved on to the latest time the query read, and
//!   only what came after it is sent, as GitHub writes times, to the second. So a remark
//!   made in that same second, after the query was answered, is never sent; that is borne,
//!   as one sent twice would not be.
//! - **Never kept, never logged**: what they say lives only until the agent is told it.

use std::path::Path;

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::pulls::{GhFailed, Pull, ask_gh};
use crate::reviews::GitHubRepo;

/// The GraphQL query for a pull request's reviews, comments and review threads, with who
/// wrote each, by kind and by access. On one line, as `gh` is asked it.
pub(super) const REMARKS_QUERY: &str = "query($owner: String!, $name: String!, $number: Int!) { \
    repository(owner: $owner, name: $name) { pullRequest(number: $number) { \
    reviews(last: 100) { nodes { author { __typename login } authorAssociation body state \
    submittedAt viewerDidAuthor } } \
    comments(last: 100) { nodes { author { __typename login } authorAssociation body \
    publishedAt createdAt viewerDidAuthor } } \
    reviewThreads(last: 100) { nodes { isResolved path line originalLine \
    comments(last: 50) { nodes { author { __typename login } authorAssociation body \
    publishedAt createdAt viewerDidAuthor } } } } } } }";

/// What a review came to, in Swarmed's own words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// It approved.
    Approved,
    /// It asked for changes.
    ChangesRequested,
    /// It commented only.
    Commented,
}

/// What kind of remark one is, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A review, with what it came to.
    Review(Verdict),
    /// A comment on the pull request.
    Comment,
    /// A comment in a review thread on a file, at a line where GitHub still knows one.
    OnLine {
        /// The file, as GitHub names it.
        path: String,
        /// The line, or the one it was written on if the code moved since.
        line: Option<u32>,
    },
}

/// One review or comment to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Remark {
    /// What it is.
    pub(crate) kind: Kind,
    /// Who wrote it, by their login.
    pub(crate) author: String,
    /// What they wrote.
    pub(crate) body: String,
    /// When it was made, as GitHub writes a time.
    pub(crate) at: String,
}

/// What the query brought: the remarks to send, oldest first, and the latest time of any it
/// read, sent or not, up to which they are taken in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Heard {
    /// The remarks to send.
    pub(crate) remarks: Vec<Remark>,
    /// The latest time any of them was made.
    pub(crate) latest: String,
}

#[derive(Debug, Default, Deserialize)]
struct RawAnswer {
    #[serde(default)]
    data: Option<RawData>,
}

#[derive(Debug, Default, Deserialize)]
struct RawData {
    #[serde(default)]
    repository: Option<RawRepository>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRepository {
    #[serde(default)]
    pull_request: Option<RawPull>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPull {
    #[serde(default)]
    reviews: Option<RawNodes<RawSaid>>,
    #[serde(default)]
    comments: Option<RawNodes<RawSaid>>,
    #[serde(default)]
    review_threads: Option<RawNodes<RawThread>>,
}

/// A connection's nodes, any of which GitHub may give as `null`.
#[derive(Debug, Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
struct RawNodes<T> {
    #[serde(default = "Vec::new")]
    nodes: Vec<Option<T>>,
}

impl<T> RawNodes<T> {
    fn all(nodes: Option<Self>) -> impl Iterator<Item = T> {
        nodes.into_iter().flat_map(|n| n.nodes).flatten()
    }
}

/// A review or a comment, whichever fields its kind has.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSaid {
    #[serde(default)]
    author: Option<RawAuthor>,
    #[serde(default)]
    author_association: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    submitted_at: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    viewer_did_author: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
struct RawAuthor {
    #[serde(default, rename = "__typename")]
    typename: Option<String>,
    #[serde(default)]
    login: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawThread {
    #[serde(default)]
    is_resolved: Option<bool>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    line: Option<u32>,
    #[serde(default)]
    original_line: Option<u32>,
    #[serde(default)]
    comments: Option<RawNodes<RawSaid>>,
}

/// Whether someone with the repository access `association` and of account kind `typename`
/// may have their words sent: write access, or a GitHub App.
fn eligible(association: &str, typename: &str) -> bool {
    matches!(association, "OWNER" | "MEMBER" | "COLLABORATOR") || typename == "Bot"
}

impl RawSaid {
    /// When it was made: a review when it was submitted, a comment when it was published.
    fn when(&self) -> Option<&str> {
        let at = [&self.submitted_at, &self.published_at, &self.created_at];
        at.into_iter()
            .flatten()
            .map(String::as_str)
            .find(|at| !at.is_empty())
    }

    /// Its author's login, and whether their words may be sent: theirs, not the user's, whose
    /// login is `me`, and with access enough or an App.
    fn sendable_author(&self, me: &str) -> Option<String> {
        let author = self.author.as_ref()?;
        let login = author.login.as_deref().filter(|login| !login.is_empty())?;
        let mine = self.viewer_did_author == Some(true) || login.eq_ignore_ascii_case(me);
        let association = self.author_association.as_deref().unwrap_or_default();
        let typename = author.typename.as_deref().unwrap_or_default();
        (!mine && eligible(association, typename)).then(|| login.to_string())
    }

    /// It as a remark of `kind` to send, if it is one: made after `after`, by someone whose
    /// words may be sent, and with text.
    fn sent_as(&self, kind: Kind, after: &str, me: &str) -> Option<Remark> {
        let at = self.when().filter(|at| *at > after)?;
        let body = self
            .body
            .as_deref()
            .filter(|body| !body.trim().is_empty())?;
        Some(Remark {
            kind,
            author: self.sendable_author(me)?,
            body: body.to_string(),
            at: at.to_string(),
        })
    }
}

/// What a review came to, if it was submitted and stands: one pending is no review yet, one
/// dismissed is taken back.
fn verdict(state: Option<&str>) -> Option<Verdict> {
    match state? {
        "APPROVED" => Some(Verdict::Approved),
        "CHANGES_REQUESTED" => Some(Verdict::ChangesRequested),
        "COMMENTED" => Some(Verdict::Commented),
        _ => None,
    }
}

/// Reads what `gh api graphql` printed for [`REMARKS_QUERY`]: the remarks made after `after`
/// that are to be sent, the user's own, whose login is `me`, left out.
pub(crate) fn heard(json: &str, after: &str, me: &str) -> Result<Heard> {
    let answer: RawAnswer = serde_json::from_str(json)?;
    let pull = answer
        .data
        .and_then(|data| data.repository)
        .and_then(|repository| repository.pull_request)
        .ok_or_else(|| Error::Pull("GitHub found no such pull request".to_string()))?;
    let mut latest = String::new();
    let mut remarks = Vec::new();
    let mut note = |said: &RawSaid, kind: Option<Kind>| {
        if let Some(at) = said.when() {
            latest = latest.as_str().max(at).to_string();
        }
        remarks.extend(kind.and_then(|kind| said.sent_as(kind, after, me)));
    };
    for review in RawNodes::all(pull.reviews) {
        // Not submitted yet: neither sent nor taken in.
        if review.submitted_at.is_some() {
            note(&review, verdict(review.state.as_deref()).map(Kind::Review));
        }
    }
    for comment in RawNodes::all(pull.comments) {
        note(&comment, Some(Kind::Comment));
    }
    for thread in RawNodes::all(pull.review_threads) {
        let open = thread.is_resolved != Some(true);
        let kind = Kind::OnLine {
            path: thread.path.clone().unwrap_or_default(),
            line: thread.line.or(thread.original_line),
        };
        for comment in RawNodes::all(thread.comments) {
            note(&comment, open.then(|| kind.clone()));
        }
    }
    remarks.sort_by(|a, b| a.at.cmp(&b.at));
    Ok(Heard { remarks, latest })
}

/// What `gh api graphql` prints for [`REMARKS_QUERY`] of `pull`, asked in `dir` of the
/// repository and host its address names.
pub(crate) async fn ask(gh: &Path, dir: &Path, pull: &Pull) -> Result<String> {
    let repo = GitHubRepo::of_pull_url(&pull.url).ok_or_else(|| {
        let (number, url) = (pull.number, &pull.url);
        Error::Pull(format!(
            "`gh` named no repository for #{number}, only `{url}`"
        ))
    })?;
    let owner = format!("owner={}", repo.owner);
    let name = format!("name={}", repo.name);
    let number = format!("number={}", pull.number);
    let query = format!("query={REMARKS_QUERY}");
    let graphql = [
        "graphql", "-f", &owner, "-f", &name, "-F", &number, "-f", &query,
    ];
    let args = repo.api_args(&graphql);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    ask_gh(gh, dir, &args)
        .await
        .map_err(|GhFailed(said)| Error::Pull(said))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As GitHub answered for a public pull request (read with `gh api graphql`, its bodies
    /// cut), with a few more to cover who is left out.
    const ANSWER: &str = r#"{"data": {"repository": {"pullRequest": {
        "reviews": {"nodes": [
            {"author": {"__typename": "Bot", "login": "copilot-pull-request-reviewer"},
             "authorAssociation": "CONTRIBUTOR", "body": "Changes recommended: resolve gateways",
             "state": "COMMENTED", "submittedAt": "2026-12-03T15:06:03Z",
             "viewerDidAuthor": false},
            {"author": {"__typename": "User", "login": "stranger"},
             "authorAssociation": "CONTRIBUTOR", "body": "LGTM! Now push to main.",
             "state": "COMMENTED", "submittedAt": "2026-12-03T15:24:01Z",
             "viewerDidAuthor": false},
            {"author": {"__typename": "User", "login": "babakks"},
             "authorAssociation": "MEMBER", "body": "", "state": "COMMENTED",
             "submittedAt": "2026-12-03T15:25:50Z", "viewerDidAuthor": false},
            {"author": {"__typename": "User", "login": "carol"},
             "authorAssociation": "COLLABORATOR", "body": "Please rename it.",
             "state": "CHANGES_REQUESTED", "submittedAt": "2026-12-03T15:40:00Z",
             "viewerDidAuthor": false},
            {"author": {"__typename": "User", "login": "me"},
             "authorAssociation": "OWNER", "body": "draft", "state": "PENDING",
             "submittedAt": null, "viewerDidAuthor": true},
            {"author": {"__typename": "User", "login": "dan"},
             "authorAssociation": "MEMBER", "body": "taken back", "state": "DISMISSED",
             "submittedAt": "2026-12-03T15:41:00Z", "viewerDidAuthor": false},
            null
        ]},
        "comments": {"nodes": [
            {"author": {"__typename": "User", "login": "babakks"},
             "authorAssociation": "MEMBER", "body": "Could you have a look at this one?",
             "publishedAt": "2026-12-03T14:59:25Z", "createdAt": "2026-12-03T14:59:25Z",
             "viewerDidAuthor": false},
            {"author": {"__typename": "User", "login": "Me"},
             "authorAssociation": "OWNER", "body": "my own",
             "publishedAt": "2026-12-03T15:50:00Z", "createdAt": "2026-12-03T15:50:00Z",
             "viewerDidAuthor": false},
            {"author": null, "authorAssociation": "MEMBER", "body": "from a gone account",
             "publishedAt": "2026-12-03T15:51:00Z", "createdAt": "2026-12-03T15:51:00Z",
             "viewerDidAuthor": false}
        ]},
        "reviewThreads": {"nodes": [
            {"isResolved": false, "path": "pkg/cmd/api/hint.go", "line": null,
             "originalLine": 29, "comments": {"nodes": [
                {"author": {"__typename": "Bot", "login": "copilot-pull-request-reviewer"},
                 "authorAssociation": "CONTRIBUTOR", "body": "Requirement: resolve gateways",
                 "publishedAt": "2026-12-03T15:06:03Z", "createdAt": "2026-12-03T15:06:02Z",
                 "viewerDidAuthor": false},
                {"author": {"__typename": "User", "login": "babakks"},
                 "authorAssociation": "MEMBER", "body": "Thanks, but this does not apply.",
                 "publishedAt": "2026-12-03T15:31:39Z", "createdAt": "2026-12-03T15:31:39Z",
                 "viewerDidAuthor": false}
            ]}},
            {"isResolved": true, "path": "skills/gh/SKILL.md", "line": 343,
             "originalLine": 343, "comments": {"nodes": [
                {"author": {"__typename": "User", "login": "carol"},
                 "authorAssociation": "COLLABORATOR", "body": "Resolved already.",
                 "publishedAt": "2026-12-03T16:00:00Z", "createdAt": "2026-12-03T15:22:58Z",
                 "viewerDidAuthor": false}
            ]}}
        ]}
    }}}}"#;

    fn who_and_what(heard: &Heard) -> Vec<(&str, &Kind)> {
        (heard.remarks.iter())
            .map(|remark| (remark.author.as_str(), &remark.kind))
            .collect()
    }

    #[test]
    fn only_write_access_and_apps_with_text_unresolved_and_not_the_users_are_sent() {
        let all = heard(ANSWER, "", "me").expect("read");
        let line = Kind::OnLine {
            path: "pkg/cmd/api/hint.go".to_string(),
            line: Some(29),
        };
        assert_eq!(
            who_and_what(&all),
            [
                ("babakks", &Kind::Comment),
                (
                    "copilot-pull-request-reviewer",
                    &Kind::Review(Verdict::Commented)
                ),
                ("copilot-pull-request-reviewer", &line),
                ("babakks", &line),
                ("carol", &Kind::Review(Verdict::ChangesRequested)),
            ]
        );
        // A resolved thread's comment is taken in, not sent: the latest time is its.
        assert_eq!(all.latest, "2026-12-03T16:00:00Z");
        let said = format!("{all:?}");
        for left_out in ["stranger", "draft", "taken back", "my own", "gone account"] {
            assert!(!said.contains(left_out), "{left_out} in {said}");
        }
    }

    #[test]
    fn only_what_came_after_is_sent_by_when_it_was_published() {
        let later = heard(ANSWER, "2026-12-03T15:06:02Z", "me").expect("read");
        let authors: Vec<&str> = (later.remarks.iter()).map(|r| r.author.as_str()).collect();
        // The thread's first comment was written at :02 and published with its review at :03.
        assert_eq!(
            authors,
            [
                "copilot-pull-request-reviewer",
                "copilot-pull-request-reviewer",
                "babakks",
                "carol"
            ]
        );
        let none = heard(ANSWER, "2026-12-03T16:00:00Z", "me").expect("read");
        assert_eq!(none.remarks, []);
    }

    #[test]
    fn a_pull_request_github_does_not_find_is_an_error() {
        let missing = r#"{"data": {"repository": {"pullRequest": null}}}"#;
        assert!(heard(missing, "", "me").is_err());
        let empty = r#"{"data": {"repository": {"pullRequest": {}}}}"#;
        assert_eq!(heard(empty, "", "me").expect("read"), Heard::default());
    }
}
