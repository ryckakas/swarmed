//! A run of a schedule: taken off its row first, then sent where it goes, and how it went
//! written back.
//!
//! It is sent as a message to a session is (`continue_now` in `continuation.rs`,
//! `peer_message` in `peers.rs`): at once into an idle session, starting its agent, and last in
//! the queue of a busy one, or one another Swarmed runs, to go when its turn ends. Nothing here
//! stops a turn. A new session is made as `peer_spawn_asked` makes one, and a new task as the
//! window's New task starts one, with its prompt waiting for the setup.

use std::sync::Arc;

use jiff::tz::TimeZone;

use super::times::{self, Run};
use super::{
    Kept, MISSED, SESSION_CLOSED, SKIPPED, Schedule, ScheduleTarget, Scheduled, SessionSetup, Taken,
};
use crate::agent::{AgentEvent, Auth};
use crate::environments::EnvironmentChoice;
use crate::error::{Error, Result};
use crate::naming::name_from;
use crate::sessions::{Origin, SessionOptions, is_busy_status, title_from};
use crate::setups::SettingUp;
use crate::starting::Handed;
use crate::{Core, FirstSession, NewTaskOptions, hooks, queue};

/// What a task a schedule started is called when nothing named it and its prompt gives no
/// words to make a name of.
const UNNAMED_TASK: &str = "scheduled";

/// Where a run went.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Went {
    /// Sent into the session at once.
    Sent(i64),
    /// Last in the session's queue, behind a turn.
    Queued(i64),
    /// Into a new session, made for it.
    Started(i64),
    /// Into a new task, with its first session.
    StartedTask { name: String, session: i64 },
    /// Nowhere: its session is closed, and the schedule was paused.
    Paused,
}

