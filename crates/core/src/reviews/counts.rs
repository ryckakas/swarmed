//! A list's checks, counted by GitHub rather than read one by one.
//!
//! `gh pr list --json statusCheckRollup` reads every check run and commit status of every
//! listed pull request's head. For fifty pull requests with seventy checks each, GitHub stops
//! that query at about ten seconds and answers 502 or 504, and the whole list is lost; a query
//! for each check's name and state alone runs as long. So a list is read without its checks,
//! and one `gh api graphql` then asks for GitHub's own counts of each head's checks by state
//! (`checkRunCountsByState`, `statusContextCountsByState`), which it answers in a second or
//! two. When that fails, the list is shown all the same and says why its checks are not.
//!
//! - **Cancelled runs are left out.** A count cannot tell a run that a newer one replaced (one
//!   that the workflow's next run cancelled) from one cancelled alone, and the first is by far
//!   the commoner: counted as failed, every pull request of a repository that cancels
//!   superseded runs would show a failure. A pull request read whole reads each check, and
//!   shows a cancelled one that no later run replaced as failed (`pulls.rs`).
//! - **Every other run counts, each attempt too.** Unlike `pulls.rs`, a count cannot drop a
//!   finished run that a later attempt of the same job replaced: a check that failed and passed
//!   when run again still counts its failure in a list, until the pull request is opened.
//! - **Every other state is read as `pulls.rs` reads one check's**: what is not known to be
//!   fine or still going counts as failed.

use std::collections::HashMap;
use std::fmt::Write as _;

use serde::{Deserialize, Deserializer};

use super::CheckCounts;
use crate::Result;
use crate::pulls::CheckOutcome;

/// What each pull request asks: the counts of its head's checks by state.
const COUNTED: &str = "fragment counted on PullRequest { commits(last: 1) { nodes { commit { \
                       statusCheckRollup { contexts(first: 0) { \
                       checkRunCountsByState { state count } \
                       statusContextCountsByState { state count } } } } } } }";

/// The query that counts the checks of pull requests `numbers` of the repository given as
/// `$owner` and `$name`, each pull request under `p<number>`.
pub(super) fn query(numbers: &[u64]) -> String {
    let mut asked = String::new();
    for number in numbers {
        write!(
            asked,
            " p{number}: pullRequest(number: {number}) {{ ...counted }}"
        )
        .ok();
    }
    format!(
        "query($owner: String!, $name: String!) {{ repository(owner: $owner, name: $name) \
         {{{asked} }} }} {COUNTED}"
    )
}

/// A value GitHub may print as `null`, read as its default.
fn nullable<'de, D, T>(deserializer: D) -> std::result::Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Deserialize)]
struct RawAnswer {
    #[serde(default, deserialize_with = "nullable")]
    data: RawData,
}

#[derive(Debug, Default, Deserialize)]
struct RawData {
    #[serde(default, deserialize_with = "nullable")]
    repository: HashMap<String, Option<RawPull>>,
}

#[derive(Debug, Default, Deserialize)]
struct RawPull {
    #[serde(default, deserialize_with = "nullable")]
    commits: RawCommits,
}

#[derive(Debug, Default, Deserialize)]
struct RawCommits {
    #[serde(default, deserialize_with = "nullable")]
    nodes: Vec<RawNode>,
}

