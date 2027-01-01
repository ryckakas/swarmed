//! Sending a prompt that nobody typed now where a schedule or a watch (`watches.rs`) sends it:
//! into a session, a new session in a task, or a new task in a repository.
//!
//! - **Looked at before anything is taken** ([`Blocked`]): a place that is closed or gone (a
//!   closed session, a removed task, a repository that is gone) and a new session that cannot
//!   start (an agent or a role there is not) are said, for the sender to pause itself; a new
//!   session in a task another Swarmed sets up waits for a later look.
//! - **Through the queue, never into a turn,** as `continue_now` in `continuation.rs` sends:
//!   the prompt waits last in the session's queue, behind what the user queued, and goes at
//!   once only when the session is idle and its queue sends, which it does not while a setup
//!   here holds it or the user edits its first message. A busy session, or one another Swarmed
//!   runs, sends it when its turn ends.
//! - **Never for a message an agent ended on by itself:** while one waits first in the queue of a
//!   session that is not at work, the prompt only waits behind it ([`Went::Left`]). Each would
//!   start an agent that ends on that message again, and it is the user's to send.
//! - **Recorded as what the user wrote** ([`Origin`]): the prompt as written is the message;
//!   who sent it, and what a watch's agent is told in its place, go with it.
//! - **A new session made for nothing goes again:** one that fails to start, or to be sent
//!   its prompt, is deleted, and said ([`Went::Paused`]) for the sender to pause, so that an
//!   agent removed since does not leave an empty session behind every run. Not one whose agent's
//!   program is being replaced (`agent_upkeep.rs`): that is over soon, and the prompt waits in the
//!   session's queue until then, as one sent into a session does. A new task is
//!   started as the window's New task starts one, its prompt waiting for the setup, with what
//!   the sender set it up with ([`NewTaskPlan`]): the pull requests and issues its prompt
//!   mentions are read first, as the window reads them before it sends.

use std::path::PathBuf;
use std::sync::Arc;

use super::kinds::{Pause, PausedKind, Ran, RunKind};
use super::{ScheduleTarget, SessionSetup};
use crate::accounts::AccountChoice;
use crate::agent::{AgentEvent, Auth};
use crate::commands::leaves_mode_alone;
use crate::environments::EnvironmentChoice;
use crate::error::{Error, Result};
use crate::issues::TrackerIssue;
use crate::naming::name_from;
use crate::sessions::{Origin, SessionOptions, is_busy_status, title_from};
use crate::setups::SettingUp;
use crate::starting::Handed;
use crate::{Core, DEFAULT_AGENT, FirstSession, NewTaskOptions, hooks, queue};

/// What a task a run started is called when nothing named it and its prompt gives no words to
/// make a name of.
const UNNAMED_TASK: &str = "scheduled";

/// Whether a run can be taken now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Blocked {
    /// It can.
    No,
    /// Its place is closed or gone, or its session cannot start: the sender pauses, why.
    Pause(Pause),
    /// Another Swarmed sets its task up: it stays due, for a later look.
    Waits,
}

/// Where a run went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Went {
    /// Sent into the session at once.
    Sent(i64),
    /// Last in the session's queue, to go when it sends.
    Queued(i64),
    /// In the session's queue, whose agent ended before it had it, or ended on the message that
    /// waits first there: it goes once the user has the session go on, and nothing else sent by
    /// itself starts an agent for what an agent ended on.
    Left(i64),
    /// Into a new session, made for it.
    Started(i64),
    /// Into a new task, with its first session.
    StartedTask {
        /// The task's name.
        name: String,
        /// The task, by its id.
        task: i64,
        /// Its first session.
        session: i64,
    },
    /// Nowhere: the sender is to be paused, why.
    Paused(Pause),
}

