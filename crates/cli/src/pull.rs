//! `swarmed task pull`: a task's pull request and its checks, once or followed, what its
//! failed checks reported, or the message to send an agent about what holds it back; or
//! sending its news to the agent by itself resumed. For a group's task, each member's pull
//! request, under its repository's name.

use std::time::Duration;

use anyhow::Result;
use clap::Args;
use swarmed_core::agent::AgentEvent;
use swarmed_core::{
    Check, CheckOutcome, Core, Pull, PullChange, PullFixes, PullState, SessionEvent, pull_wait,
    times,
};
use tokio::sync::broadcast::error::RecvError;
use tokio::time::Instant;

use crate::{aside, printable, say};

/// How often what other Swarmed processes wrote is looked for while following, as the app
/// does: the app may read the pull request first and record what changed.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// Prints a pull request and its checks. Its title is its author's and a check's name the
/// reporting app's, so neither reaches the terminal as written.
fn print(pull: &Pull) {
    let draft = if pull.draft { ", draft" } else { "" };
    let conflicts = if pull.conflicts {
        ", conflicts with its base"
    } else {
        ""
    };
    say(&printable(&format!(
        "#{} {:?}{draft}{conflicts}  {}\n{}",
        pull.number, pull.state, pull.title, pull.url
    )));
    for check in &pull.checks {
        say(&printable(&check_line(check)));
    }
}

/// A check in one line: how it came out, its name, and `required` where a rule of the
/// repository requires it. Whether one is was read with the pull request; one not read says
/// nothing either way.
fn check_line(check: &Check) -> String {
    let required = if check.required == Some(true) {
        "\trequired"
    } else {
        ""
    };
    format!("{:?}\t{}{required}", check.outcome, check.name)
}

/// What `swarmed task pull` is given. Of a group's task, only its members' pull requests are
/// shown: what the flags ask is asked of a member, in its repository.
#[derive(Debug, Args)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a flag of its own on the command line"
)]
pub(crate) struct PullArgs {
    project: String,
    name: String,
    /// Keep following it until Ctrl-C, and print each change: checks failing or all passing,
    /// a review or a comment from someone else, a conflict, a merge or a close, and sending
    /// its news to the agent by itself pausing, resuming or failing.
    #[arg(long)]
    follow: bool,
    /// Print what each failed check reported instead, read now through `gh` from its check
    /// run: its output, else its annotations. What this reads is never kept, and never told to
    /// an agent.
    #[arg(long, conflicts_with = "follow")]
    summaries: bool,
    /// Resume sending its news to the agent by itself (`fix_pull_requests`), paused at its
    /// cap. What came while it was paused is not sent: the next look takes stock.
    #[arg(long, conflicts_with_all = ["follow", "summaries"])]
    resume: bool,
    /// Print instead what the app's Send to this session puts into the message box, for an
    /// agent to fix: its failed checks with the last lines of their logs, and a conflict with
    /// its base, to merge in. It asks the agent to push nothing, or with Push the fixes on
    /// (`push_pull_request_fixes`) to push its fix. Nothing is sent.
    #[arg(long, conflicts_with_all = ["follow", "summaries", "resume"])]
    message: bool,
}

/// Prints a task's pull request and its checks, once, or follows it.
pub(crate) async fn run(core: &Core, args: &PullArgs) -> Result<()> {
    let PullArgs {
        project,
        name,
        follow,
        summaries,
        resume,
        message,
    } = args;
    if *follow {
        self::follow(core, project, name).await
    } else if *summaries {
        self::summaries(core, project, name).await
    } else if *resume {
        self::resume(core, project, name)
    } else if *message {
        self::message(core, project, name).await
    } else if core.project(project)?.group {
        show_members(core, project, name).await
    } else {
        show(core, project, name).await
    }
}

/// Prints each member's pull request of a group's task, under its repository's name, as
/// [`show`] prints a task's.
async fn show_members(core: &Core, project: &str, name: &str) -> Result<()> {
    let (_, task) = core.task(project, name)?;
    for member in core.group_task_members(&task)? {
        say(&format!("{}:", member.repository));
        show(core, &member.repository, &member.task.name).await?;
    }
    Ok(())
}

/// Prints the message to send an agent about what holds a task's pull request back, as the app
/// puts it into the message box; nothing is sent. It is for no session in particular, so a
/// member of a group task's asks for the fix in its repository's worktree by name alone. Logs
/// and names in it are GitHub's, so it does not reach the terminal as written.
async fn message(core: &Core, project: &str, name: &str) -> Result<()> {
    let message = core.task_pull_failure(project, name, None).await?;
    say(&printable(&message));
    Ok(())
}

