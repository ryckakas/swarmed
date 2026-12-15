//! `swarmed issue`: a repository's issues, listed or read whole, from where they come from:
//! GitHub through your own `gh`, a Linear team or a Jira site (`swarmed issue source`). Linear
//! and Jira are read with Swarmed's own sign-in (`swarmed issue sign-in`), kept in the keychain.
//!
//! An issue is named as the core reads it ([`IssueRef`]): `12` or `#12` for GitHub's, a key such
//! as `ENG-123` for the repository's tracker's. `task new --issue` and `schedule add --issue`
//! read it the same way ([`issue_ref`], [`recorded`]).

use anyhow::Result;
use clap::{Args, Subcommand};
use swarmed_core::{
    Core, ISSUES_LISTED, Issue, IssueDetail, IssueFilter, IssueRef, IssueSource, IssueState,
    IssueWho, Tracker, TrackerIssue, TrackerSignIn,
};

use crate::{aside, printable, say};

#[derive(Debug, Subcommand)]
pub(crate) enum IssueCommand {
    /// List a repository's open issues, from where they come from (`swarmed issue source`), the
    /// latest changed first. When they cannot be asked for, as without `gh` or for a
    /// repository that is not on GitHub, nothing is listed and that is said.
    List(ListArgs),
    /// Print one issue whole: what it says, and its comments.
    Show {
        project: String,
        /// The issue: a GitHub issue's number (`12`), or a key of the repository's tracker
        /// (`ENG-123`).
        #[arg(value_parser = issue_ref)]
        issue: IssueRef,
    },
    /// Say where a repository's issues come from, or set it: GitHub, a Linear team, or a Jira
    /// site's project or JQL filter. Tasks already made keep the issue they record.
    Source(SourceArgs),
    /// Sign Swarmed in to Linear or Jira, to read their issues and nothing else: the address
    /// of the tracker's consent page is printed and opened in your browser, and Swarmed waits
    /// there for you to agree, at most five minutes. The sign-in is kept in the macOS keychain.
    SignIn {
        /// linear or jira.
        #[arg(value_parser = tracker)]
        tracker: Tracker,
    },
    /// Sign Swarmed out of Linear or Jira: its sign-in leaves the keychain.
    SignOut {
        /// linear or jira.
        #[arg(value_parser = tracker)]
        tracker: Tracker,
    },
    /// Say, for each tracker, who Swarmed is signed in to it as, if anyone.
    SignIns,
}

/// Reads a tracker's name: `linear` or `jira`.
fn tracker(text: &str) -> std::result::Result<Tracker, String> {
    Tracker::parse(&text.to_ascii_lowercase()).ok_or_else(|| "use linear or jira".to_string())
}

/// What `swarmed issue source` is given.
#[derive(Debug, Args)]
pub(crate) struct SourceArgs {
    project: String,
    /// Where its issues are to come from; without it, where they come from now is said.
    #[command(subcommand)]
    set: Option<SourceSet>,
}

/// Where a repository's issues are to come from.
#[derive(Debug, Subcommand)]
pub(crate) enum SourceSet {
    /// GitHub's issues, through your own `gh`, as every repository's are until another source
    /// is set.
    Github,
    /// A Linear team's issues.
    Linear {
        /// The team, by its key (`ENG`), name or id.
        team: String,
    },
    /// A Jira site's project's issues, or those a JQL filter picks there.
    Jira {
        /// The site, by its hostname: `acme.atlassian.net`.
        site: String,
        /// The project, by its key: `TEAM`.
        #[arg(long, required_unless_present = "jql", conflicts_with = "jql")]
        project: Option<String>,
        /// A JQL filter, without `ORDER BY`: Swarmed adds the list's own conditions and order.
        #[arg(long)]
        jql: Option<String>,
    },
}

impl SourceSet {
    fn source(self) -> IssueSource {
        match self {
            Self::Github => IssueSource::Github,
            Self::Linear { team } => IssueSource::Linear { team },
            Self::Jira { site, project, jql } => IssueSource::Jira { site, project, jql },
        }
    }
}

/// Reads an issue as the command line names it: `12` or `#12` for GitHub's, a key such as
/// `ENG-123` for a tracker's, as [`IssueRef`] reads it. No issue's number is 0.
pub(crate) fn issue_ref(text: &str) -> std::result::Result<IssueRef, String> {
    match text.parse() {
        Ok(IssueRef::Number(0)) => Err("an issue's number starts at 1".to_string()),
        Ok(issue) => Ok(issue),
        Err(why) => Err(why.to_string()),
    }
}