impl Went {
    /// How it went, its kind and in words, with how late it went if it did.
    pub(crate) fn ran(&self, late: Option<&str>) -> Ran {
        let said = match self {
            Self::Sent(_) => {
                let said =
                    late.map_or_else(|| "Sent".to_string(), |late| format!("Sent {late} late"));
                return Ran::new(RunKind::Sent, said);
            }
            Self::Paused(pause) => return pause.not_sent(),
            Self::Queued(_) => "Queued behind a turn".to_string(),
            Self::Left(_) => "Queued, as its agent ended".to_string(),
            Self::Started(id) => format!("Started session {id}"),
            Self::StartedTask { name, .. } => format!("Started task {name}"),
        };
        let said = match late {
            Some(late) => format!("{said}, {late} late"),
            None => said,
        };
        Ran::new(self.kind(), said)
    }

    /// How it went, as a kind.
    const fn kind(&self) -> RunKind {
        match self {
            Self::Sent(_) => RunKind::Sent,
            Self::Queued(_) | Self::Left(_) => RunKind::Queued,
            Self::Started(_) => RunKind::StartedSession,
            Self::StartedTask { .. } => RunKind::StartedTask,
            Self::Paused(_) => RunKind::NotSent,
        }
    }

    /// The session it went to or started.
    pub(crate) const fn session(&self) -> Option<i64> {
        match self {
            Self::Sent(id) | Self::Queued(id) | Self::Left(id) | Self::Started(id) => Some(*id),
            Self::StartedTask { session, .. } => Some(*session),
            Self::Paused(_) => None,
        }
    }

    /// The task it started.
    pub(crate) const fn task(&self) -> Option<i64> {
        match self {
            Self::StartedTask { task, .. } => Some(*task),
            _ => None,
        }
    }
}

/// How a new task a run starts is made, past what every such task has.
#[derive(Debug, Default)]
pub(crate) struct NewTaskPlan<'a> {
    /// Its name and its first session's title; `None` names both after the prompt, as the
    /// window's New task does.
    pub(crate) named: Option<(String, String)>,
    /// The GitHub issue it is for, which it records (`issues.rs`).
    pub(crate) issue: Option<u64>,
    /// The Linear or Jira issue it is for, which it records (`issues/source.rs`).
    pub(crate) tracker_issue: Option<TrackerIssue>,
    /// The branch it checks out instead of making one from the base.
    pub(crate) existing_branch: Option<&'a str>,
    /// The environment it is set up in.
    pub(crate) environment: EnvironmentChoice,
    /// The account it runs on, and is named on (`accounts.rs`).
    pub(crate) account: AccountChoice,
    /// The pull request whose branch it is made on.
    pub(crate) pull: Option<u64>,
    /// The files its first message points the agent at.
    pub(crate) files: Vec<PathBuf>,
    /// The sessions its first message mentions.
    pub(crate) sessions: Vec<i64>,
    /// The pull requests and issues its first message mentions, read before it starts.
    pub(crate) github: Vec<u64>,
    /// Images pasted for its first message, each in base64.
    pub(crate) images: Vec<String>,
}

impl Core {
    /// Whether a run into `target` can be taken now: not into a closed or gone place, nor a
    /// new session that cannot start; not yet into a task another Swarmed sets up.
    pub(crate) fn blocked(&self, target: &ScheduleTarget) -> Blocked {
        match target {
            ScheduleTarget::Session { session_id } => self.session_blocked(*session_id),
            ScheduleTarget::NewSession { task_id, start } => self.task_blocked(*task_id, start),
            ScheduleTarget::NewTask {
                project_id, start, ..
            } => self.repository_blocked(*project_id, start),
        }
    }

    /// Whether a task with a session as `start` says can be started in repository `id`.
    fn repository_blocked(&self, id: i64, start: &SessionSetup) -> Blocked {
        if !matches!(self.store().project_by_id(id), Ok(Some(_))) {
            return Blocked::Pause(Pause::of(PausedKind::RepositoryGone));
        }
        self.start_blocked(start)
    }

