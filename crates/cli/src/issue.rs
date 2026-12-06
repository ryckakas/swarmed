//! `swarmed issue`: a repository's GitHub issues, listed or read whole, through your own `gh`.

use anyhow::Result;
use clap::{Args, Subcommand};
use swarmed_core::{Core, ISSUES_LISTED, Issue, IssueDetail, IssueFilter, IssueState, IssueWho};

use crate::{aside, printable, say};

#[derive(Debug, Subcommand)]
pub(crate) enum IssueCommand {
    /// List a repository's open issues, the latest changed first. Without `gh`, or for a
    /// repository that is not on GitHub, nothing is listed and that is said.
    List(ListArgs),
    /// Print one issue whole: what it says, and its comments.
    Show {
        project: String,
        /// The issue's number.
        number: u64,
    },
}

/// What `swarmed issue list` is given.
#[derive(Debug, Args)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a flag of its own on the command line"
)]
pub(crate) struct ListArgs {
    project: String,
    /// Only those assigned to you.
    #[arg(long, group = "who")]
    mine: bool,
    /// Only those you opened.
    #[arg(long, group = "who")]
    created: bool,
    /// Only those that mention you.
    #[arg(long, group = "who")]
    mentioned: bool,
    /// Closed ones instead of open ones.
    #[arg(long)]
    closed: bool,
    /// Only those with these words, in GitHub's search syntax: `label:bug login`.
    #[arg(long)]
    search: Option<String>,
    /// How many at most, up to 200.
    #[arg(long, default_value_t = ISSUES_LISTED)]
    limit: u32,
}

impl ListArgs {
    fn filter(&self) -> IssueFilter {
        let who = match (self.mine, self.created, self.mentioned) {
            (true, _, _) => IssueWho::Assigned,
            (_, true, _) => IssueWho::Authored,
            (_, _, true) => IssueWho::Mentioned,
            _ => IssueWho::Anyone,
        };
        IssueFilter {
            who,
            state: if self.closed {
                IssueState::Closed
            } else {
                IssueState::Open
            },
            search: self.search.clone().unwrap_or_default(),
            limit: self.limit,
        }
    }
}

pub(crate) async fn run(core: &Core, command: IssueCommand) -> Result<()> {
    match command {
        IssueCommand::List(args) => list(core, &args).await,
        IssueCommand::Show { project, number } => {
            show(&core.project_issue(&project, number).await?);
            Ok(())
        }
    }
}

/// One line for an issue, its fields apart by tabs: number, state, title, labels, whether it is
/// yours (`yours`), and how many comments it has (`comments`).
fn row(issue: &Issue) -> String {
    let state = match issue.state {
        IssueState::Open => "open",
        IssueState::Closed => "closed",
    };
    let line = format!(
        "#{}\t{state}\t{}\t{}\t{}\t{}",
        issue.number,
        issue.title.replace('\t', " "),
        issue.labels.join(", "),
        yours(issue),
        comments(issue.comment_count)
    );
    printable(&line)
}

/// How many comments an issue has, as its row says it: "1 comment", "4 comments", or nothing
/// when GitHub could not count them, which is never said as none.
fn comments(count: Option<u32>) -> String {
    match count {
        None => String::new(),
        Some(1) => "1 comment".to_string(),
        Some(count) => format!("{count} comments"),
    }
}

/// What is said under a list that holds fewer issues than its filter picks: "50 of 230 listed".
/// Nothing when it holds them all, or when how many there are could not be read.
fn more(listed: usize, total: Option<u32>) -> Option<String> {
    let total = total?;
    (usize::try_from(total).ok()? > listed).then(|| {
        format!("{listed} of {total} listed: --search finds the others, --limit lists up to 200")
    })
}