impl Went {
    /// How it went, in words, with how late it went if it did.
    fn said(&self, late: Option<&str>) -> String {
        let said = match self {
            Self::Sent(_) => {
                return late.map_or_else(|| "Sent".to_string(), |late| format!("Sent {late} late"));
            }
            Self::Paused => return format!("Not sent: {}", SESSION_CLOSED.to_lowercase()),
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
    const fn session(&self) -> Option<i64> {
        match self {
            Self::Sent(id) | Self::Queued(id) | Self::Started(id) => Some(*id),
            Self::StartedTask { session, .. } => Some(*session),
            Self::Paused => None,
        }
    }
}

impl Core {
    /// Runs `kept`, read at `now` as due or asked for: takes the run off its row, if the row
    /// still stands, then sends it, or counts it as missed or skipped.
    pub(super) async fn run_schedule(self: &Arc<Self>, kept: Kept, now: i64) -> Result<()> {
        let schedule = kept.schedule;
        if let Some(asked) = kept.asked_at {
            return self.run_asked(&schedule, asked, now).await;
        }
        let Some(due) = schedule.next_at else {
            return Ok(());
        };
        let run = times::run_of(&schedule.rule, due, now, &TimeZone::system());
        match run {
            Run::Missed { count, next } => {
                let taken = Taken {
                    next,
                    at: now,
                    last: Some(MISSED),
                    missed: count,
                };
                self.pass_over(schedule.id, due, &taken)
            }
            Run::Goes { next, .. } if self.previous_busy(&schedule) => {
                let taken = Taken {
                    next,
                    at: now,
                    last: Some(SKIPPED),
                    missed: 1,
                };
                self.pass_over(schedule.id, due, &taken)
            }
            Run::Goes { late, next } => {
                let scheduled = Scheduled {
                    schedule: schedule.id,
                    due,
                    late,
                };
                self.run_due(&schedule, scheduled, next, now).await
            }
        }
    }

    /// Takes the run `scheduled` off `schedule`'s row, moving it on to `next`, if the row still
    /// says it is due, and sends it.
    async fn run_due(
        self: &Arc<Self>,
        schedule: &Schedule,
        scheduled: Scheduled,
        next: Option<i64>,
        now: i64,
    ) -> Result<()> {
        let taken = Taken {
            next,
            at: now,
            last: None,
            missed: 0,
        };
        if !self
            .store()
            .schedule_take_if_due(schedule.id, scheduled.due, &taken)?
        {
            return Ok(());
        }
        self.deliver_and_record(schedule, scheduled, now).await
    }

    /// Takes the run due at `due` off schedule `id` as `taken` says, sending nothing.
    fn pass_over(&self, id: i64, due: i64, taken: &Taken<'_>) -> Result<()> {
        if self.store().schedule_take_if_due(id, due, taken)? {
            self.schedules_changed();
        }
        Ok(())
    }

    /// Sends the run the user asked for at `asked`, if it is still asked for: whatever the
    /// previous run is doing, since they asked.
    async fn run_asked(self: &Arc<Self>, schedule: &Schedule, asked: i64, now: i64) -> Result<()> {
        let once = schedule.rule.is_once();
        if !self
            .store()
            .schedule_take_asked(schedule.id, asked, now, once)?
        {
            return Ok(());
        }
        let scheduled = Scheduled {
            schedule: schedule.id,
            due: asked,
            late: false,
        };
        self.deliver_and_record(schedule, scheduled, now).await
    }

    /// Sends `schedule`'s prompt as its run `scheduled`, and writes how it went on its row.
    async fn deliver_and_record(
        self: &Arc<Self>,
        schedule: &Schedule,
        scheduled: Scheduled,
        now: i64,
    ) -> Result<()> {
        let went = self.schedule_deliver(schedule, scheduled).await;
        let late = scheduled.late.then(|| times::lateness(now - scheduled.due));
        let (last, session) = match went {
            Ok(went) => (went.said(late.as_deref()), went.session()),
            Err(error) => (format!("Failed: {error}"), None),
        };
        self.store().schedule_ran(schedule.id, &last, session)?;
        self.schedules_changed();
        Ok(())
    }

    /// Sends `schedule`'s prompt where it goes, recorded as its run `scheduled`.
    async fn schedule_deliver(
        self: &Arc<Self>,
        schedule: &Schedule,
        scheduled: Scheduled,
    ) -> Result<Went> {
        let origin = Origin {
            scheduled: Some(scheduled),
            ..Origin::default()
        };
        let prompt = schedule.prompt.as_str();
        match &schedule.target {
            ScheduleTarget::Session { session_id } => {
                self.deliver_into(schedule.id, *session_id, prompt, origin)
            }
            ScheduleTarget::NewSession { task_id, start } => {
                self.deliver_new_session(*task_id, start, prompt, origin)
            }
            ScheduleTarget::NewTask { project_id, start } => {
                self.deliver_new_task(*project_id, start, prompt, scheduled)
                    .await
            }
        }
    }

    /// Sends `prompt` into session `id`: at once if it is idle, starting its agent, else last
    /// in its queue. A closed session pauses schedule `schedule` instead, and the user is told.
    fn deliver_into(&self, schedule: i64, id: i64, prompt: &str, origin: Origin) -> Result<Went> {
        if self.store().session_is_closed(id)? {
            self.pause_for(schedule, SESSION_CLOSED)?;
            return Ok(Went::Paused);
        }
        if self.runs_elsewhere(id) {
            self.wait_last(id, prompt, origin)?;
            self.queued_for(id);
            return Ok(Went::Queued(id));
        }
        self.session_start(id, Auth::default())?;
        // Held until the message has gone or waits: a turn that ends meanwhile sends it then.
        let _pressing = self.live.queues.pressing();
        let busy = self
            .session(id)
            .is_ok_and(|session| is_busy_status(session.status));
        if busy {
            self.wait_last(id, prompt, origin)?;
            return Ok(Went::Queued(id));
        }
        self.send_as(id, prompt, origin)?;
        Ok(Went::Sent(id))
    }

    /// Puts `prompt` last in session `id`'s queue, behind what the user queued.
    fn wait_last(&self, id: i64, prompt: &str, origin: Origin) -> Result<()> {
        self.live.queues.push(id, prompt, origin);
        self.github_follow_waiting();
        queue::publish(&self.store, &self.live, id)
    }

    /// Pauses schedule `id` for `why`, and tells every front end once: one paused already is
    /// left as it is.
    fn pause_for(&self, id: i64, why: &str) -> Result<()> {
        if self.store().schedule_pause_if_running(id, why)? {
            let why = why.to_string();
            self.live
                .publish_apart(AgentEvent::SchedulePaused { schedule: id, why });
        }
        Ok(())
    }

    /// Makes a session in task `task_id` as `start` says and sends it `prompt`; while the task
    /// is set up here, the prompt waits for the setup instead, as a new task's does.
    fn deliver_new_session(
        &self,
        task_id: i64,
        start: &SessionSetup,
        prompt: &str,
        origin: Origin,
    ) -> Result<Went> {
        let task = self.live_task(task_id)?;
        let session = self.session_for_prompt(&task, &start.options(), prompt)?;
        // Front ends learn of a session this process made only when told.
        self.live.publish_apart(AgentEvent::TreeChanged);
        if matches!(self.setting_up(&task), Some(SettingUp::Here { .. })) {
            self.keep_for_setup(task.id, session.id, prompt, origin)?;
            return Ok(Went::Started(session.id));
        }
        self.session_start(session.id, Auth::default())?;
        self.send_as(session.id, prompt, origin)?;
        Ok(Went::Started(session.id))
    }

    /// Starts a task in repository `project_id` as the window's New task does, in the
    /// repository's default environment, with a first session as `start` says, whose prompt
    /// goes once the task is set up. It is named as a new task is, or after its prompt.
    async fn deliver_new_task(
        self: &Arc<Self>,
        project_id: i64,
        start: &SessionSetup,
        prompt: &str,
        scheduled: Scheduled,
    ) -> Result<Went> {
        let project = self.store().project_by_id(project_id)?;
        let project =
            project.ok_or_else(|| Error::ScheduleNowhere(format!("repository {project_id}")))?;
        // A namer that cannot answer leaves the name to the prompt, as the window does.
        let naming = self
            .task_name_for(&project.name, prompt)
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
        let options = NewTaskOptions {
            environment: EnvironmentChoice::Default,
            free_name: true,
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
            scheduled: Some(scheduled),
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
            session: started.session.id,
        })
    }

    /// Whether the previous run of `schedule` still works: its message waits in its session's
    /// queue, or its session is busy with it; or the session it started is busy, or waits for
    /// its task's setup.
    fn previous_busy(&self, schedule: &Schedule) -> bool {
        match &schedule.target {
            ScheduleTarget::Session { session_id } => self.busy_with(*session_id, schedule.id),
            _ => schedule
                .last_session
                .is_some_and(|id| self.still_on(id, schedule.id)),
        }
    }

    /// Whether session `id` works on what schedule `schedule` sent it: its message waits in
    /// the queue, or the session is busy and its latest message is the schedule's.
    fn busy_with(&self, id: i64, schedule: i64) -> bool {
        if self.live.queues.holds_scheduled(id, schedule) {
            return true;
        }
        let busy = self
            .session(id)
            .is_ok_and(|session| is_busy_status(session.status));
        let latest = self.store().latest_message_scheduled(id);
        busy && latest.is_ok_and(|latest| latest.is_some_and(|run| run.schedule == schedule))
    }

    /// Whether session `id`, which a run of schedule `schedule` started, is still at it: open,
    /// and busy, waiting for its task's setup, or with the run's message still in its queue.
    fn still_on(&self, id: i64, schedule: i64) -> bool {
        let Ok(session) = self.session(id) else {
            return false;
        };
        let closed = self.store().session_is_closed(id).unwrap_or(true);
        let working = is_busy_status(session.status)
            || session.waits_for_setup
            || self.live.queues.holds_scheduled(id, schedule);
        !closed && working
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
            session: 43,
        };
        assert_eq!(task.said(Some("3 h")), "Started task fix-login, 3 h late");
        assert_eq!(task.session(), Some(43));
        assert_eq!(Went::Paused.said(None), "Not sent: its session is closed");
        assert_eq!(Went::Paused.session(), None);
    }
}
