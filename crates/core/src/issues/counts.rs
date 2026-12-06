//! A list's comment counts and how many issues its filter picks in all, asked of GitHub in one
//! query after the list.
//!
//! - **Counts alone.** `gh issue list --json comments` reads every comment of every listed
//!   issue, what each says included, only for a list to count them. So a list is read without
//!   them, and one `gh api graphql` then asks for each issue's count (`comments { totalCount }`).
//! - **The total, only when the list is full.** A list that holds fewer issues than it asked for
//!   holds them all, and its length is the total. One that holds as many may stand for more, so
//!   the same query asks GitHub's search how many the filter picks (`search { issueCount }`),
//!   with the qualifiers `gh issue list` searches with: the repository, `is:issue`, the state,
//!   `assignee:@me`, `author:@me` or `mentions:@me`, and the words typed. The words go in as a
//!   variable, never into the query's text.
//! - **The repository the list's addresses name**, as `gh issue list` picked it, and its host
//!   (`reviews/repository.rs`): `gh`'s `{owner}` and `{repo}` may be another remote's.
//! - **Nothing shown as 0 that was not read.** When the query fails, or `gh` named no
//!   repository, the list is shown all the same, its counts and its total unread (`None`).

use std::collections::HashMap;
use std::fmt::Write as _;

use serde::Deserialize;

use super::{IssueFilter, IssueWho};
use crate::Result;
use crate::reviews::GitHubRepo;

/// The query that counts the comments of issues `numbers` of the repository given as `$owner`
/// and `$name`, each issue under `i<number>`, and with `total`, how many issues the search given
/// as `$search` finds, under `total`.
pub(super) fn query(numbers: &[u64], total: bool) -> String {
    let mut asked = String::new();
    for number in numbers {
        write!(
            asked,
            " i{number}: issue(number: {number}) {{ comments {{ totalCount }} }}"
        )
        .ok();
    }
    let (search_variable, search) = if total {
        (
            ", $search: String!",
            " total: search(query: $search, type: ISSUE, first: 0) { issueCount }",
        )
    } else {
        ("", "")
    };
    format!(
        "query($owner: String!, $name: String!{search_variable}) {{ repository(owner: $owner, \
         name: $name) {{{asked} }}{search} }}"
    )
}

/// What GitHub's search is asked to find the issues of `repo` that `filter` picks, as
/// `gh issue list` would list them.
pub(super) fn search(repo: &GitHubRepo, filter: &IssueFilter) -> String {
    let mut search = format!(
        "repo:{}/{} is:issue is:{}",
        repo.owner,
        repo.name,
        filter.state.name()
    );
    let who = match filter.who {
        IssueWho::Anyone => None,
        IssueWho::Assigned => Some("assignee:@me"),
        IssueWho::Authored => Some("author:@me"),
        IssueWho::Mentioned => Some("mentions:@me"),
    };
    for part in who.into_iter().chain(Some(filter.search.trim())) {
        if !part.is_empty() {
            search.push(' ');
            search.push_str(part);
        }
    }
    search
}

#[derive(Debug, Deserialize)]
struct RawAnswer {
    #[serde(default)]
    data: Option<RawData>,
}

#[derive(Debug, Deserialize)]
struct RawData {
    #[serde(default)]
    repository: Option<HashMap<String, Option<RawIssue>>>,
    #[serde(default)]
    total: Option<RawTotal>,
}

#[derive(Debug, Deserialize)]
struct RawIssue {
    #[serde(default)]
    comments: Option<RawComments>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawComments {
    #[serde(default)]
    total_count: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawTotal {
    #[serde(default)]
    issue_count: Option<u32>,
}

/// What GitHub said of a list: each issue's comment count by its number, and how many issues
/// the search found, if it was asked.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Counted {
    pub(super) comments: HashMap<u64, u32>,
    pub(super) total: Option<u32>,
}

/// Reads what `gh api graphql` printed for [`query`]. An issue GitHub gave no count for is left
/// out, and so is the total when it gave none.
pub(super) fn counted(json: &str) -> Result<Counted> {
    let answer: RawAnswer = serde_json::from_str(json)?;
    let Some(data) = answer.data else {
        return Ok(Counted::default());
    };
    let comments = (data.repository.unwrap_or_default().into_iter())
        .filter_map(|(key, issue)| {
            let number = key.strip_prefix('i')?.parse::<u64>().ok()?;
            Some((number, issue?.comments?.total_count?))
        })
        .collect();
    let total = data.total.and_then(|total| total.issue_count);
    Ok(Counted { comments, total })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::issues::IssueState;

    #[test]
    fn each_issue_is_asked_under_its_number_and_the_total_only_when_wanted() {
        let counts = query(&[12, 7], false);
        assert_eq!(
            counts,
            "query($owner: String!, $name: String!) { repository(owner: $owner, name: $name) { \
             i12: issue(number: 12) { comments { totalCount } } \
             i7: issue(number: 7) { comments { totalCount } } } }"
        );
        // Never the comments themselves.
        assert!(!counts.contains("body") && !counts.contains("nodes"));
        let with_total = query(&[12], true);
        assert!(
            with_total.starts_with("query($owner: String!, $name: String!, $search: String!) {"),
            "{with_total}"
        );
        assert!(
            with_total.ends_with(
                "} total: search(query: $search, type: ISSUE, first: 0) { issueCount } }"
            ),
            "{with_total}"
        );
    }

    #[test]
    fn the_search_holds_what_gh_issue_list_searches_with() {
        let repo = GitHubRepo::of_issue_url("https://github.com/o/r/issues/1").expect("one");
        assert_eq!(
            search(&repo, &IssueFilter::default()),
            "repo:o/r is:issue is:open"
        );
        let mine = IssueFilter {
            who: IssueWho::Mentioned,
            state: IssueState::Closed,
            search: "  -label:wontfix login ".to_string(),
            limit: 50,
        };
        assert_eq!(
            search(&repo, &mine),
            "repo:o/r is:issue is:closed mentions:@me -label:wontfix login"
        );
        let who = |who: IssueWho| {
            let filter = IssueFilter {
                who,
                ..IssueFilter::default()
            };
            search(&repo, &filter)
        };
        assert!(who(IssueWho::Assigned).ends_with(" is:open assignee:@me"));
        assert!(who(IssueWho::Authored).ends_with(" is:open author:@me"));
    }

    #[test]
    fn counts_are_read_by_number_and_what_github_left_out_stays_unread() {
        let printed = r#"{"data": {"repository": {
            "i12": {"comments": {"totalCount": 4}},
            "i14": {"comments": {"totalCount": 0}},
            "i15": null,
            "i16": {"comments": null},
            "other": {"comments": {"totalCount": 9}}
        }, "total": {"issueCount": 230}}}"#;
        let read = counted(printed).expect("parses");
        assert_eq!(read.comments, HashMap::from([(12, 4), (14, 0)]));
        assert_eq!(read.total, Some(230));
        // Without the search, no total.
        let counts = r#"{"data": {"repository": {"i12": {"comments": {"totalCount": 1}}}}}"#;
        assert_eq!(counted(counts).expect("parses").total, None);
        // GitHub answered nothing of use.
        assert_eq!(
            counted(r#"{"data": null}"#).expect("parses"),
            Counted::default()
        );
        assert!(counted("HTTP 502").is_err());
    }
}
