//! `swarmed pr`: a repository's pull requests and issues, as the `#` menu of the message box
//! offers them, and reviewing pull requests, other people's included, through your own `gh`.

use anyhow::{Result, bail};
use clap::{ArgGroup, Args, Subcommand};
use swarmed_core::{
    Core, DiffSide, FileViewed, GitHubItem, GitHubKind, PullListKind, PullState, PullUnderReview,
    ReviewListEntry, ReviewSent, ReviewThread, ReviewToSend, Verdict,
};

use crate::{aside, printable, say};

#[derive(Debug, Subcommand)]
pub(crate) enum PrCommand {
    /// List a repository's latest changed pull requests and issues, open or not, as `#` in
    /// the message box offers them: with a number, that one; with words, those GitHub's search
    /// finds. With `--requested`, `--mine` or `--open`, the open pull requests to review
    /// instead. Without `gh`, or for a repository that is not on GitHub, nothing is listed
    /// and that is said.
    List(ListArgs),
    /// Print one pull request whole for review: what it says, its conversation, its commits,
    /// its files with their Viewed marks, and the threads on its lines, each comment with the
    /// id `swarmed pr reply` takes. Nothing is checked out.
    Show {
        project: String,
        /// The pull request's number.
        number: u64,
    },
    /// Send a review of a pull request: a verdict and a summary, on its head as it is now
    /// unless `--head` names the commit you read. Comments on lines are sent from the app.
    Review(ReviewArgs),
    /// Reply to a thread on a pull request's lines.
    Reply {
        project: String,
        /// The pull request's number.
        number: u64,
        /// The id of a comment in the thread, as `swarmed pr show` prints it.
        comment: u64,
        /// What the reply says.
        #[arg(short, long)]
        message: String,
    },
    /// Mark a file of a pull request as viewed on GitHub, as its own page does, or take the
    /// mark off.
    Viewed {
        project: String,
        /// The pull request's number.
        number: u64,
        /// The file's path in the repository.
        path: String,
        /// Take the mark off instead.
        #[arg(long)]
        not: bool,
    },
}

/// What `swarmed pr list` is given.
#[derive(Debug, Args)]
pub(crate) struct ListArgs {
    project: String,
    /// A number, or words in GitHub's search syntax.
    #[arg(conflicts_with = "review")]
    query: Option<String>,
    /// The open pull requests whose review is asked of you.
    #[arg(long, group = "review")]
    requested: bool,
    /// The open pull requests you opened.
    #[arg(long, group = "review")]
    mine: bool,
    /// Every open pull request.
    #[arg(long, group = "review")]
    open: bool,
}

impl ListArgs {
    /// The review list asked for, if one is.
    fn kind(&self) -> Option<PullListKind> {
        match (self.requested, self.mine, self.open) {
            (true, _, _) => Some(PullListKind::Requested),
            (_, true, _) => Some(PullListKind::Mine),
            (_, _, true) => Some(PullListKind::Open),
            _ => None,
        }
    }
}

/// What `swarmed pr review` is given.
#[derive(Debug, Args)]
#[command(group(
    ArgGroup::new("verdict")
        .required(true)
        .args(["approve", "request_changes", "comment"])
))]
pub(crate) struct ReviewArgs {
    project: String,
    /// The pull request's number.
    number: u64,
    /// Approve it.
    #[arg(long)]
    approve: bool,
    /// Ask for changes before it is merged; needs `-m` saying which.
    #[arg(long)]
    request_changes: bool,
    /// Comment, approving nothing; needs `-m`.
    #[arg(long)]
    comment: bool,
    /// What the review says.
    #[arg(short, long, default_value = "")]
    message: String,
    /// The commit you read, as `swarmed pr show` prints it: nothing is sent if the pull
    /// request's branch moved since.
    #[arg(long)]
    head: Option<String>,
}

impl ReviewArgs {
    fn verdict(&self) -> Verdict {
        match (self.approve, self.request_changes) {
            (true, _) => Verdict::Approve,
            (_, true) => Verdict::RequestChanges,
            _ => Verdict::Comment,
        }
    }
}

pub(crate) async fn run(core: &Core, command: PrCommand) -> Result<()> {
    match command {
        PrCommand::List(args) => match args.kind() {
            Some(kind) => list_to_review(core, &args.project, kind).await,
            None => list(core, &args.project, args.query.as_deref()).await,
        },
        PrCommand::Show { project, number } => {
            show(&core.project_review_pull(&project, number).await?);
            Ok(())
        }
        PrCommand::Review(args) => review(core, args).await,
        PrCommand::Reply {
            project,
            number,
            comment,
            message,
        } => {
            core.project_review_reply(&project, number, comment, &message)
                .await?;
            say("replied");
            Ok(())
        }
        PrCommand::Viewed {
            project,
            number,
            path,
            not,
        } => {
            core.project_review_viewed(&project, number, &path, !not)
                .await?;
            say(if not { "not viewed" } else { "viewed" });
            Ok(())
        }
    }
}

