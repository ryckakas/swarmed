//! Setting up a group's task: its members side by side, each as a task of its repository is.
//!
//! The group's task has a setup of its own ([`SetupRun`]), as every task does, and so does each
//! member: each member's runs as a task's of its repository does, in its own environment, with
//! its own snapshot, `setup` hook and stack, and all of them at once ([`side_by_side`]). The
//! group has no hooks of its own. The group's setup says what each member's says, each line
//! after its repository's name (`web: installing`), so its log and its progress
//! ([`AgentEvent::Setup`]) show every member's; and how each ended.
//!
//! The group's task is set up well only once every member is: then the messages its sessions
//! wait to send go ([`Core::send_waiting`]), when asked to. Else it is kept failed, its reason
//! naming each member that failed with that member's own (`web: ...`); a member that fails is
//! kept failed as a task of its repository is, and the others are set up, their stacks
//! started. Setting the group's task up again ([`Core::task_setup`]) sets up again, side by
//! side, every member not set up well, then decides the group's again. Stopping it
//! ([`Core::task_setup_stop`]) stops the group's setup first, then each member's, so that the
//! group's ends as stopped rather than as failed.
//!
//! A member can also be set up again on its own, as any task of its repository can. Once that
//! ends, the group's task follows its members ([`Core::group_follows_members`]): set up well
//! if every member is, else failed with each failing member's reason, worded as above. When
//! the member was set up again with `send` and that leaves every member set up well, the
//! messages the group's task's sessions wait to send go then, as its own setup would send
//! them; without `send`, they stay waiting for the group's task's own setup, or the user's
//! (`task_start_anyway`).
//!
//! [`AgentEvent::Setup`]: crate::agent::AgentEvent::Setup

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use crate::Core;
use crate::agent::{AgentEvent, Auth};
use crate::config::ProjectConfig;
use crate::error::{Error, Result};
use crate::hooks::OutputSink;
use crate::setups::{self, Setup, SetupRun, SetupStep};
use crate::store::{Project, SetupStatus, Task};
use crate::tasks::Made;

/// A group's task to set up, with its members, each with its place among the running setups.
pub(crate) struct GroupSetup {
    task: Task,
    run: SetupRun,
    members: Vec<MemberSetup>,
}

impl GroupSetup {
    /// The group's task `task`, whose setup has begun as `run`, and `members` to set up.
    pub(crate) fn new(task: Task, run: SetupRun, members: Vec<MemberSetup>) -> Self {
        Self { task, run, members }
    }

    /// The group's task.
    pub(crate) fn task(&self) -> &Task {
        &self.task
    }
}

/// A member's setup, to run beside its siblings'.
pub(crate) enum MemberSetup {
    /// A member just made: the snapshot of its environment first, as [`Core::set_up_made`]
    /// sets up a task just made.
    Made(Made, SetupRun),
    /// A member set up again, as [`Core::task_setup`] sets up a task again.
    Again {
        project: Project,
        config: ProjectConfig,
        task: Task,
        run: SetupRun,
    },
}

impl MemberSetup {
    /// The member's repository, by name.
    fn repository(&self) -> &str {
        match self {
            Self::Made(made, _) => &made.project.name,
            Self::Again { project, .. } => &project.name,
        }
    }
}

/// What a member's setup came to, with its repository's name.
type Ended = (String, Result<Task>);

/// Why a member is not set up when its setup said nothing: it never ended, cut short.
const NOT_SET_UP: &str = "not set up";

/// A setup going on, to be awaited beside others.
type Going<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

impl Core {
    /// Sets up a group's task: every member side by side, then the group's task, which is set
    /// up well only if every member is. With `send`, what the group's sessions wait to send
    /// goes then, and what each member's own wait to send goes once that member is set up.
    /// Returns the group's task, or [`Error::MembersNotSetUp`] naming each member that failed.
    pub(crate) async fn group_set_up(
        &self,
        setup: GroupSetup,
        send: Option<Auth>,
        sink: OutputSink<'_>,
    ) -> Result<Task> {
        let GroupSetup { task, run, members } = setup;
        let group = &run.setup;
        let said = |line: &str| {
            group.say(line);
            sink(line);
        };
        // While its members are set up, as a task is while its hook runs.
        group.step_to(SetupStep::Hook);
        let going = members.into_iter().map(|member| {
            let member: Going<'_, Ended> =
                Box::pin(self.member_set_up(member, send.clone(), &said));
            member
        });
        let ended = side_by_side(going.collect()).await;
        let result = self.group_set_up_ended(task, group, &ended);
        if let (Ok(task), Some(auth)) = (&result, send) {
            self.send_waiting(task, &auth, &said);
        }
        group.end(setups::setup_end(&result));
        result
    }