/// What a task records for `issue`: GitHub's issue by its number; by its key, the issue of the
/// tracker the repository's issues come from, as `tracker_issue_of` (the core's
/// `Core::tracker_issue_of` for the repository) says, asked only then. A key is refused for a
/// repository whose issues are on GitHub.
pub(crate) fn recorded(
    issue: Option<IssueRef>,
    tracker_issue_of: impl FnOnce(&str) -> swarmed_core::Result<TrackerIssue>,
) -> Result<(Option<u64>, Option<TrackerIssue>)> {
    match issue {
        None => Ok((None, None)),
        Some(IssueRef::Number(number)) => Ok((Some(number), None)),
        Some(IssueRef::Key(key)) => Ok((None, Some(tracker_issue_of(&key)?))),
    }
}

/// The issue a task is for, as a line says it: `issue #12`, `Linear issue ENG-123`; nothing
/// for none.
pub(crate) fn issue_said(number: Option<u64>, tracker: Option<&TrackerIssue>) -> Option<String> {
    let github = number.map(|number| format!("issue #{number}"));
    let tracker = tracker.map(|issue| format!("{} issue {}", issue.tracker.said(), issue.key));
    let said: Vec<String> = github.into_iter().chain(tracker).collect();
    (!said.is_empty()).then(|| said.join(" and "))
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
    /// Only those with these words: in GitHub's search syntax for GitHub (`label:bug login`),
    /// plain words for a tracker.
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
        IssueCommand::Show { project, issue } => {
            show(&core.project_issue(&project, &issue).await?);
            Ok(())
        }
        IssueCommand::Source(args) => source(core, args),
        IssueCommand::SignIn { tracker } => sign_in(core, tracker).await,
        IssueCommand::SignOut { tracker } => {
            core.tracker_sign_out(tracker)?;
            say(&format!("{}: {}", tracker.said(), standing(None)));
            Ok(())
        }
        IssueCommand::SignIns => {
            for sign_in in core.tracker_sign_ins()? {
                let who = sign_in.who.as_deref();
                say(&printable(&format!(
                    "{}\t{}",
                    sign_in.tracker.name(),
                    standing(who)
                )));
            }
            Ok(())
        }
    }
}

/// Signs Swarmed in to `tracker`: prints the consent page's address and opens it in the
/// browser, then waits for the browser to come back and says who is signed in.
async fn sign_in(core: &Core, tracker: Tracker) -> Result<()> {
    let start = core.tracker_sign_in_start(tracker).await?;
    aside(&format!(
        "sign in to {} in your browser, at this address:",
        tracker.said()
    ));
    say(&printable(&start.url));
    if let Err(why) = swarmed_core::open_link(&start.url) {
        aside(&printable(&format!("it could not be opened: {why}")));
    }
    aside("waiting for the browser to come back, at most five minutes");
    let TrackerSignIn { tracker, who } = core.tracker_sign_in_finish(&start.id).await?;
    say(&printable(&format!(
        "{}: {}",
        tracker.said(),
        standing(who.as_deref())
    )));
    Ok(())
}

/// How a tracker's sign-in stands, from who it is: `signed in as Ana`, `signed in` when the
/// tracker did not say who, or `not signed in`.
fn standing(who: Option<&str>) -> String {
    match who {
        None => "not signed in".to_string(),
        Some("") => "signed in".to_string(),
        Some(who) => format!("signed in as {who}"),
    }
}

/// What is said under a list that is empty for want of a sign-in: the command that signs in.
fn sign_in_hint(tracker: Option<Tracker>) -> Option<String> {
    tracker.map(|tracker| format!("sign in with `swarmed issue sign-in {}`", tracker.name()))
}

/// Says where a repository's issues come from, or sets it and says where they come from now.
fn source(core: &Core, args: SourceArgs) -> Result<()> {
    let SourceArgs { project, set } = args;
    let Some(set) = set else {
        say(&printable(&core.issue_source(&project)?.said()));
        return Ok(());
    };
    let kept = core.issue_source_set(&project, &set.source())?;
    say(&printable(&format!(
        "`{project}`'s issues now come from {}",
        kept.said()
    )));
    Ok(())
}