/// Resumes sending a task's pull request news to its agent by itself, if it paused at the cap,
/// and says what it did.
fn resume(core: &Core, project: &str, name: &str) -> Result<()> {
    let before = core.task_pull_fixes(project, name)?;
    if before.as_ref().is_some_and(|fixes| fixes.paused) {
        core.task_pull_resume(project, name)?;
        say(
            "resumed: its news goes to the agent unasked again, from what comes next; what came \
             while it was paused is not sent",
        );
    } else if core.settings()?.fix_pull_requests {
        say("not paused: nothing to resume");
    } else {
        say("sending pull request news by itself is off (`fix_pull_requests`): nothing to resume");
    }
    Ok(())
}

/// How a pause is said that came of sending without the user, in place of within an hour.
const WITHOUT_YOU: &str = "without a message from you";

/// The line saying that sending a task's news to its agent by itself paused, and how to
/// resume it; none while it is not paused.
fn paused_line(fixes: &PullFixes, project: &str, name: &str) -> Option<String> {
    if !fixes.paused {
        return None;
    }
    let within = if fixes.without_you {
        WITHOUT_YOU
    } else if fixes.sent_last_hour >= fixes.per_hour {
        "in the last hour"
    } else {
        "in an hour"
    };
    let or_you = if fixes.without_you {
        "a message of yours in the task or "
    } else {
        ""
    };
    Some(format!(
        "paused: its news went to the agent unasked {} {within}, the most it may; \
         {or_you}`swarmed task pull {project} {name} --resume` resumes it",
        times(fixes.per_hour)
    ))
}

/// Prints the failed checks of a task's pull request, each with what it reported where that
/// could be read. Whoever runs CI on the repository writes that, so it does not reach the
/// terminal as written.
async fn summaries(core: &Core, project: &str, name: &str) -> Result<()> {
    let failed = core.task_pull_check_summaries(project, name).await?;
    if failed.is_empty() {
        say("no check failed");
    }
    for check in &failed {
        say(&printable(&summary_line(check)));
    }
    Ok(())
}

/// A failed check in one line: its name, then what it reported, if that was read.
fn summary_line(check: &Check) -> String {
    match &check.summary {
        Some(summary) => format!("{}\t{summary}", check.name),
        None => check.name.clone(),
    }
}

/// Prints a task's pull request and its checks, once, and a line if sending its news to the
/// agent by itself paused.
async fn show(core: &Core, project: &str, name: &str) -> Result<()> {
    let Some(pull) = core.task_pull(project, name).await? else {
        say("no pull request");
        return Ok(());
    };
    print(&pull);
    let fixes = core.task_pull_fixes(project, name)?;
    let open = pull.state == PullState::Open;
    let paused = fixes.and_then(|fixes| paused_line(&fixes, project, name));
    if let Some(line) = paused.filter(|_| open) {
        say(&printable(&line));
    }
    Ok(())
}

/// Follows a task's pull request until Ctrl-C: prints it, then each change as it is heard,
/// whichever Swarmed read it, and a line whenever its checks stand otherwise. Looks as often
/// as the app's follower would, later and later while `gh` fails.
async fn follow(core: &Core, project: &str, name: &str) -> Result<()> {
    let (_, task) = core.task(project, name)?;
    let mut bus = core.subscribe();
    let first = core.task_pull_look(project, name).await?;
    match &first {
        Some(pull) => print(pull),
        None => say("no pull request: the worktree is on no branch"),
    }
    let mut followed = Followed {
        task: task.id,
        group_task: task.group_task,
        url: first.as_ref().map(|pull| pull.url.clone()),
    };
    let mut next = Instant::now() + pull_wait(first.as_ref(), 0);
    let mut failures = 0;
    let mut looks = tokio::time::interval(LOOK_EVERY);
    loop {
        tokio::select! {
            published = bus.recv() => match published {
                Ok(published) => followed.heard(core, &published),
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return Ok(()),
            },
            _ = looks.tick() => {
                // One that failed is made again at the next look.
                core.notice_others().ok();
                if Instant::now() < next {
                    continue;
                }
                let looked = core.task_pull_look(project, name).await;
                match &looked {
                    Ok(_) => failures = 0,
                    Err(error) => {
                        if failures == 0 {
                            aside(&format!("could not read the pull request: {error}"));
                        }
                        failures += 1;
                    }
                }
                let pull = looked.ok().flatten();
                next = Instant::now() + pull_wait(pull.as_ref(), failures);
            },
            _ = tokio::signal::ctrl_c() => return Ok(()),
        }
    }
}

