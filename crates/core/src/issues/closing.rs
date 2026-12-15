//! What a task's pull request says of the issue it is for, so that the issue's tracker links
//! it, and closes it where the tracker does that on a merge.
//!
//! - **GitHub**: the description ends with `Closes #12`, unless a line GitHub reads as closing
//!   it is there already. Merging then closes the issue.
//! - **Linear**: the description ends with `Fixes ENG-123`, unless one of Linear's closing words
//!   names the key already, whatever its case. Linear's GitHub integration links the pull
//!   request and moves the issue on as it is merged.
//! - **Jira**: the description ends with a `Jira: TEAM-123` line, unless it names the key
//!   already, and the title has the key added at its end (`feat: login (TEAM-123)`) unless it
//!   names it: Jira's GitHub integration links a pull request by a key in its title or branch.
//! - **The writer is told** which issue the branch is for, among what it is given of it
//!   ([`issue_for_message`]); the lines are added whether it wrote them or not.
//!
//! A pull request is opened with the text the user last saw and changed (`publish.rs`): a
//! line they took out stays out.

use super::source::{Tracker, TrackerIssue};

/// The words GitHub reads as closing an issue.
const GITHUB_CLOSING: [&str; 9] = [
    "close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved",
];

/// The words Linear reads as closing an issue.
const LINEAR_CLOSING: [&str; 16] = [
    "close",
    "closes",
    "closed",
    "closing",
    "fix",
    "fixes",
    "fixed",
    "fixing",
    "resolve",
    "resolves",
    "resolved",
    "resolving",
    "complete",
    "completes",
    "completed",
    "completing",
];

/// A word without the Markdown and the stops around it: `ENG-123` of `[ENG-123](url)`,
/// `**ENG-123**`, `ENG-123:` or `(#12).`.
fn bare(word: &str) -> &str {
    let word = word.trim_start_matches(['[', '(', '*', '_', '`', '~']);
    let word = word.split_once("](").map_or(word, |(text, _)| text);
    word.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '*', '_', '`', '~'])
}

/// Whether `body` has one of `keywords` followed by `reference`, as in `Closes #12`,
/// `fixes: ENG-123.` or `Fixes [ENG-123](url)`; each word read bare of Markdown and stops, the
/// reference compared whatever its case.
fn closed_by(body: &str, keywords: &[&str], reference: &str) -> bool {
    let words: Vec<&str> = body.split_whitespace().map(bare).collect();
    words.windows(2).any(|pair| {
        let keyword = pair[0].to_lowercase();
        keywords.contains(&keyword.as_str()) && pair[1].eq_ignore_ascii_case(reference)
    })
}

/// Whether `text` names the key `key` as a word of its own, whatever its case and whatever
/// brackets or stops are around it.
fn names(text: &str, key: &str) -> bool {
    let around = |c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_');
    text.split_whitespace()
        .flat_map(|word| word.split(around))
        .any(|word| word.eq_ignore_ascii_case(key))
}

/// `body` with `line` on a line of its own at its end, after a blank line.
fn with_line(body: &str, line: &str) -> String {
    let body = body.trim_end();
    if body.is_empty() {
        line.to_string()
    } else {
        format!("{body}\n\n{line}")
    }
}

/// A pull request's description that closes or names the issues a task is for: GitHub's
/// `issue`, by its number, and `tracker`'s issue, by its key. Each line is added only where the
/// description does not say it already.
pub(crate) fn with_closes(
    body: &str,
    issue: Option<u64>,
    tracker: Option<&TrackerIssue>,
) -> String {
    let mut body = body.to_string();
    if let Some(number) =
        issue.filter(|number| !closed_by(&body, &GITHUB_CLOSING, &format!("#{number}")))
    {
        body = with_line(&body, &format!("Closes #{number}"));
    }
    let Some(TrackerIssue { tracker, key }) = tracker else {
        return body;
    };
    match tracker {
        Tracker::Linear if !closed_by(&body, &LINEAR_CLOSING, key) => {
            with_line(&body, &format!("Fixes {key}"))
        }
        Tracker::Jira if !names(&body, key) => with_line(&body, &format!("Jira: {key}")),
        _ => body,
    }
}

/// A pull request's title for a task for `tracker`'s issue: with a Jira issue's key at its end
/// unless it names it already; as it is otherwise.
pub(crate) fn titled(title: &str, tracker: Option<&TrackerIssue>) -> String {
    let Some(TrackerIssue {
        tracker: Tracker::Jira,
        key,
    }) = tracker
    else {
        return title.to_string();
    };
    let title = title.trim();
    if names(title, key) {
        title.to_string()
    } else if title.is_empty() {
        key.clone()
    } else {
        format!("{title} ({key})")
    }
}