/// Whether an issue is yours, as its row says it: "assigned to you", "opened by you", both, or
/// nothing, as when `gh` does not say who you are.
fn yours(issue: &Issue) -> String {
    let marks = [
        (issue.assigned_to_me, "assigned to you"),
        (issue.opened_by_me, "opened by you"),
    ];
    let said: Vec<&str> = marks
        .into_iter()
        .filter_map(|(is, said)| is.then_some(said))
        .collect();
    said.join(", ")
}

async fn list(core: &Core, args: &ListArgs) -> Result<()> {
    let listed = core.project_issues(&args.project, &args.filter()).await?;
    if let Some(why) = listed.unavailable {
        aside(&format!("no issues to list: {}", printable(&why)));
        return Ok(());
    }
    if listed.issues.is_empty() {
        aside("no issues match");
    }
    for issue in &listed.issues {
        say(&row(issue));
    }
    if let Some(more) = more(listed.issues.len(), listed.total) {
        aside(&more);
    }
    Ok(())
}

/// Prints an issue whole: its heading, what it says, and each comment under who wrote it.
fn show(detail: &IssueDetail) {
    let issue = &detail.issue;
    say(&row(issue));
    say(&issue.url);
    let mut about = vec![format!("opened by {}", or_gone(&issue.author))];
    if !issue.assignees.is_empty() {
        about.push(format!("assigned to {}", issue.assignees.join(", ")));
    }
    say(&printable(&about.join("; ")));
    if !detail.body.trim().is_empty() {
        say("");
        say(&printable(detail.body.trim_end()));
    }
    for comment in &detail.comments {
        say("");
        say(&printable(&format!(
            "--- {}, {}",
            or_gone(&comment.author),
            comment.created_at
        )));
        match &comment.hidden {
            Some(why) => say(&printable(&format!("(hidden on GitHub: {why})"))),
            None => say(&printable(comment.body.trim_end())),
        }
    }
}

/// A login, or what stands for an account that is gone.
fn or_gone(login: &str) -> &str {
    if login.is_empty() {
        "a deleted account"
    } else {
        login
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_characters_never_reach_the_terminal() {
        let said = "title\u{1b}]0;owned\u{7}\u{1b}[31m red\n\tnext";
        assert_eq!(printable(said), "title]0;owned[31m red\n\tnext");
    }

    #[test]
    fn a_row_keeps_its_fields_apart() {
        let issue = Issue {
            number: 12,
            title: "Login\tloops".to_string(),
            state: IssueState::Closed,
            url: "u".to_string(),
            labels: vec!["bug".to_string(), "ui".to_string()],
            assignees: vec![],
            author: String::new(),
            updated_at: String::new(),
            assigned_to_me: false,
            opened_by_me: false,
            comment_count: None,
        };
        assert_eq!(row(&issue), "#12\tclosed\tLogin loops\tbug, ui\t\t");
        let yours = Issue {
            labels: vec![],
            assigned_to_me: true,
            opened_by_me: true,
            comment_count: Some(4),
            ..issue.clone()
        };
        assert_eq!(
            row(&yours),
            "#12\tclosed\tLogin loops\t\tassigned to you, opened by you\t4 comments"
        );
        let opened = Issue {
            opened_by_me: true,
            ..issue
        };
        assert!(row(&opened).ends_with("\tbug, ui\topened by you\t"));
    }

    #[test]
    fn a_count_not_read_is_never_said_as_none() {
        assert_eq!(comments(None), "");
        assert_eq!(comments(Some(0)), "0 comments");
        assert_eq!(comments(Some(1)), "1 comment");
        assert_eq!(comments(Some(12)), "12 comments");
    }

    #[test]
    fn a_list_says_when_its_filter_picks_more_than_it_holds() {
        assert_eq!(
            more(50, Some(230)).as_deref(),
            Some("50 of 230 listed: --search finds the others, --limit lists up to 200")
        );
        assert_eq!(more(6, Some(6)), None);
        assert_eq!(more(50, None), None, "not read");
    }
}