async fn list(core: &Core, project: &str, query: Option<&str>) -> Result<()> {
    let listed = core
        .project_github_items(project, query.unwrap_or_default())
        .await?;
    if let Some(why) = listed.unavailable {
        aside(&format!("nothing to list: {}", printable(&why)));
        return Ok(());
    }
    if listed.items.is_empty() {
        aside("nothing matches");
    }
    for item in &listed.items {
        say(&row(item));
    }
    Ok(())
}

/// One line for a pull request or an issue, its fields apart by tabs: number, kind, state,
/// title, and a pull request's branches.
fn row(item: &GitHubItem) -> String {
    let kind = match item.kind {
        GitHubKind::Pull => "pull request",
        GitHubKind::Issue => "issue",
    };
    let branches = match (&item.head, &item.base) {
        (Some(head), Some(base)) => format!("{head} into {base}"),
        _ => String::new(),
    };
    let line = format!(
        "#{}\t{kind}\t{}\t{}\t{branches}",
        item.number,
        item.state.word(),
        item.title.replace('\t', " ")
    );
    printable(line.trim_end())
}

async fn list_to_review(core: &Core, project: &str, kind: PullListKind) -> Result<()> {
    let listed = core.project_review_list(project, kind).await?;
    if let Some(why) = listed.unavailable {
        aside(&format!("nothing to list: {}", printable(&why)));
        return Ok(());
    }
    if listed.pulls.is_empty() {
        aside("no pull requests");
    }
    for pull in &listed.pulls {
        say(&review_row(pull));
    }
    Ok(())
}

/// The words for what a pull request's reviewers decided.
fn decided(review: Option<&str>) -> &str {
    match review {
        Some("approved") => "approved",
        Some("changes_requested") => "changes requested",
        Some("review_required") => "review required",
        Some(other) => other,
        None => "",
    }
}

/// One line for a pull request to review, its fields apart by tabs: number, author, title,
/// branches, and whether it is a draft or what its reviewers decided.
fn review_row(pull: &ReviewListEntry) -> String {
    let standing = if pull.draft {
        "draft"
    } else {
        decided(pull.review.as_deref())
    };
    let line = format!(
        "#{}\t{}\t{}\t{} into {}\t{standing}",
        pull.number,
        or_gone(&pull.author),
        pull.title.replace('\t', " "),
        pull.head,
        pull.base
    );
    printable(line.trim_end())
}

/// A login, or what stands for an account that is gone.
fn or_gone(login: &str) -> &str {
    if login.is_empty() {
        "a deleted account"
    } else {
        login
    }
}

fn state_word(state: PullState) -> &'static str {
    match state {
        PullState::Open => "open",
        PullState::Merged => "merged",
        PullState::Closed => "closed",
    }
}

/// Prints a pull request whole for review. All of it but the commit ids is someone's
/// writing, so none of it reaches the terminal as written.
fn show(pull: &PullUnderReview) {
    say(&printable(&format!(
        "#{} {}  {}",
        pull.number,
        state_word(pull.state),
        pull.title
    )));
    say(&printable(&pull.url));
    let mut about = vec![
        format!("by {}", or_gone(&pull.author)),
        format!("{} into {}", pull.head, pull.base),
        format!("head {}", pull.head_oid),
    ];
    about.extend(
        [
            pull.fork.then_some("from a fork"),
            pull.draft.then_some("draft"),
            Some(decided(pull.review.as_deref())).filter(|said| !said.is_empty()),
        ]
        .into_iter()
        .flatten()
        .map(str::to_string),
    );
    say(&printable(&about.join("; ")));
    if !pull.body.trim().is_empty() {
        say("");
        say(&printable(pull.body.trim_end()));
    }
    show_conversation(pull);
    show_files(pull);
    show_threads(&pull.threads);
}

fn show_conversation(pull: &PullUnderReview) {
    for item in &pull.conversation {
        say("");
        let verdict = item.verdict.as_deref().map_or_else(String::new, |verdict| {
            format!(", {}", verdict.replace('_', " "))
        });
        say(&printable(&format!(
            "--- {}, {}{verdict}",
            or_gone(&item.author),
            item.created_at
        )));
        if !item.body.trim().is_empty() {
            say(&printable(item.body.trim_end()));
        }
    }
    if pull.commits.is_empty() {
        return;
    }
    say("");
    say("Commits:");
    for commit in &pull.commits {
        let short = commit.oid.get(..7).unwrap_or(&commit.oid);
        say(&printable(&format!(
            "{short} {} ({})",
            commit.headline,
            or_gone(&commit.author)
        )));
    }
}