    /// Sets up one member, saying what it says, and how it ended, after its repository's name.
    async fn member_set_up(
        &self,
        member: MemberSetup,
        send: Option<Auth>,
        sink: OutputSink<'_>,
    ) -> Ended {
        let repository = member.repository().to_string();
        let said = |line: &str| sink(&format!("{repository}: {line}"));
        let result = match member {
            MemberSetup::Made(made, run) => self.set_up_made(made, &run, send, &said).await,
            MemberSetup::Again {
                project,
                config,
                task,
                run,
            } => {
                // Set up again only when not set up well, so never one lived in since.
                let fresh = task.setup != SetupStatus::Ok;
                self.run_setup(&project, &config, task, (fresh, &run), send, &said)
                    .await
            }
        };
        match &result {
            Ok(_) => said("set up"),
            Err(error) => said(&reason_of(error)),
        }
        (repository, result)
    }

    /// What a group's task comes to once its members' setups `ended`: stopped if its own
    /// setup was, else set up well if every member is, else failed naming each member that
    /// failed with its reason. Written down, but for a removal, which takes the task.
    fn group_set_up_ended(&self, mut task: Task, group: &Setup, ended: &[Ended]) -> Result<Task> {
        if let Some(why) = group.stopped() {
            return self.setup_stopped(task, why);
        }
        let failed: Vec<String> = ended
            .iter()
            .filter_map(|(repository, result)| {
                let error = result.as_ref().err()?;
                Some(format!("{repository}: {}", reason_of(error)))
            })
            .collect();
        if failed.is_empty() {
            self.store()
                .task_set_setup_said(task.id, SetupStatus::Ok, None)?;
            task.setup = SetupStatus::Ok;
            task.setup_reason = None;
            return Ok(task);
        }
        let reasons = failed.join("\n");
        self.store()
            .task_set_setup_said(task.id, SetupStatus::Failed, Some(&reasons))?;
        Err(Error::MembersNotSetUp {
            task: task.name,
            reasons,
        })
    }

    /// Sets group task `task` up again, as [`Core::task_setup`] does: every member not set up
    /// well, side by side, then the group's task. Refused while its setup or one of theirs
    /// runs already, here or in another Swarmed, or while a member's configuration cannot be
    /// read; nothing is begun then, so every log stays as it was.
    pub(crate) async fn group_setup_again(
        &self,
        task: Task,
        send: Option<Auth>,
        sink: OutputSink<'_>,
    ) -> Result<Task> {
        let members = self.store().tasks_of_group(task.id)?;
        let not_set_up: Vec<Task> = members
            .into_iter()
            .filter(|member| !member.archived && member.setup != SetupStatus::Ok)
            .collect();
        // Checked first and begun after: beginning a setup starts its log afresh.
        let mut all = std::iter::once(&task).chain(&not_set_up);
        if let Some(running) = all.find(|each| self.setup_runs(each)) {
            return Err(Error::SetupRunning(running.name.clone()));
        }
        let ready = not_set_up
            .into_iter()
            .filter_map(|member| self.member_ready(member).transpose());
        let ready = ready.collect::<Result<Vec<_>>>()?;
        let run = self.setup_again_begun(&task)?;
        let again = ready.into_iter().map(|member| self.member_again(member));
        let again = again.collect::<Result<_>>()?;
        self.group_set_up(GroupSetup::new(task, run, again), send, sink)
            .await
    }

    /// Member task `member` with its repository and its configuration, ready to be set up
    /// again; none for a member whose repository is not there.
    fn member_ready(&self, member: Task) -> Result<Option<(Project, ProjectConfig, Task)>> {
        let Some(project) = self.store().project_by_id(member.project_id)? else {
            return Ok(None);
        };
        let config = self.config_in(&project.name, member.environment.as_deref())?;
        Ok(Some((project, config, member)))
    }

    /// A member ready to be set up again, its setup begun, as [`Core::task_setup`] begins a
    /// task's.
    fn member_again(
        &self,
        (project, config, task): (Project, ProjectConfig, Task),
    ) -> Result<MemberSetup> {
        let run = self.setup_again_begun(&task)?;
        Ok(MemberSetup::Again {
            project,
            config,
            task,
            run,
        })
    }