#[derive(Debug, Default, Deserialize)]
struct RawNode {
    #[serde(default, deserialize_with = "nullable")]
    commit: RawCommit,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCommit {
    #[serde(default, deserialize_with = "nullable")]
    status_check_rollup: RawRollup,
}

#[derive(Debug, Default, Deserialize)]
struct RawRollup {
    #[serde(default, deserialize_with = "nullable")]
    contexts: RawContexts,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawContexts {
    #[serde(default, deserialize_with = "nullable")]
    check_run_counts_by_state: Vec<RawCount>,
    #[serde(default, deserialize_with = "nullable")]
    status_context_counts_by_state: Vec<RawCount>,
}

#[derive(Debug, Default, Deserialize)]
struct RawCount {
    #[serde(default, deserialize_with = "nullable")]
    state: String,
    #[serde(default, deserialize_with = "nullable")]
    count: u32,
}

/// How a check in `state` is counted, as a check run's state or a commit status's; `None` for
/// a cancelled run, which is left out.
fn outcome_of(state: &str) -> Option<CheckOutcome> {
    match state {
        "SUCCESS" => Some(CheckOutcome::Passed),
        "SKIPPED" | "NEUTRAL" => Some(CheckOutcome::Skipped),
        "CANCELLED" => None,
        // A run that finished but has said no conclusion yet is still going, as `pulls.rs`
        // reads one.
        "QUEUED" | "IN_PROGRESS" | "PENDING" | "WAITING" | "REQUESTED" | "EXPECTED"
        | "COMPLETED" => Some(CheckOutcome::Running),
        // Failure, error, timed out, action required, a startup failure, stale, and whatever
        // comes later: anything that is not known to be fine is worth a look.
        _ => Some(CheckOutcome::Failed),
    }
}

/// The counts of one head's checks.
fn counts_of(contexts: &RawContexts) -> CheckCounts {
    let mut counts = CheckCounts::default();
    let all =
        (contexts.check_run_counts_by_state.iter()).chain(&contexts.status_context_counts_by_state);
    for count in all {
        let tally = match outcome_of(&count.state) {
            Some(CheckOutcome::Passed) => &mut counts.passed,
            Some(CheckOutcome::Failed) => &mut counts.failed,
            Some(CheckOutcome::Running) => &mut counts.running,
            Some(CheckOutcome::Skipped) => &mut counts.skipped,
            None => continue,
        };
        *tally = tally.saturating_add(count.count);
    }
    counts
}

/// Reads what `gh api graphql` printed for [`query`]: each pull request's counts by its
/// number. One GitHub gave nothing for is left out, and one without checks counts none.
pub(super) fn counted(json: &str) -> Result<HashMap<u64, CheckCounts>> {
    let answer: RawAnswer = serde_json::from_str(json)?;
    let counted = (answer.data.repository.into_iter())
        .filter_map(|(key, pull)| {
            let number = key.strip_prefix('p')?.parse::<u64>().ok()?;
            let head = pull?.commits.nodes.into_iter().next_back();
            let counts =
                head.map_or_default(|node| counts_of(&node.commit.status_check_rollup.contexts));
            Some((number, counts))
        })
        .collect();
    Ok(counted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_pull_request_is_asked_under_its_number() {
        let query = query(&[12, 7]);
        assert!(
            query.starts_with("query($owner: String!, $name: String!) { repository(owner: $owner"),
            "{query}"
        );
        assert!(
            query.contains(
                "{ p12: pullRequest(number: 12) { ...counted } \
                 p7: pullRequest(number: 7) { ...counted } } }"
            ),
            "{query}"
        );
        assert!(query.ends_with(COUNTED), "{query}");
        assert!(query.contains("checkRunCountsByState") && !query.contains("nodes { ... on"));
    }

    #[test]
    fn checks_are_counted_by_outcome_and_cancelled_runs_left_out() {
        let printed = r#"{"data": {"repository": {
            "p12": {"commits": {"nodes": [{"commit": {"statusCheckRollup": {"contexts": {
                "checkRunCountsByState": [
                    {"state": "SUCCESS", "count": 43}, {"state": "CANCELLED", "count": 2},
                    {"state": "FAILURE", "count": 1}, {"state": "TIMED_OUT", "count": 1},
                    {"state": "SKIPPED", "count": 27}, {"state": "NEUTRAL", "count": 1},
                    {"state": "IN_PROGRESS", "count": 2}, {"state": "QUEUED", "count": 0},
                    {"state": "SOMETHING_NEW", "count": 1}],
                "statusContextCountsByState": [
                    {"state": "SUCCESS", "count": 1}, {"state": "PENDING", "count": 1},
                    {"state": "ERROR", "count": 1}]}}}}]}},
            "p14": {"commits": {"nodes": [{"commit": {"statusCheckRollup": null}}]}},
            "p15": null,
            "other": {"commits": {"nodes": []}}
        }}}"#;
        let read = counted(printed).expect("parses");
        assert_eq!(
            read.get(&12),
            Some(&CheckCounts {
                passed: 44,
                failed: 4,
                running: 3,
                skipped: 28,
            })
        );
        assert_eq!(read.get(&14), Some(&CheckCounts::default()), "no checks");
        assert_eq!(read.get(&15), None, "GitHub gave nothing for it");
        assert_eq!(read.len(), 2);
        assert!(counted("HTTP 504").is_err());
    }
}