    /// Whether session `id` can be written to: there, open, and in a task not removed.
    fn session_blocked(&self, id: i64) -> Blocked {
        let Ok(session) = self.session(id) else {
            return Blocked::Pause(Pause::of(PausedKind::SessionGone));
        };
        if self.store().session_is_closed(id).unwrap_or(false) {
            return Blocked::Pause(Pause::of(PausedKind::SessionClosed));
        }
        if self.live_task(session.task_id).is_err() {
            return Blocked::Pause(Pause::of(PausedKind::TaskRemoved));
        }
        Blocked::No
    }

    /// Whether a session as `start` says can be made in task `task_id` now.
    fn task_blocked(&self, task_id: i64, start: &SessionSetup) -> Blocked {
        let Ok(task) = self.live_task(task_id) else {
            return Blocked::Pause(Pause::of(PausedKind::TaskRemoved));
        };
        if matches!(self.setting_up(&task), Some(SettingUp::Elsewhere)) {
            return Blocked::Waits;
        }
        self.start_blocked(start)
    }

    /// Whether a session as `start` says can start: its agent and role are there.
    fn start_blocked(&self, start: &SessionSetup) -> Blocked {
        match self.setup_checked(start) {
            Ok(()) => Blocked::No,
            Err(error) => Blocked::Pause(Pause::start_failed(&error)),
        }
    }

    /// Sends `prompt` through session `id`'s queue, from whom `origin` says, starting its agent
    /// if it is not running. One another Swarmed runs keeps it until that run is over, and one
    /// whose agent's program is being replaced until that is done. A prompt
    /// no agent is told ([`leaves_mode_alone`]) is refused: in the queue it would hold up what
    /// waits behind it.
    pub(crate) fn deliver_into(&self, id: i64, prompt: &str, origin: Origin) -> Result<Went> {
        let session = self.session(id)?;
        leaves_mode_alone(&session.agent, origin.told(prompt))?;
        if session.title.is_empty() {
            self.name_later(id, prompt);
        }
        if self.runs_elsewhere(id) {
            self.wait_last(id, prompt, origin)?;
            self.queued_for(id);
            return Ok(Went::Queued(id));
        }
        if self.stands_on_first(id) {
            // With no agent started for it.
            return self.through_queue(id, prompt, origin);
        }
        self.started_through_queue(id, prompt, origin)
    }

    /// Whether session `id` is not at work and an agent ended by itself on the first message of its
    /// queue: that is the user's to send, and what waits behind it goes after it.
    fn stands_on_first(&self, id: i64) -> bool {
        self.live.queues.agent_died_on_first(id) && !self.live.engaged(&self.store, id)
    }

    /// Starts session `id`'s agent if it is not running, and sends it `prompt` through its queue.
    /// While the agent's program is being replaced, the prompt waits there until that is done
    /// (`elsewhere.rs`).
    fn started_through_queue(&self, id: i64, prompt: &str, origin: Origin) -> Result<Went> {
        if self.session_start_unless_updating(id, Auth::default())? {
            return self.through_queue(id, prompt, origin);
        }
        self.wait_last(id, prompt, origin)?;
        self.goes_once_it_can(id);
        Ok(Went::Queued(id))
    }

    /// Puts `prompt` last in session `id`'s queue and, if the session is idle, sends from its
    /// queue as a turn's end does: not while its task's setup here holds it. Says whether an agent
    /// has it: one that ended before that leaves it waiting, which is no failure. Whoever sent it
    /// would take one for a prompt that went nowhere, and send it again.
    fn through_queue(&self, id: i64, prompt: &str, origin: Origin) -> Result<Went> {
        // Held until the message has gone or waits: a turn that ends meanwhile sends it then.
        let _pressing = self.live.queues.pressing();
        let message = self.wait_last(id, prompt, origin)?;
        let busy = self
            .session(id)
            .is_ok_and(|session| is_busy_status(session.status));
        if busy {
            return Ok(Went::Queued(id));
        }
        // Also asked here, where nothing else sends meanwhile: an agent may have ended on it as
        // another was being started for this.
        if self.stands_on_first(id) {
            return Ok(Went::Left(id));
        }
        match queue::send_next_by_itself(&self.outbox(), id) {
            Ok(Some(sent)) if sent == message => Ok(Went::Sent(id)),
            // It put another before it back, or this one.
            Ok(None) if !self.live.is_running(id) => Ok(Went::Left(id)),
            Ok(_) => Ok(Went::Queued(id)),
            Err(Error::SessionNotRunning(_) | Error::AgentStopped(_))
                if self.live.queues.holds(id, message) =>
            {
                Ok(Went::Left(id))
            }
            Err(error) => Err(error),
        }
    }