    /// Has group task `id`'s setup follow its members' once one of them was set up again on
    /// its own ([`Core::task_setup`] on a member): set up well when every member is, else
    /// failed, naming each member that is not with its reason, as [`Core::group_set_up`] words
    /// it. Set up well, with `send`, what its sessions wait to send goes then, their agents
    /// started with it ([`Core::send_waiting`]); without, it stays waiting for the group's
    /// task's own setup, or the user's. Left alone while the group's own setup runs, which
    /// decides as it ends, and once it is removed.
    pub(crate) fn group_follows_members(
        &self,
        id: i64,
        send: Option<&Auth>,
        sink: OutputSink<'_>,
    ) -> Result<()> {
        let Some(task) = self.store().task_by_id(id)? else {
            return Ok(());
        };
        if task.archived || self.setup_runs(&task) {
            return Ok(());
        }
        let members = self.members_of(&task)?;
        let not_set_up = members
            .iter()
            .filter(|(_, member)| member.setup != SetupStatus::Ok);
        let reasons: Vec<String> = not_set_up
            .map(|(repository, member)| {
                let reason = member.setup_reason.as_deref().unwrap_or(NOT_SET_UP);
                format!("{}: {reason}", repository.name)
            })
            .collect();
        let (status, reasons) = if reasons.is_empty() {
            (SetupStatus::Ok, None)
        } else {
            (SetupStatus::Failed, Some(reasons.join("\n")))
        };
        self.store()
            .task_set_setup_said(task.id, status, reasons.as_deref())?;
        // No setup of its own ran to say so: every front end reads it again.
        self.live.publish_apart(AgentEvent::TreeChanged);
        if let (SetupStatus::Ok, Some(auth)) = (status, send) {
            self.send_waiting(&task, auth, sink);
        }
        Ok(())
    }

    /// Stops group task `task`'s setup and every member's, as [`Core::task_setup_stop`] stops
    /// a task's, and waits until they are over. The group's is stopped first, so that it ends
    /// as stopped. Refused, with nothing stopped, while another Swarmed alone sets one of them
    /// up ([`Error::SetupRunsElsewhere`]).
    pub(crate) async fn group_setup_stop(&self, task: &Task) -> Result<()> {
        let members = self.store().tasks_of_group(task.id)?;
        let members = members.iter().filter(|member| !member.archived);
        let all: Vec<&Task> = std::iter::once(task).chain(members).collect();
        if let Some(elsewhere) = all.iter().find(|each| self.setup_runs_elsewhere(each)) {
            return Err(Error::SetupRunsElsewhere(elsewhere.name.clone()));
        }
        let mut stopping: Vec<Arc<Setup>> = Vec::new();
        for each in all {
            stopping.extend(self.setup_stopping(each).await?);
        }
        for setup in &stopping {
            self.setup_waited(setup).await;
        }
        Ok(())
    }
}

/// Why a member's setup did not finish well, in words a user can act on.
fn reason_of(error: &Error) -> String {
    match error {
        Error::SetupStopped { why, .. } => why.reason().to_string(),
        error => setups::failure_said(error),
    }
}

/// Awaits every one of `going` at once, side by side, and returns what each came to, in
/// their order. A group's members are few, so each is polled whenever any of them is woken.
async fn side_by_side<T>(going: Vec<Going<'_, T>>) -> Vec<T> {
    let mut going: Vec<Option<Going<'_, T>>> = going.into_iter().map(Some).collect();
    let mut ended: Vec<Option<T>> = going.iter().map(|_| None).collect();
    std::future::poll_fn(|context| {
        let mut over = true;
        for (slot, end) in going.iter_mut().zip(ended.iter_mut()) {
            over &= polled(slot, end, context);
        }
        if over { Poll::Ready(()) } else { Poll::Pending }
    })
    .await;
    ended.into_iter().flatten().collect()
}

/// Polls what goes on in `slot`, if it still does, and puts what it came to in `end` once it
/// is over. Says whether it is.
fn polled<T>(
    slot: &mut Option<Going<'_, T>>,
    end: &mut Option<T>,
    context: &mut Context<'_>,
) -> bool {
    let Some(going) = slot else {
        return true;
    };
    match going.as_mut().poll(context) {
        Poll::Ready(value) => {
            *end = Some(value);
            *slot = None;
            true
        }
        Poll::Pending => false,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::sync::oneshot;

    use super::*;

    /// What `heard` says, and one.
    async fn one_more(heard: oneshot::Receiver<u32>) -> u32 {
        heard.await.unwrap_or_default() + 1
    }

    /// Tells `told` 41 after a while, and is two.
    async fn tells(told: oneshot::Sender<u32>) -> u32 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        told.send(41).ok();
        2
    }

    #[tokio::test]
    async fn what_goes_side_by_side_is_awaited_at_once_and_ends_in_order() {
        let (told, heard) = oneshot::channel::<u32>();
        // The first waits for the second: awaited one after the other, it would never end.
        let first: Going<'_, u32> = Box::pin(one_more(heard));
        let second: Going<'_, u32> = Box::pin(tells(told));
        let ended = tokio::time::timeout(Duration::from_secs(5), side_by_side(vec![first, second]));
        assert_eq!(ended.await.expect("both end"), [42, 2]);
        let none: Vec<Going<'_, u32>> = Vec::new();
        assert_eq!(side_by_side(none).await, Vec::<u32>::new());
    }
}