/// What a pull request's writer is told of the issues a task is for, among what it is given
/// of the branch; nothing for a task that is for none.
pub(crate) fn issue_for_message(issue: Option<u64>, tracker: Option<&TrackerIssue>) -> String {
    let github = issue.map_or_else(String::new, |number| {
        format!("\n\nThis branch closes issue #{number}.")
    });
    let tracker = match tracker {
        Some(TrackerIssue {
            tracker: Tracker::Linear,
            key,
        }) => format!("\n\nThis branch fixes Linear issue {key}."),
        Some(TrackerIssue {
            tracker: Tracker::Jira,
            key,
        }) => format!("\n\nThis branch is for Jira issue {key}: name the key in the title."),
        None => String::new(),
    };
    github + &tracker
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linear(key: &str) -> TrackerIssue {
        TrackerIssue {
            tracker: Tracker::Linear,
            key: key.to_string(),
        }
    }

    fn jira(key: &str) -> TrackerIssue {
        TrackerIssue {
            tracker: Tracker::Jira,
            key: key.to_string(),
        }
    }

    #[test]
    fn a_description_closes_the_tasks_issue_once() {
        assert_eq!(with_closes("Why.", Some(12), None), "Why.\n\nCloses #12");
        assert_eq!(with_closes("", Some(12), None), "Closes #12");
        assert_eq!(
            with_closes("Why.\n\n", Some(12), None),
            "Why.\n\nCloses #12"
        );
        // Said already, in any of GitHub's words: kept as it is.
        for said in [
            "Why.\n\nCloses #12",
            "fixes #12.",
            "Resolved: #12",
            "This closes #12, at last",
            "Closes [#12](https://github.com/o/r/issues/12)",
            "Fixes (#12).",
        ] {
            assert_eq!(with_closes(said, Some(12), None), said, "{said}");
        }
        // Another issue, or a number that only starts the same, is not this one.
        assert_eq!(
            with_closes("Closes #120", Some(12), None),
            "Closes #120\n\nCloses #12"
        );
        assert_eq!(
            with_closes("See #12", Some(12), None),
            "See #12\n\nCloses #12"
        );
        // A task for no issue leaves the description alone.
        assert_eq!(with_closes("Why.", None, None), "Why.");
    }

    #[test]
    fn a_linear_issue_is_fixed_once() {
        let issue = linear("ENG-123");
        assert_eq!(
            with_closes("Why.", None, Some(&issue)),
            "Why.\n\nFixes ENG-123"
        );
        assert_eq!(with_closes("", None, Some(&issue)), "Fixes ENG-123");
        for said in [
            "Why.\n\nFixes ENG-123",
            "closes eng-123.",
            "Completing: ENG-123",
            "This resolves ENG-123, at last",
            "Fixes [ENG-123](https://linear.app/example/issue/ENG-123)",
            "Fixes **ENG-123**",
            "Fixes ENG-123: the login loop",
            "**Fixes** ENG-123",
        ] {
            assert_eq!(with_closes(said, None, Some(&issue)), said, "{said}");
        }
        // Named without a closing word, or another issue: not closed yet.
        assert_eq!(
            with_closes("See ENG-123", None, Some(&issue)),
            "See ENG-123\n\nFixes ENG-123"
        );
        assert_eq!(
            with_closes("Fixes ENG-1234", None, Some(&issue)),
            "Fixes ENG-1234\n\nFixes ENG-123"
        );
        // A task for a GitHub issue and a Linear one says both.
        assert_eq!(
            with_closes("Why.", Some(4), Some(&issue)),
            "Why.\n\nCloses #4\n\nFixes ENG-123"
        );
        // Its title is its own.
        assert_eq!(titled("feat: login", Some(&issue)), "feat: login");
    }

    #[test]
    fn a_jira_issue_is_named_in_the_description_and_the_title() {
        let issue = jira("TEAM-12");
        assert_eq!(
            with_closes("Why.", None, Some(&issue)),
            "Why.\n\nJira: TEAM-12"
        );
        for said in [
            "Why.\n\nJira: TEAM-12",
            "For [team-12](https://x/browse/TEAM-12).",
        ] {
            assert_eq!(with_closes(said, None, Some(&issue)), said, "{said}");
        }
        assert_eq!(
            with_closes("Unlike TEAM-123.", None, Some(&issue)),
            "Unlike TEAM-123.\n\nJira: TEAM-12"
        );
        assert_eq!(
            titled("feat: login loops", Some(&issue)),
            "feat: login loops (TEAM-12)"
        );
        for named in [
            "TEAM-12: login loops",
            "feat(team-12): login",
            "[TEAM-12] login",
        ] {
            assert_eq!(titled(named, Some(&issue)), named, "{named}");
        }
        assert_eq!(titled("  ", Some(&issue)), "TEAM-12");
        assert_eq!(titled("feat: x", None), "feat: x");
    }

    #[test]
    fn the_writer_is_told_of_each_issue() {
        assert_eq!(issue_for_message(None, None), "");
        assert_eq!(
            issue_for_message(Some(12), None),
            "\n\nThis branch closes issue #12."
        );
        assert!(issue_for_message(None, Some(&linear("ENG-1"))).contains("Linear issue ENG-1."));
        let jira = issue_for_message(Some(3), Some(&jira("TEAM-12")));
        assert!(
            jira.starts_with("\n\nThis branch closes issue #3."),
            "{jira}"
        );
        assert!(
            jira.contains("Jira issue TEAM-12: name the key in the title."),
            "{jira}"
        );
    }
}
