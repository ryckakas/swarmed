//! What a watch asks `gh` for, and the items it reads from the answer.
//!
//! One call per look ([`list_args`]), in the repository's folder, so `gh` knows which
//! repository it is: the latest few failed runs (`gh run list --status failure`), or the
//! latest few issues or pull requests in any state (`--state all`), so that the newest number
//! is known even when none is open, and one closed already is passed over. Names given to
//! `gh` go in one piece with their option (`--label=…`), so that one starting with a dash is
//! never taken for an option.
//!
//! What marks an item as new ([`Item::mark`]) is its number for an issue or a pull request,
//! which GitHub gives in the order they are opened, and for a failed run the time GitHub last
//! changed it, with its id to tell apart two that changed in the same second: a run gets its
//! id when it starts, and one that started earlier can fail later. A run that fails again
//! after a re-run changed again, and is new again. Marks are compared as pairs ([`Mark`]).
//!
//! A look reads the latest [`LISTED`] items. When every one of them is new, more may have
//! appeared than one look reads: the look says so (`looking.rs`).

use serde::Deserialize;

use super::{WatchFor, WatchedKind};

/// How many items one look reads, the latest first: more than appear between two looks.
pub(crate) const LISTED: usize = 20;

/// What says whether an item is newer than another: a run's time GitHub last changed it and
/// its id, or an issue's or a pull request's number twice. Compared as a pair.
pub(crate) type Mark = (i64, i64);

/// What `gh run list` is asked for.
const RUN_FIELDS: &str = "databaseId,displayTitle,name,workflowName,headBranch,url,updatedAt";

/// What `gh issue list` is asked for.
const ISSUE_FIELDS: &str = "number,title,body,author,url,state";

/// What `gh pr list` is asked for.
const PULL_FIELDS: &str = "number,title,body,author,url,state,headRefName,isCrossRepository";

/// A value a place is filled in with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Value {
    /// A number GitHub gave.
    Number(u64),
    /// A web address GitHub gave.
    Url(String),
    /// Text anyone on GitHub may have written.
    Text(String),
}

/// One thing a watch saw on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Item {
    /// What it is.
    pub(crate) kind: WatchedKind,
    /// The issue's or pull request's number, or the run's id.
    pub(crate) number: u64,
    /// What says whether it is newer than what the watch saw last.
    pub(crate) mark: Mark,
    /// Where it is on GitHub; empty if GitHub gave no plain web address.
    pub(crate) url: String,
    /// Its title, as GitHub says it.
    pub(crate) title: String,
    /// Whether it is open: an issue or a pull request closed or merged already is not.
    pub(crate) open: bool,
    /// Who opened it, for an issue or a pull request.
    pub(crate) author: String,
    /// The branch it is on: a run's, or a pull request's head.
    pub(crate) branch: String,
    /// Whether a pull request's head is in another repository, a fork's.
    pub(crate) elsewhere: bool,
    /// Its places to fill in, each with its value.
    values: Vec<(&'static str, Value)>,
}

impl Item {
    /// What place `name` is filled in with, if it has one.
    pub(crate) fn value(&self, name: &str) -> Option<&Value> {
        let found = self.values.iter().find(|(place, _)| *place == name);
        found.map(|(_, value)| value)
    }

    /// An open issue, for the tests of filling.
    #[cfg(test)]
    pub(crate) fn issue_for_tests(number: u64, title: &str, body: &str, url: &str) -> Self {
        issue(RawIssue {
            number,
            title: title.to_string(),
            body: body.to_string(),
            author: None,
            url: url.to_string(),
            state: "OPEN".to_string(),
        })
    }
}