/// The task whose pull request is followed, and what tells its news from others'.
struct Followed {
    /// The task's id.
    task: i64,
    /// Its group's task, for a member: its news may be recorded in that task's sessions.
    group_task: Option<i64>,
    /// Its pull request's address, as last read.
    url: Option<String>,
}

impl Followed {
    /// Prints what an event says of the task's pull request, if it says anything of it.
    fn heard(&mut self, core: &Core, published: &SessionEvent) {
        match &published.event {
            AgentEvent::PullRead {
                task_id,
                pull: Some(pull),
            } if *task_id == self.task => {
                self.url = Some(pull.url.clone());
                say(&standing(pull));
            }
            AgentEvent::PullChanged {
                number,
                url,
                change,
            } if self.ours(core, published.session_id, url) => {
                say(&printable(&changed(None, *number, change)));
            }
            _ => {}
        }
    }

    /// Whether news of pull request `url` recorded in session `id` is of the task's: recorded
    /// in one of its sessions, or for a member in one of its group's task's, of its address.
    fn ours(&self, core: &Core, id: i64, url: &str) -> bool {
        let Ok(session) = core.session(id) else {
            return false;
        };
        session.task_id == self.task
            || (Some(session.task_id) == self.group_task && self.url.as_deref() == Some(url))
    }
}

/// How a pull request stands, in one line: `#142 Open: 3 passed, 1 failed, 1 running`.
fn standing(pull: &Pull) -> String {
    let count = |outcome| pull.checks.iter().filter(|c| c.outcome == outcome).count();
    let counts = [
        (CheckOutcome::Passed, "passed"),
        (CheckOutcome::Failed, "failed"),
        (CheckOutcome::Running, "running"),
    ];
    let said: Vec<String> = counts
        .into_iter()
        .map(|(outcome, word)| (count(outcome), word))
        .filter(|(n, _)| *n > 0)
        .map(|(n, word)| format!("{n} {word}"))
        .collect();
    let checks = if said.is_empty() {
        "no checks".to_string()
    } else {
        said.join(", ")
    };
    format!("#{} {:?}: {checks}", pull.number, pull.state)
}