fn show_files(pull: &PullUnderReview) {
    say("");
    say("Files:");
    for file in &pull.files {
        let mark = match file.viewed {
            FileViewed::Viewed => "viewed",
            FileViewed::Unviewed => "      ",
            FileViewed::Dismissed => "changed since viewed",
        };
        say(&printable(&format!(
            "[{mark}] {} +{} -{}",
            file.path, file.additions, file.deletions
        )));
    }
    for note in [&pull.cut, &pull.diff_refused].into_iter().flatten() {
        say(&printable(note));
    }
}

/// Where a thread is, as a line: its file and line, or what stands in for a line it has not.
fn place(thread: &ReviewThread) -> String {
    let side = match thread.side {
        DiffSide::Left => " (old side)",
        DiffSide::Right => "",
    };
    match (thread.line, thread.original_line) {
        (Some(line), _) => format!("{}:{line}{side}", thread.path),
        (None, Some(was)) => format!("{} (outdated, was line {was})", thread.path),
        (None, None) => format!("{} (the whole file)", thread.path),
    }
}

/// Prints the threads by file and line; a resolved one is one line.
fn show_threads(threads: &[ReviewThread]) {
    if threads.is_empty() {
        return;
    }
    let mut sorted: Vec<&ReviewThread> = threads.iter().collect();
    sorted.sort_by_key(|thread| (thread.path.as_str(), thread.line.or(thread.original_line)));
    say("");
    say("Threads:");
    for thread in sorted {
        if thread.resolved {
            let count = thread.comments.len();
            say(&printable(&format!(
                "{} resolved, {count} comment(s)",
                place(thread)
            )));
            continue;
        }
        say(&printable(&place(thread)));
        for comment in &thread.comments {
            let body = comment.body.trim().replace('\n', "\n    ");
            say(&printable(&format!(
                "  #{} {}: {body}",
                comment.id,
                or_gone(&comment.author)
            )));
        }
    }
}

async fn review(core: &Core, args: ReviewArgs) -> Result<()> {
    let head_oid = match &args.head {
        Some(head) => head.clone(),
        None => core.project_review_head(&args.project, args.number).await?,
    };
    let review = ReviewToSend {
        head_oid: head_oid.clone(),
        verdict: args.verdict(),
        summary: args.message.clone(),
        comments: Vec::new(),
    };
    match core
        .project_review_send(&args.project, args.number, &review)
        .await?
    {
        ReviewSent::Sent { url } => {
            say(&printable(&format!("sent: {url}")));
            Ok(())
        }
        ReviewSent::HeadMoved { now } => bail!(
            "not sent: the pull request's branch moved from {head_oid} to {now} since; read it \
             again with `swarmed pr show`"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swarmed_core::ThreadComment;

    fn thread(line: Option<u32>, original_line: Option<u32>, resolved: bool) -> ReviewThread {
        ReviewThread {
            id: "T".to_string(),
            path: "src/a.rs".to_string(),
            line,
            start_line: None,
            side: DiffSide::Right,
            original_line,
            outdated: line.is_none(),
            resolved,
            can_reply: true,
            comments: vec![ThreadComment {
                id: 501,
                author: String::new(),
                body: "Why?".to_string(),
                created_at: String::new(),
            }],
        }
    }

    #[test]
    fn a_thread_is_placed_by_its_line_or_what_stands_in_for_one() {
        assert_eq!(place(&thread(Some(3), Some(3), false)), "src/a.rs:3");
        assert_eq!(
            place(&thread(None, Some(7), false)),
            "src/a.rs (outdated, was line 7)"
        );
        assert_eq!(
            place(&thread(None, None, false)),
            "src/a.rs (the whole file)"
        );
    }

    #[test]
    fn a_review_row_keeps_its_fields_apart() {
        let pull = ReviewListEntry {
            number: 12,
            title: "feat:\texport".to_string(),
            author: String::new(),
            head: "export".to_string(),
            base: "main".to_string(),
            draft: false,
            review: Some("changes_requested".to_string()),
            updated_at: String::new(),
            checks: vec![],
        };
        assert_eq!(
            review_row(&pull),
            "#12\ta deleted account\tfeat: export\texport into main\tchanges requested"
        );
    }
}