    /// Puts `prompt` last in session `id`'s queue, behind what the user queued; returns the
    /// id it waits by.
    pub(crate) fn wait_last(&self, id: i64, prompt: &str, origin: Origin) -> Result<u64> {
        let message = self.live.queues.push(id, prompt, origin);
        self.github_follow_waiting();
        queue::publish(&self.store, &self.live, id)?;
        Ok(message)
    }

    /// Makes a session in task `task_id` as `start` says and sends it `prompt`; while the task
    /// is set up here, the prompt waits for the setup instead, as a new task's does. A session
    /// that cannot start, or be sent the prompt, is deleted, and said as [`Went::Paused`]; one that
    /// only cannot start while its agent's program is being replaced stays, and its prompt waits. A
    /// session titled in `start`'s options keeps that title; without one it is named after
    /// `prompt`.
    pub(crate) fn deliver_new_session(
        &self,
        (task_id, options): (i64, &SessionOptions),
        prompt: &str,
        origin: Origin,
    ) -> Result<Went> {
        let task = self.live_task(task_id)?;
        let agent = options.agent.as_deref().unwrap_or(DEFAULT_AGENT);
        if let Err(error) = leaves_mode_alone(agent, origin.told(prompt)) {
            return Ok(Went::Paused(Pause::start_failed(&error)));
        }
        let session = self.session_for_prompt(&task, options, prompt)?;
        // Front ends learn of a session this process made only when told.
        self.live.publish_apart(AgentEvent::TreeChanged);
        if matches!(self.setting_up(&task), Some(SettingUp::Here { .. })) {
            self.keep_for_setup(task.id, session.id, prompt, origin)?;
            return Ok(Went::Started(session.id));
        }
        match self.started_through_queue(session.id, prompt, origin) {
            Ok(_) => Ok(Went::Started(session.id)),
            Err(error) => {
                // An error only means it is gone already.
                self.session_delete(session.id).ok();
                Ok(Went::Paused(Pause::start_failed(&error)))
            }
        }
    }

    /// Starts a task in repository `project_id` as the window's New task does, set up as
    /// `plan` says, with a first session as `start` says, whose prompt goes once the task is
    /// set up. It is named as `plan` says, or as a new task is, or after its prompt. The pull
    /// requests and issues its prompt mentions are read first. Anything that keeps the task
    /// from starting is an error: what is checked before anything is made (the mentions,
    /// files, images, agent and environment, the pull request read and fetched) leaves nothing
    /// made, and a later step that fails leaves the task as far as it got.
    pub(crate) async fn deliver_new_task(
        self: &Arc<Self>,
        (project_id, start): (i64, &SessionSetup),
        plan: NewTaskPlan<'_>,
        prompt: &str,
        origin: Origin,
    ) -> Result<Went> {
        let project = self.store().project_by_id(project_id)?;
        let project =
            project.ok_or_else(|| Error::ScheduleNowhere(format!("repository {project_id}")))?;
        if !plan.github.is_empty() {
            self.project_github_read(&project.name, &plan.github)
                .await?;
        }
        let (name, title, named) = match plan.named {
            Some((name, title)) => (name, title, true),
            None => {
                self.task_named(&project.name, prompt, start.agent.as_deref(), &plan.account)
                    .await
            }
        };
        let options = NewTaskOptions {
            environment: plan.environment,
            account: plan.account,
            free_name: true,
            issue: plan.issue,
            tracker_issue: plan.tracker_issue,
            pull: plan.pull,
            existing_branch: plan.existing_branch,
            ..NewTaskOptions::default()
        };
        let first = FirstSession {
            options: SessionOptions {
                title: Some(title),
                ..start.options()
            },
            prompt: prompt.to_string(),
            files: plan.files,
            sessions: plan.sessions,
            github: plan.github,
            images: plan.images,
        };
        let handed = Handed {
            first,
            parent: None,
            origin,
        };
        let starting = self.task_start_handed(
            &project.name,
            &name,
            options,
            handed,
            Auth::default(),
            &hooks::discard,
        );
        // The setup goes on by itself, as the window's New task leaves it.
        let (started, _going) = starting.await?;
        if !named {
            self.name_later(started.session.id, prompt);
        }
        self.live.publish_apart(AgentEvent::TreeChanged);
        Ok(Went::StartedTask {
            name: started.task.name,
            task: started.task.id,
            session: started.session.id,
        })
    }