/// What changed on pull request `number`, in one line: `pull request #142: checks failed:
/// Test`, or with the repository it is of, for news in a group task's session, `pull request
/// api#142: merged`. Who, never what they wrote.
pub(crate) fn changed(repository: Option<&str>, number: u64, change: &PullChange) -> String {
    let what = match change {
        PullChange::ChecksFailed { checks } => format!("checks failed: {}", checks.join(", ")),
        PullChange::ChecksPassed => "all checks passed".to_string(),
        PullChange::ChangesRequested { by } => format!("changes requested by {}", by.join(", ")),
        PullChange::Approved { by } => format!("approved by {}", by.join(", ")),
        PullChange::Reviewed { by } => format!("reviewed by {}", by.join(", ")),
        PullChange::Commented { by } => format!("comment from {}", by.join(", ")),
        PullChange::Conflicts => "conflicts with its base".to_string(),
        PullChange::Merged => "merged".to_string(),
        PullChange::Closed => "closed".to_string(),
        PullChange::FixesPaused {
            per_hour,
            without_you,
        } => {
            let (within, until) = if *without_you {
                (WITHOUT_YOU, "you write in the task or resume it")
            } else {
                ("in an hour", "resumed")
            };
            format!(
                "its news went to the agent unasked {} {within}: paused until {until} \
                 (`swarmed task pull --resume`)",
                times(*per_hour)
            )
        }
        PullChange::FixesResumed => "its news goes to the agent unasked again".to_string(),
        PullChange::FixNotSent { why } => {
            format!("could not send its news to the agent: {why}")
        }
    };
    let repository = repository.unwrap_or_default();
    format!("pull request {repository}#{number}: {what}")
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;

    #[derive(Debug, Parser)]
    struct Cli {
        #[command(flatten)]
        args: PullArgs,
    }

    /// `swarmed task pull` with `words` after it, as read, or `None` if it is refused.
    fn pull(words: &[&str]) -> Option<PullArgs> {
        let words = ["pull"].iter().chain(words);
        Cli::try_parse_from(words).ok().map(|cli| cli.args)
    }

    #[test]
    fn resuming_is_asked_alone() {
        let args = pull(&["demo", "one", "--resume"]).expect("parses");
        assert!(args.resume && !args.follow && !args.summaries);
        assert!(pull(&["demo", "one", "--resume", "--follow"]).is_none());
        assert!(pull(&["demo", "one", "--resume", "--summaries"]).is_none());
    }

    #[test]
    fn the_message_is_asked_alone() {
        let args = pull(&["demo", "one", "--message"]).expect("parses");
        assert!(args.message && !args.follow && !args.summaries && !args.resume);
        for other in ["--follow", "--summaries", "--resume"] {
            assert!(
                pull(&["demo", "one", "--message", other]).is_none(),
                "{other}"
            );
        }
    }

    #[test]
    fn a_change_is_one_line_that_names_who_and_which() {
        let checks = vec!["Test".to_string(), "Lint".to_string()];
        assert_eq!(
            changed(None, 142, &PullChange::ChecksFailed { checks }),
            "pull request #142: checks failed: Test, Lint"
        );
        let by = vec!["alice".to_string()];
        assert_eq!(
            changed(None, 7, &PullChange::Commented { by }),
            "pull request #7: comment from alice"
        );
        assert_eq!(
            changed(None, 7, &PullChange::Merged),
            "pull request #7: merged"
        );
        // In a group task's session, a member's names its repository, as its notice does.
        assert_eq!(
            changed(Some("api"), 7, &PullChange::Merged),
            "pull request api#7: merged"
        );
    }

    #[test]
    fn sending_by_itself_pausing_resuming_and_failing_is_one_line_each() {
        let paused = |without_you| PullChange::FixesPaused {
            per_hour: 3,
            without_you,
        };
        assert_eq!(
            changed(None, 142, &paused(false)),
            "pull request #142: its news went to the agent unasked 3 times in an hour: paused \
             until resumed (`swarmed task pull --resume`)"
        );
        assert_eq!(
            changed(None, 142, &paused(true)),
            "pull request #142: its news went to the agent unasked 3 times without a message \
             from you: paused until you write in the task or resume it (`swarmed task pull \
             --resume`)"
        );
        assert_eq!(
            changed(None, 142, &PullChange::FixesResumed),
            "pull request #142: its news goes to the agent unasked again"
        );
        let why = "session 12 is closed".to_string();
        assert_eq!(
            changed(None, 142, &PullChange::FixNotSent { why }),
            "pull request #142: could not send its news to the agent: session 12 is closed"
        );
    }

    #[test]
    fn a_pause_says_how_often_it_sent_and_how_to_resume() {
        let mut fixes = PullFixes {
            paused: false,
            per_hour: 3,
            sent_last_hour: 3,
            last_sent_at: Some(1_700_000_000),
            without_you: false,
        };
        assert_eq!(paused_line(&fixes, "demo", "one"), None);
        fixes.paused = true;
        assert_eq!(
            paused_line(&fixes, "demo", "one").as_deref(),
            Some(
                "paused: its news went to the agent unasked 3 times in the last hour, the most it \
                 may; `swarmed task pull demo one --resume` resumes it"
            )
        );
        // An hour on, it stays paused until resumed, having sent as many in an hour then.
        fixes.sent_last_hour = 0;
        fixes.per_hour = 1;
        assert_eq!(
            paused_line(&fixes, "demo", "one").as_deref(),
            Some(
                "paused: its news went to the agent unasked once in an hour, the most it may; \
                 `swarmed task pull demo one --resume` resumes it"
            )
        );
        // Paused for what it sent without the user, however long that took.
        fixes.without_you = true;
        fixes.per_hour = 3;
        assert_eq!(
            paused_line(&fixes, "demo", "one").as_deref(),
            Some(
                "paused: its news went to the agent unasked 3 times without a message from you, \
                 the most it may; a message of yours in the task or `swarmed task pull demo one \
                 --resume` resumes it"
            )
        );
    }

    #[test]
    fn a_check_a_rule_requires_says_so() {
        let mut check = Check {
            name: "Test".to_string(),
            workflow: Some("CI".to_string()),
            outcome: CheckOutcome::Failed,
            url: None,
            required: None,
            summary: None,
        };
        assert_eq!(check_line(&check), "Failed\tTest");
        check.required = Some(false);
        assert_eq!(check_line(&check), "Failed\tTest");
        check.required = Some(true);
        assert_eq!(check_line(&check), "Failed\tTest\trequired");
    }

    #[test]
    fn a_failed_check_says_what_it_reported_where_that_was_read() {
        let mut check = Check {
            name: "Test".to_string(),
            workflow: Some("CI".to_string()),
            outcome: CheckOutcome::Failed,
            url: None,
            required: None,
            summary: None,
        };
        assert_eq!(summary_line(&check), "Test");
        check.summary = Some("2 of 148 tests failed".to_string());
        assert_eq!(summary_line(&check), "Test\t2 of 148 tests failed");
    }
}