/// One line for an issue, its fields apart by tabs: `#` and its number, or a tracker's key,
/// then state, title, labels, whether it is yours (`yours`), and how many comments it has
/// (`comments`).
fn row(issue: &Issue) -> String {
    let state = match issue.state {
        IssueState::Open => "open",
        IssueState::Closed => "closed",
    };
    let named = issue
        .key
        .clone()
        .unwrap_or_else(|| format!("#{}", issue.number));
    let line = format!(
        "{named}\t{state}\t{}\t{}\t{}\t{}",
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
        if let Some(hint) = sign_in_hint(listed.sign_in) {
            aside(&hint);
        }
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
            key: None,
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
            ..issue.clone()
        };
        assert!(row(&opened).ends_with("\tbug, ui\topened by you\t"));
        // A tracker's issue is named by its key.
        let keyed = Issue {
            key: Some("ENG-12".to_string()),
            ..issue
        };
        assert!(
            row(&keyed).starts_with("ENG-12\tclosed\t"),
            "{}",
            row(&keyed)
        );
    }

    #[test]
    fn an_issue_is_named_by_number_or_by_key() {
        assert_eq!(issue_ref("#12"), Ok(IssueRef::Number(12)));
        assert_eq!(
            issue_ref("eng-123"),
            Ok(IssueRef::Key("ENG-123".to_string()))
        );
        assert!(issue_ref("0").is_err());
        assert!(issue_ref("eng").is_err());
        let linear = |key: &str| TrackerIssue::new(Tracker::Linear, key);
        let unasked = |_: &str| -> swarmed_core::Result<TrackerIssue> { panic!("nothing to ask") };
        assert_eq!(recorded(None, unasked).expect("none"), (None, None));
        let number = recorded(Some(IssueRef::Number(12)), unasked).expect("GitHub's");
        assert_eq!(number, (Some(12), None));
        let key = Some(IssueRef::Key("ENG-1".to_string()));
        let tracker = TrackerIssue::new(Tracker::Linear, "ENG-1").expect("a key");
        assert_eq!(
            recorded(key.clone(), linear).expect("Linear's"),
            (None, Some(tracker.clone()))
        );
        let on_github = |key: &str| -> swarmed_core::Result<TrackerIssue> {
            Err(swarmed_core::Error::Issue(format!(
                "this repository's issues are on GitHub: {key} is none of them"
            )))
        };
        let refused = recorded(key, on_github).expect_err("on GitHub");
        assert!(refused.to_string().contains("on GitHub"), "{refused}");
        assert_eq!(issue_said(None, None), None);
        assert_eq!(issue_said(Some(12), None).as_deref(), Some("issue #12"));
        assert_eq!(
            issue_said(None, Some(&tracker)).as_deref(),
            Some("Linear issue ENG-1")
        );
    }

    #[test]
    fn a_sign_in_is_said_as_it_stands() {
        assert_eq!(tracker("Linear"), Ok(Tracker::Linear));
        assert_eq!(tracker("jira"), Ok(Tracker::Jira));
        assert!(tracker("github").is_err());
        assert_eq!(standing(None), "not signed in");
        assert_eq!(standing(Some("")), "signed in");
        assert_eq!(standing(Some("Ana")), "signed in as Ana");
        assert_eq!(sign_in_hint(None), None);
        assert_eq!(
            sign_in_hint(Some(Tracker::Jira)).as_deref(),
            Some("sign in with `swarmed issue sign-in jira`")
        );
    }

    #[test]
    fn a_source_is_given_as_the_core_keeps_it() {
        use clap::Parser;

        #[derive(Debug, Parser)]
        struct Cli {
            #[command(subcommand)]
            command: IssueCommand,
        }
        let source = |words: &[&str]| {
            let words = ["swarmed", "source"].iter().chain(words);
            match Cli::try_parse_from(words).map(|cli| cli.command) {
                Ok(IssueCommand::Source(args)) => Some(args.set.map(SourceSet::source)),
                _ => None,
            }
        };
        assert_eq!(source(&["demo"]), Some(None));
        assert_eq!(source(&["demo", "github"]), Some(Some(IssueSource::Github)));
        assert_eq!(
            source(&["demo", "linear", "ENG"]),
            Some(Some(IssueSource::Linear {
                team: "ENG".to_string()
            }))
        );
        let jira = |project: Option<&str>, jql: Option<&str>| {
            Some(Some(IssueSource::Jira {
                site: "acme.atlassian.net".to_string(),
                project: project.map(String::from),
                jql: jql.map(String::from),
            }))
        };
        let site = "acme.atlassian.net";
        assert_eq!(
            source(&["demo", "jira", site, "--project", "TEAM"]),
            jira(Some("TEAM"), None)
        );
        assert_eq!(
            source(&["demo", "jira", site, "--jql", "labels = ui"]),
            jira(None, Some("labels = ui"))
        );
        assert_eq!(source(&["demo", "jira", site]), None, "neither");
        let both = ["demo", "jira", site, "--project", "T", "--jql", "x"];
        assert_eq!(source(&both), None, "both");
        assert_eq!(source(&["demo", "linear"]), None, "no team");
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
