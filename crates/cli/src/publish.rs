//! `swarmed task commit` and `swarmed task push`: each goes through the repository's own
//! `commit` or `push` hook first, if it has one, and prints what the hook prints as it comes.
//!
//! One that does not pass ends the command with a failure and nothing committed or pushed.
//! There is no option to go past it: that is the user's to do, and an agent runs this command
//! as easily as a user does. The message says where it can be done.

use std::fmt::Write;

use anyhow::{Result, anyhow};
use swarmed_core::{Core, HookRun, HookState, PublishHook, Published};
use tokio::signal::unix::{Signal, SignalKind, signal};

use crate::{aside, hook_line, say};

/// Commits a task's work and says what is left to push.
pub(crate) async fn commit(core: &Core, project: &str, name: &str, message: &str) -> Result<()> {
    let committing = core.task_commit(project, name, message, false, &hook_line);
    said(
        core,
        (project, name),
        interruptible(core, committing).await?,
    )?;
    let left = core.task_unpublished(project, name).await?;
    let on = left.branch.as_deref().unwrap_or("no branch");
    say(&format!(
        "committed on {on}; {} commit(s) to push",
        left.unpushed
    ));
    Ok(())
}

/// Pushes the branch a task's worktree is on.
pub(crate) async fn push(core: &Core, project: &str, name: &str) -> Result<()> {
    let pushing = core.task_push(project, name, false, &hook_line);
    said(core, (project, name), interruptible(core, pushing).await?)?;
    say("pushed");
    Ok(())
}

/// The signals that ask this command to end: Ctrl-C, being told to by another program, such as
/// an agent whose command took too long, and its terminal closing.
struct Asked {
    interrupted: Signal,
    terminated: Signal,
    hung_up: Signal,
}

impl Asked {
    fn listening() -> std::io::Result<Self> {
        Ok(Self {
            interrupted: signal(SignalKind::interrupt())?,
            terminated: signal(SignalKind::terminate())?,
            hung_up: signal(SignalKind::hangup())?,
        })
    }

    /// Waits for the first of them.
    async fn first(&mut self) {
        tokio::select! {
            _ = self.interrupted.recv() => {}
            _ = self.terminated.recv() => {}
            _ = self.hung_up.recv() => {}
        }
    }
}

/// Waits for a commit or a push. Asked to end, it ends its hook with everything the hook
/// started, and the commit or push is then held. Ctrl-C once more stops waiting for that; the
/// other two do not, since a terminal that closes and a program that ends another can each say
/// so twice. The hook runs in a process group of its own, which none of them reaches by itself.
async fn interruptible(
    core: &Core,
    publishing: impl Future<Output = swarmed_core::Result<Published>>,
) -> Result<Published> {
    let mut asked = Asked::listening()?;
    let mut publishing = std::pin::pin!(publishing);
    tokio::select! {
        published = &mut publishing => return Ok(published?),
        () = asked.first() => {}
    }
    aside("stopping; Ctrl-C again to stop waiting for it");
    let stopping = async {
        core.publish_hooks_stop_all().await;
        publishing.await
    };
    tokio::select! {
        published = stopping => Ok(published?),
        _ = asked.interrupted.recv() => {
            Err(anyhow!("interrupted while the hook was stopping"))
        }
    }
}

/// Says that the hook passed, if one ran, or fails with why it holds the commit or push.
fn said(core: &Core, (project, name): (&str, &str), published: Published) -> Result<()> {
    match published {
        Published::Done => {
            let runs = core.task_hook_runs(project, name)?;
            if let Some(passed) = runs.last().and_then(passed) {
                say(&passed);
            }
            Ok(())
        }
        Published::Held { run } => Err(anyhow!(held(&run))),
    }
}

/// That `run` passed and how long it took, in a line.
fn passed(run: &HookRun) -> Option<String> {
    let took = std::time::Duration::from_millis(run.took?);
    (run.state == HookState::Passed).then(|| {
        format!(
            "the `{}` hook passed in {:.1} s",
            run.hook.as_str(),
            took.as_secs_f64()
        )
    })
}

/// Why `run` holds what it stands before, and for one that failed, where the user can go past
/// it.
fn held(run: &HookRun) -> String {
    let (done, anyway) = match run.hook {
        PublishHook::Commit => ("committed", "Commit anyway"),
        PublishHook::Push => ("pushed", "Push anyway"),
    };
    let (reason, failed) = match &run.state {
        HookState::Failed { reason } => (reason.as_str(), true),
        HookState::Stopped { reason, .. } => (reason.as_str(), false),
        // Neither holds anything.
        HookState::Waiting | HookState::Running | HookState::Passed => ("", false),
    };
    let mut said = format!("{reason} Nothing was {done}.");
    if failed {
        write!(
            said,
            " Fix what it found and try again. Only the user can go past it: with \"{anyway}\" \
             in Swarmed's window, or with their own `git` in the task's terminal."
        )
        .ok();
    }
    said
}

#[cfg(test)]
mod tests {
    use swarmed_core::HookStop;

    use super::*;

    fn run(hook: PublishHook, state: HookState) -> HookRun {
        HookRun {
            id: 1,
            task_id: 1,
            hook,
            session: None,
            state,
            began: 0,
            took: Some(3249),
            output: String::new(),
            from: 0,
            to: 0,
        }
    }

    #[test]
    fn one_that_passed_is_said_with_how_long_it_took() {
        let ended = run(PublishHook::Push, HookState::Passed);
        assert_eq!(
            passed(&ended).as_deref(),
            Some("the `push` hook passed in 3.2 s")
        );
    }

    #[test]
    fn one_that_failed_says_where_the_user_goes_past_it_and_a_stopped_one_does_not() {
        let failed = HookState::Failed {
            reason: "`commit` failed: it exited with status 1.".to_string(),
        };
        let failed = run(PublishHook::Commit, failed);
        assert_eq!(passed(&failed), None);
        let said = held(&failed);
        assert!(
            said.starts_with("`commit` failed: it exited with status 1. Nothing was committed."),
            "{said}"
        );
        assert!(
            said.contains("\"Commit anyway\" in Swarmed's window"),
            "{said}"
        );
        // An agent reads it as easily as the user.
        assert!(said.contains("Only the user can go past it"), "{said}");
        let stopped = HookState::Stopped {
            why: HookStop::Asked,
            reason: "Stopped.".to_string(),
        };
        assert_eq!(
            held(&run(PublishHook::Push, stopped)),
            "Stopped. Nothing was pushed."
        );
    }
}
