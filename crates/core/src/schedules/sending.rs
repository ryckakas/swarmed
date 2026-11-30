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
//! - **Recorded as what the user wrote** ([`Origin`]): the prompt as written is the message;
//!   who sent it, and what a watch's agent is told in its place, go with it.
//! - **A new session made for nothing goes again:** one that fails to start, or to be sent
//!   its prompt, is deleted, and said ([`Went::Paused`]) for the sender to pause, so that an
//!   agent removed since does not leave an empty session behind every run. A new task is
//!   started as the window's New task starts one, its prompt waiting for the setup.

use std::sync::Arc;

use super::{
    REPOSITORY_GONE, SESSION_CLOSED, SESSION_GONE, START_FAILED, ScheduleTarget, SessionSetup,
    TASK_REMOVED,
};
use crate::agent::{AgentEvent, Auth};
use crate::environments::EnvironmentChoice;
use crate::error::{Error, Result};
use crate::naming::name_from;
use crate::sessions::{Origin, SessionOptions, is_busy_status, title_from};
use crate::setups::SettingUp;
use crate::starting::Handed;
use crate::{Core, FirstSession, NewTaskOptions, hooks, queue};

/// What a task a run started is called when nothing named it and its prompt gives no words to
/// make a name of.
const UNNAMED_TASK: &str = "scheduled";

/// Whether a run can be taken now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Blocked {
    /// It can.
    No,
    /// Its place is closed or gone, or its session cannot start: the sender pauses, why.
    Pause(String),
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
    Paused(String),
}

/// `why`, a reason that starts a sentence, inside one: "Its session is closed" is "its session
/// is closed".
pub(crate) fn lowered(why: &str) -> String {
    let mut chars = why.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(chars).collect()
    })
}

/// How a run that did not go because of `why` went, in words.
pub(crate) fn not_sent(why: &str) -> String {
    format!("Not sent: {}", lowered(why))
}

impl Went {
    /// How it went, in words, with how late it went if it did.
    pub(crate) fn said(&self, late: Option<&str>) -> String {
        let said = match self {
            Self::Sent(_) => {
                return late.map_or_else(|| "Sent".to_string(), |late| format!("Sent {late} late"));
            }
            Self::Paused(why) => return not_sent(why),
            Self::Queued(_) => "Queued behind a turn".to_string(),
            Self::Started(id) => format!("Started session {id}"),
            Self::StartedTask { name, .. } => format!("Started task {name}"),
        };
        match late {
            Some(late) => format!("{said}, {late} late"),
            None => said,
        }
    }