#[derive(Debug, Deserialize)]
struct RawLogin {
    #[serde(default)]
    login: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRun {
    database_id: u64,
    #[serde(default)]
    display_title: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    workflow_name: String,
    #[serde(default)]
    head_branch: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawIssue {
    number: u64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    author: Option<RawLogin>,
    #[serde(default)]
    url: String,
    #[serde(default)]
    state: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPull {
    #[serde(flatten)]
    issue: RawIssue,
    #[serde(default)]
    head_ref_name: String,
    #[serde(default)]
    is_cross_repository: bool,
}

/// `url` if it is a plain web address, else nothing: only what GitHub makes goes in as it is.
fn web_address(url: &str) -> String {
    let plain = url.starts_with("https://")
        && !url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "<>\"'`".contains(c));
    if plain {
        url.to_string()
    } else {
        String::new()
    }
}

/// `at`, as GitHub writes a time, in seconds since 1970; 0 for one that cannot be read.
fn seconds(at: &str) -> i64 {
    at.parse::<jiff::Timestamp>()
        .map_or(0, jiff::Timestamp::as_second)
}

fn run(raw: RawRun) -> Item {
    let url = web_address(&raw.url);
    let name = if raw.display_title.is_empty() {
        raw.name
    } else {
        raw.display_title
    };
    let values = vec![
        ("run.name", Value::Text(name.clone())),
        ("run.workflow", Value::Text(raw.workflow_name)),
        ("run.branch", Value::Text(raw.head_branch.clone())),
        ("run.url", Value::Url(url.clone())),
    ];
    Item {
        kind: WatchedKind::Run,
        number: raw.database_id,
        mark: (seconds(&raw.updated_at), mark_of(raw.database_id)),
        url,
        title: name,
        open: true,
        author: String::new(),
        branch: raw.head_branch,
        elsewhere: false,
        values,
    }
}

/// The number GitHub gave, as a mark; one past what a mark holds stays the largest.
fn mark_of(number: u64) -> i64 {
    i64::try_from(number).unwrap_or(i64::MAX)
}

fn issue(raw: RawIssue) -> Item {
    let url = web_address(&raw.url);
    let author = raw.author.map_or_default(|author| author.login);
    let values = vec![
        ("issue.number", Value::Number(raw.number)),
        ("issue.title", Value::Text(raw.title.clone())),
        ("issue.body", Value::Text(raw.body)),
        ("issue.author", Value::Text(author.clone())),
        ("issue.url", Value::Url(url.clone())),
    ];
    Item {
        kind: WatchedKind::Issue,
        number: raw.number,
        mark: (mark_of(raw.number), mark_of(raw.number)),
        url,
        title: raw.title,
        open: raw.state == "OPEN",
        author,
        branch: String::new(),
        elsewhere: false,
        values,
    }
}

fn pull(raw: RawPull) -> Item {
    let RawPull {
        issue: raw,
        head_ref_name,
        is_cross_repository,
    } = raw;
    let url = web_address(&raw.url);
    let author = raw.author.map_or_default(|author| author.login);
    let values = vec![
        ("pull.number", Value::Number(raw.number)),
        ("pull.title", Value::Text(raw.title.clone())),
        ("pull.body", Value::Text(raw.body)),
        ("pull.author", Value::Text(author.clone())),
        ("pull.branch", Value::Text(head_ref_name.clone())),
        ("pull.url", Value::Url(url.clone())),
    ];
    Item {
        kind: WatchedKind::Pull,
        number: raw.number,
        mark: (mark_of(raw.number), mark_of(raw.number)),
        url,
        title: raw.title,
        open: raw.state == "OPEN",
        author,
        branch: head_ref_name,
        elsewhere: is_cross_repository,
        values,
    }
}

/// What `gh` is asked for what `looks_for` finds.
pub(crate) fn list_args(looks_for: &WatchFor) -> Vec<String> {
    let mut args: Vec<String> = match looks_for {
        WatchFor::FailedRuns { .. } => ["run", "list", "--status", "failure", "--json", RUN_FIELDS]
            .map(String::from)
            .into(),
        WatchFor::Issues { .. } => ["issue", "list", "--state", "all", "--json", ISSUE_FIELDS]
            .map(String::from)
            .into(),
        WatchFor::Pulls { .. } => ["pr", "list", "--state", "all", "--json", PULL_FIELDS]
            .map(String::from)
            .into(),
    };
    args.extend(["--limit".to_string(), LISTED.to_string()]);
    let named = match looks_for {
        WatchFor::FailedRuns { branch, workflow } => {
            vec![("--branch", branch), ("--workflow", workflow)]
        }
        WatchFor::Issues { label } => vec![("--label", label)],
        WatchFor::Pulls { .. } => vec![],
    };
    for (option, name) in named {
        if let Some(name) = name {
            args.push(format!("{option}={name}"));
        }
    }
    args
}

/// The items in what `gh` printed for `looks_for`, the oldest first.
pub(crate) fn parsed(looks_for: &WatchFor, printed: &str) -> serde_json::Result<Vec<Item>> {
    let mut items: Vec<Item> = match looks_for {
        WatchFor::FailedRuns { .. } => {
            let raw: Vec<RawRun> = serde_json::from_str(printed)?;
            raw.into_iter().map(run).collect()
        }
        WatchFor::Issues { .. } => {
            let raw: Vec<RawIssue> = serde_json::from_str(printed)?;
            raw.into_iter().map(issue).collect()
        }
        WatchFor::Pulls { .. } => {
            let raw: Vec<RawPull> = serde_json::from_str(printed)?;
            raw.into_iter().map(pull).collect()
        }
    };
    items.sort_by_key(|item| item.mark);
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gh_is_asked_for_the_latest_few_with_names_in_one_piece() {
        let runs = WatchFor::FailedRuns {
            branch: Some("-main".to_string()),
            workflow: Some("CI".to_string()),
        };
        let args = list_args(&runs);
        assert_eq!(&args[..4], ["run", "list", "--status", "failure"]);
        assert!(args.ends_with(&[
            "--limit".to_string(),
            "20".to_string(),
            "--branch=-main".to_string(),
            "--workflow=CI".to_string()
        ]));
        let issues = list_args(&WatchFor::Issues { label: None });
        assert_eq!(&issues[..4], ["issue", "list", "--state", "all"]);
        assert!(issues.ends_with(&["--limit".to_string(), "20".to_string()]));
    }

    #[test]
    fn runs_are_marked_by_when_they_changed_and_issues_by_number() {
        let printed = r#"[
            {"databaseId": 900, "displayTitle": "Bump deps", "name": "CI", "workflowName": "CI",
             "headBranch": "main", "url": "https://github.com/o/r/actions/runs/900",
             "updatedAt": "2026-11-28T10:05:00Z"},
            {"databaseId": 901, "displayTitle": "", "name": "Lint", "workflowName": "Lint",
             "headBranch": "main", "url": "javascript:alert(1)",
             "updatedAt": "2026-11-28T10:01:00Z"}
        ]"#;
        let runs = parsed(
            &WatchFor::FailedRuns {
                branch: None,
                workflow: None,
            },
            printed,
        )
        .expect("reads");
        // The run that started later failed first.
        let order: Vec<u64> = runs.iter().map(|run| run.number).collect();
        assert_eq!(order, [901, 900]);
        assert_eq!(runs[0].title, "Lint");
        assert_eq!(runs[0].url, "", "only a plain web address");
        assert_eq!(
            runs[1].value("run.branch"),
            Some(&Value::Text("main".to_string()))
        );

        let printed = r#"[
            {"number": 14, "title": "Dark mode", "body": "Please.", "state": "CLOSED",
             "url": "https://github.com/o/r/issues/14", "author": {"login": "ada"}},
            {"number": 12, "title": "Login loops", "body": "It loops.", "state": "OPEN",
             "url": "https://github.com/o/r/issues/12", "author": null}
        ]"#;
        let issues = parsed(&WatchFor::Issues { label: None }, printed).expect("reads");
        let seen: Vec<(u64, bool, &str)> = issues
            .iter()
            .map(|issue| (issue.number, issue.open, issue.author.as_str()))
            .collect();
        assert_eq!(seen, [(12, true, ""), (14, false, "ada")]);
        assert_eq!(issues[0].value("issue.number"), Some(&Value::Number(12)));
    }

    #[test]
    fn a_pull_request_says_its_branch_and_whether_it_is_a_forks() {
        let printed = r#"[{"number": 7, "title": "Add notes", "body": "", "state": "OPEN",
            "url": "https://github.com/o/r/pull/7", "author": {"login": "bob"},
            "headRefName": "notes", "isCrossRepository": true}]"#;
        let pulls = parsed(&WatchFor::Pulls { not_mine: false }, printed).expect("reads");
        assert_eq!(
            (pulls[0].branch.as_str(), pulls[0].elsewhere),
            ("notes", true)
        );
        assert_eq!(
            pulls[0].value("pull.author"),
            Some(&Value::Text("bob".to_string()))
        );
    }
}