    /// A name and a title for a task started from `prompt` on `agent` in `project`, asked on
    /// the account the task is made on, and whether that agent gave them: made from the prompt's
    /// first words when it cannot answer, as the window does.
    async fn task_named(
        &self,
        project: &str,
        prompt: &str,
        agent: Option<&str>,
        account: &AccountChoice,
    ) -> (String, String, bool) {
        // An agent that cannot answer leaves the name to the prompt, as the window does.
        let naming = self.task_name_for(project, prompt, agent, account).await;
        let naming = naming.ok().flatten();
        let named = naming.is_some();
        let title = naming
            .as_ref()
            .map_or_else(|| title_from(prompt), |naming| naming.title.clone());
        let name = naming.map_or_else(|| name_from(&title), |naming| naming.name);
        let name = if name.is_empty() {
            UNNAMED_TASK.to_string()
        } else {
            name
        };
        (name, title, named)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::schedules::kinds::lowered;

    /// How `went` went, in words, with its kind read back from them.
    fn said(went: &Went, late: Option<&str>) -> (String, RunKind, RunKind) {
        let ran = went.ran(late);
        let read = RunKind::of_words(&ran.said);
        (ran.said, ran.kind, read)
    }

    #[test]
    fn a_run_is_said_as_it_went_in_words_that_say_its_kind() {
        let sent = RunKind::Sent;
        assert_eq!(said(&Went::Sent(4), None), ("Sent".into(), sent, sent));
        let late = said(&Went::Sent(4), Some("2 h"));
        assert_eq!(late, ("Sent 2 h late".into(), sent, sent));
        let queued = RunKind::Queued;
        let said_queued = said(&Went::Queued(4), Some("1 h"));
        assert_eq!(
            said_queued,
            ("Queued behind a turn, 1 h late".into(), queued, queued)
        );
        let started = RunKind::StartedSession;
        let said_started = said(&Went::Started(42), None);
        assert_eq!(
            said_started,
            ("Started session 42".into(), started, started)
        );
        let task = Went::StartedTask {
            name: "fix-login".to_string(),
            task: 7,
            session: 43,
        };
        let new_task = RunKind::StartedTask;
        let said_task = said(&task, Some("3 h"));
        assert_eq!(
            said_task,
            (
                "Started task fix-login, 3 h late".into(),
                new_task,
                new_task
            )
        );
        assert_eq!((task.session(), task.task()), (Some(43), Some(7)));
        let paused = Went::Paused(Pause::of(PausedKind::SessionClosed));
        let not_sent = RunKind::NotSent;
        let said_paused = said(&paused, None);
        assert_eq!(
            said_paused,
            ("Not sent: its session is closed".into(), not_sent, not_sent)
        );
        assert_eq!((paused.session(), paused.task()), (None, None));
        assert_eq!(lowered(""), "");
    }
}