    /// The session it went to or started.
    pub(crate) const fn session(&self) -> Option<i64> {
        match self {
            Self::Sent(id) | Self::Queued(id) | Self::Started(id) => Some(*id),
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
    /// The branch it checks out instead of making one from the base.
    pub(crate) existing_branch: Option<&'a str>,
}

impl Core {
    /// Whether a run into `target` can be taken now: not into a closed or gone place, nor a
    /// new session that cannot start; not yet into a task another Swarmed sets up.
    pub(crate) fn blocked(&self, target: &ScheduleTarget) -> Blocked {
        match target {
            ScheduleTarget::Session { session_id } => self.session_blocked(*session_id),
            ScheduleTarget::NewSession { task_id, start } => self.task_blocked(*task_id, start),
            ScheduleTarget::NewTask { project_id, start } => {
                self.repository_blocked(*project_id, start)
            }
        }
    }

    /// Whether a task with a session as `start` says can be started in repository `id`.
    fn repository_blocked(&self, id: i64, start: &SessionSetup) -> Blocked {
        if !matches!(self.store().project_by_id(id), Ok(Some(_))) {
            return Blocked::Pause(REPOSITORY_GONE.to_string());
        }
        self.start_blocked(start)
    }

    /// Whether session `id` can be written to: there, open, and in a task not removed.
    fn session_blocked(&self, id: i64) -> Blocked {
        let Ok(session) = self.session(id) else {
            return Blocked::Pause(SESSION_GONE.to_string());
        };
        if self.store().session_is_closed(id).unwrap_or(false) {
            return Blocked::Pause(SESSION_CLOSED.to_string());
        }
        if self.live_task(session.task_id).is_err() {
            return Blocked::Pause(TASK_REMOVED.to_string());
        }
        Blocked::No
    }

    /// Whether a session as `start` says can be made in task `task_id` now.
    fn task_blocked(&self, task_id: i64, start: &SessionSetup) -> Blocked {
        let Ok(task) = self.live_task(task_id) else {
            return Blocked::Pause(TASK_REMOVED.to_string());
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
            Err(error) => Blocked::Pause(format!("{START_FAILED}: {error}")),
        }
    }

    /// Sends `prompt` through session `id`'s queue, from whom `origin` says, starting its agent
    /// if it is not running. One another Swarmed runs keeps it until that run is over.
    pub(crate) fn deliver_into(&self, id: i64, prompt: &str, origin: Origin) -> Result<Went> {
        if self.session(id)?.title.is_empty() {
            self.name_later(id, prompt);
        }
        if self.runs_elsewhere(id) {
            self.wait_last(id, prompt, origin)?;
            self.queued_for(id);
            return Ok(Went::Queued(id));
        }
        self.session_start(id, Auth::default())?;
        self.through_queue(id, prompt, origin)
    }

    /// Puts `prompt` last in session `id`'s queue and, if the session is idle, sends from its
    /// queue as a turn's end does: not while its task's setup here holds it. Says whether it
    /// left the queue.
    fn through_queue(&self, id: i64, prompt: &str, origin: Origin) -> Result<Went> {
        // Held until the message has gone or waits: a turn that ends meanwhile sends it then.
        let _pressing = self.live.queues.pressing();
        let message = self.wait_last(id, prompt, origin)?;
        let busy = self
            .session(id)
            .is_ok_and(|session| is_busy_status(session.status));
        if !busy {
            queue::send_next_by_itself(&self.outbox(), id)?;
        }
        if self.live.queues.holds(id, message) {
            Ok(Went::Queued(id))
        } else {
            Ok(Went::Sent(id))
        }
    }

    /// Puts `prompt` last in session `id`'s queue, behind what the user queued; returns the
    /// id it waits by.
    fn wait_last(&self, id: i64, prompt: &str, origin: Origin) -> Result<u64> {
        let message = self.live.queues.push(id, prompt, origin);
        self.github_follow_waiting();
        queue::publish(&self.store, &self.live, id)?;
        Ok(message)
    }

    /// Makes a session in task `task_id` as `start` says and sends it `prompt`; while the task
    /// is set up here, the prompt waits for the setup instead, as a new task's does. A session
    /// that cannot start, or be sent the prompt, is deleted, and said as [`Went::Paused`]. A
    /// session titled in `start`'s options keeps that title; without one it is named after
    /// `prompt`.
    pub(crate) fn deliver_new_session(
        &self,
        (task_id, options): (i64, &SessionOptions),
        prompt: &str,
        origin: Origin,
    ) -> Result<Went> {
        let task = self.live_task(task_id)?;
        let session = self.session_for_prompt(&task, options, prompt, &Auth::default())?;
        // Front ends learn of a session this process made only when told.
        self.live.publish_apart(AgentEvent::TreeChanged);
        if matches!(self.setting_up(&task), Some(SettingUp::Here { .. })) {
            self.keep_for_setup(task.id, session.id, prompt, origin)?;
            return Ok(Went::Started(session.id));
        }
        let sent = self
            .session_start(session.id, Auth::default())
            .and_then(|()| self.through_queue(session.id, prompt, origin));
        match sent {
            Ok(_) => Ok(Went::Started(session.id)),
            Err(error) => {
                // An error only means it is gone already.
                self.session_delete(session.id).ok();
                Ok(Went::Paused(format!("{START_FAILED}: {error}")))
            }
        }
    }

    /// Starts a task in repository `project_id` as the window's New task does, in the
    /// repository's default environment, with a first session as `start` says, whose prompt
    /// goes once the task is set up. It is named as `plan` says, or as a new task is, or after
    /// its prompt.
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
        let (name, title, named) = match plan.named {
            Some((name, title)) => (name, title, true),
            None => {
                self.task_named(&project.name, prompt, start.agent.as_deref())
                    .await
            }
        };
        let options = NewTaskOptions {
            environment: EnvironmentChoice::Default,
            free_name: true,
            issue: plan.issue,
            existing_branch: plan.existing_branch,
            ..NewTaskOptions::default()
        };
        let first = FirstSession {
            options: SessionOptions {
                title: Some(title),
                ..start.options()
            },
            prompt: prompt.to_string(),
            ..FirstSession::default()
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

    /// A name and a title for a task started from `prompt` in `project`, and whether the namer
    /// gave them: made from the prompt's first words when it cannot answer, as the window does.
    async fn task_named(
        &self,
        project: &str,
        prompt: &str,
        agent: Option<&str>,
    ) -> (String, String, bool) {
        // A namer that cannot answer leaves the name to the prompt, as the window does.
        let naming = self
            .task_name_for(project, prompt, agent, &EnvironmentChoice::Default)
            .await
            .ok()
            .flatten();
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

    #[test]
    fn a_run_is_said_as_it_went() {
        assert_eq!(Went::Sent(4).said(None), "Sent");
        assert_eq!(Went::Sent(4).said(Some("2 h")), "Sent 2 h late");
        assert_eq!(Went::Queued(4).said(None), "Queued behind a turn");
        assert_eq!(Went::Started(42).said(None), "Started session 42");
        let task = Went::StartedTask {
            name: "fix-login".to_string(),
            task: 7,
            session: 43,
        };
        assert_eq!(task.said(Some("3 h")), "Started task fix-login, 3 h late");
        assert_eq!((task.session(), task.task()), (Some(43), Some(7)));
        let paused = Went::Paused(SESSION_CLOSED.to_string());
        assert_eq!(paused.said(None), "Not sent: its session is closed");
        assert_eq!((paused.session(), paused.task()), (None, None));
        assert_eq!(lowered(""), "");
    }
}
