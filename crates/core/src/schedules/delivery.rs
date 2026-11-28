//! A run of a schedule: looked at, taken off its row, sent where it goes, and how it went
//! written back.
//!
//! - **Looked at before it is taken.** A place that is closed or gone (a closed session, a
//!   removed task, a repository that is gone) and a new session that cannot start (an agent or
//!   a role there is not) pause the schedule, saying why, once, and take nothing: a one-off
//!   keeps its time, and goes, late, when it is resumed (`schedule_resume`). A run into a new
//!   session in a task another Swarmed sets up is not taken at all: it stays due, and is looked
//!   at again next time.
//! - **Sent as it was taken** (`rows.rs`): what goes is the prompt, rule and place the take
//!   returned, so an edit racing a run never sends the old prompt to the new place.
//! - **Through the queue, never into a turn,** as `continue_now` in `continuation.rs` sends:
//!   the prompt waits last in the session's queue, behind what the user queued, and goes at
//!   once only when the session is idle and its queue sends, which it does not while a setup
//!   here holds it or the user edits its first message. A busy session, or one another Swarmed
//!   runs, sends it when its turn ends.
//! - **A new session made for nothing goes again:** one that fails to start, or to be sent
//!   its prompt, is deleted, and the schedule paused, so that an agent removed since does not
//!   leave an empty session behind every run. A new task is started as the window's New task
//!   starts one, its prompt waiting for the setup.

use std::sync::Arc;

use jiff::tz::TimeZone;

use super::rows::{Asking, Kept, Taken, Took};
use super::times::{self, GRACE, Run};
use super::{
    MISSED, REPOSITORY_GONE, SESSION_CLOSED, SESSION_GONE, SKIPPED, START_FAILED, Schedule,
    ScheduleTarget, Scheduled, SessionSetup, TASK_REMOVED,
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

/// How a run whose schedule a newer Swarmed changed, as it was taken, went.
const UNREADABLE: &str = "Failed: a newer Swarmed changed this schedule as it ran";

/// Whether a run can be taken now.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Blocked {
    /// It can.
    No,
    /// Its place is closed or gone, or its session cannot start: the schedule pauses, why.
    Pause(String),
    /// Another Swarmed sets its task up: it stays due, for a later look.
    Waits,
}

/// Where a run went.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Went {
    /// Sent into the session at once.
    Sent(i64),
    /// Last in the session's queue, to go when it sends.
    Queued(i64),
    /// Into a new session, made for it.
    Started(i64),
    /// Into a new task, with its first session.
    StartedTask { name: String, session: i64 },
    /// Nowhere: the schedule was paused, why.
    Paused(String),
}

/// What a run passed over writes: the schedule's next time, when, how it went, and how many
/// runs it missed with it.
type PassedOver<'a> = (Option<i64>, i64, &'a str, u32);

/// `why`, a reason that starts a sentence, inside one: "Its session is closed" is "its session
/// is closed".
fn lowered(why: &str) -> String {
    let mut chars = why.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(chars).collect()
    })
}

/// How a run that did not go because of `why` went, in words.
fn not_sent(why: &str) -> String {
    format!("Not sent: {}", lowered(why))
}

impl Went {
    /// How it went, in words, with how late it went if it did.
    fn said(&self, late: Option<&str>) -> String {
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
    const fn session(&self) -> Option<i64> {
        match self {
            Self::Sent(id) | Self::Queued(id) | Self::Started(id) => Some(*id),
            Self::StartedTask { session, .. } => Some(*session),
            Self::Paused(_) => None,
        }
    }
}

impl Core {
    /// Runs `kept`, read at `now` as due or asked for, and says whether it did anything: a run
    /// left for a later look did not.
    pub(super) async fn run_schedule(self: &Arc<Self>, kept: Kept, now: i64) -> Result<bool> {
        let Kept { schedule, asked_at } = kept;
        if let Some(asked) = asked_at {
            return self.run_asked(&schedule, asked, now).await;
        }
        let Some(due) = schedule.next_at else {
            return Ok(false);
        };
        self.run_due(&schedule, due, now).await
    }

    /// Runs `schedule`'s run due at `due`: missed and counted, paused for its place, left for
    /// a later look, skipped while its last run works, or taken and sent.
    async fn run_due(self: &Arc<Self>, schedule: &Schedule, due: i64, now: i64) -> Result<bool> {
        let (late, next) = match times::run_of(&schedule.rule, due, now, &TimeZone::system()) {
            // A missed run sends nothing, wherever it goes.
            Run::Missed { count, next } => {
                self.pass_over(schedule.id, due, (next, now, MISSED, count))?;
                return Ok(true);
            }
            Run::Goes { late, next } => (late, next),
        };
        match self.blocked(&schedule.target) {
            Blocked::Waits => return Ok(false),
            Blocked::Pause(why) => {
                let paused = self.store().schedule_pause_due(
                    schedule.id,
                    due,
                    &why,
                    (now, &not_sent(&why)),
                )?;
                self.told_paused(schedule.id, paused, &why);
                return Ok(true);
            }
            Blocked::No => {}
        }
        if self.previous_busy(schedule) {
            self.pass_over(schedule.id, due, (next, now, SKIPPED, 1))?;
            return Ok(true);
        }
        let taken = Taken {
            next,
            at: now,
            last: None,
            missed: 0,
        };
        let took = self
            .store()
            .schedule_take_if_due(schedule.id, due, &taken)?;
        let scheduled = Scheduled {
            schedule: schedule.id,
            due,
            late,
        };
        self.deliver_took(schedule, took, scheduled, now).await?;
        Ok(true)
    }

    /// Takes the run due at `due` off schedule `id`, moved on as `passed` says, and sends
    /// nothing.
    fn pass_over(&self, id: i64, due: i64, passed: PassedOver<'_>) -> Result<()> {
        let (next, at, last, missed) = passed;
        let taken = Taken {
            next,
            at,
            last: Some(last),
            missed,
        };
        if self.store().schedule_take_if_due(id, due, &taken)? != Took::Left {
            self.schedules_changed();
        }
        Ok(())
    }

    /// Sends the run the user asked for at `asked`, whatever the previous run is doing, since
    /// they asked, unless its place is closed or gone. Asked for when a repeating run was due,
    /// it is that run: the schedule moves on, and nothing is counted as missed.
    async fn run_asked(
        self: &Arc<Self>,
        schedule: &Schedule,
        asked: i64,
        now: i64,
    ) -> Result<bool> {
        match self.blocked(&schedule.target) {
            Blocked::Waits => return Ok(false),
            Blocked::Pause(why) => {
                self.pause_asked(schedule, asked, &why, now)?;
                return Ok(true);
            }
            Blocked::No => {}
        }
        let once = schedule.rule.is_once();
        let folded = schedule
            .next_at
            .filter(|due| !once && *due <= now && now - due <= GRACE);
        let zone = TimeZone::system();
        let next = folded.and_then(|_| times::next_after(&schedule.rule, now, &zone));
        let asking = Asking {
            asked,
            at: now,
            once,
            folded,
            next,
        };
        let took = self.store().schedule_take_asked(schedule.id, &asking)?;
        let scheduled = Scheduled {
            schedule: schedule.id,
            due: folded.unwrap_or(asked),
            late: false,
        };
        self.deliver_took(schedule, took, scheduled, now).await?;
        Ok(true)
    }

    /// Drops the run the user asked for at `asked` off `schedule`, whose place is closed or
    /// gone, and pauses it for `why`, telling the user if it was not paused already.
    fn pause_asked(&self, schedule: &Schedule, asked: i64, why: &str, now: i64) -> Result<()> {
        let last = not_sent(why);
        let dropped = self
            .store()
            .schedule_pause_asked(schedule.id, asked, why, (now, &last))?;
        if dropped && schedule.paused.is_none() {
            self.told_paused(schedule.id, true, why);
        } else if dropped {
            self.schedules_changed();
        }
        Ok(())
    }

    /// Tells every front end that schedule `id` was paused for `why`, once: when `paused`
    /// says this pause is the one that paused it.
    fn told_paused(&self, id: i64, paused: bool, why: &str) {
        if !paused {
            return;
        }
        let why = why.to_string();
        self.live
            .publish_apart(AgentEvent::SchedulePaused { schedule: id, why });
        self.schedules_changed();
    }

    /// Whether a run into `target` can be taken now: not into a closed or gone place, nor a
    /// new session that cannot start; not yet into a task another Swarmed sets up.
    fn blocked(&self, target: &ScheduleTarget) -> Blocked {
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

    /// Sends the run `took` holds, as `schedule`'s run `scheduled`, and writes how it went on
    /// its row. Nothing taken sends nothing.
    async fn deliver_took(
        self: &Arc<Self>,
        schedule: &Schedule,
        took: Took,
        scheduled: Scheduled,
        now: i64,
    ) -> Result<()> {
        let run = match took {
            Took::Left => return Ok(()),
            Took::Unreadable => {
                self.store().schedule_ran(schedule.id, UNREADABLE, None)?;
                self.schedules_changed();
                return Ok(());
            }
            Took::Taken(run) => Schedule {
                prompt: run.prompt,
                rule: run.rule,
                target: run.target,
                ..schedule.clone()
            },
        };
        let went = self.schedule_deliver(&run, scheduled).await;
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
        let id = schedule.id;
        match &schedule.target {
            ScheduleTarget::Session { session_id } => {
                self.deliver_into(id, *session_id, prompt, origin)
            }
            ScheduleTarget::NewSession { task_id, start } => {
                self.deliver_new_session(id, (*task_id, start), prompt, origin)
            }
            ScheduleTarget::NewTask { project_id, start } => {
                self.deliver_new_task(*project_id, start, prompt, scheduled)
                    .await
            }
        }
    }

    /// Sends `prompt`, schedule `schedule`'s, through session `id`'s queue, starting its agent
    /// if it is not running. One another Swarmed runs keeps it until that run is over.
    fn deliver_into(&self, schedule: i64, id: i64, prompt: &str, origin: Origin) -> Result<Went> {
        if self.session(id)?.title.is_empty() {
            self.name_later(id, prompt);
        }
        if self.runs_elsewhere(id) {
            self.wait_last(id, prompt, origin)?;
            self.queued_for(id);
            return Ok(Went::Queued(id));
        }
        self.session_start(id, Auth::default())?;
        self.through_queue(schedule, id, prompt, origin)
    }

    /// Puts `prompt` last in session `id`'s queue and, if the session is idle, sends from its
    /// queue as a turn's end does: not while its task's setup here holds it. Says whether
    /// schedule `schedule`'s message left the queue.
    fn through_queue(&self, schedule: i64, id: i64, prompt: &str, origin: Origin) -> Result<Went> {
        // Held until the message has gone or waits: a turn that ends meanwhile sends it then.
        let _pressing = self.live.queues.pressing();
        self.wait_last(id, prompt, origin)?;
        let busy = self
            .session(id)
            .is_ok_and(|session| is_busy_status(session.status));
        if !busy {
            queue::send_next_by_itself(&self.outbox(), id)?;
        }
        if self.live.queues.holds_scheduled(id, schedule) {
            Ok(Went::Queued(id))
        } else {
            Ok(Went::Sent(id))
        }
    }

    /// Puts `prompt` last in session `id`'s queue, behind what the user queued.
    fn wait_last(&self, id: i64, prompt: &str, origin: Origin) -> Result<()> {
        self.live.queues.push(id, prompt, origin);
        self.github_follow_waiting();
        queue::publish(&self.store, &self.live, id)
    }

    /// Makes a session in task `task_id` as `start` says and sends it `prompt`, schedule
    /// `schedule`'s; while the task is set up here, the prompt waits for the setup instead, as
    /// a new task's does. A session that cannot start, or be sent the prompt, is deleted, and
    /// the schedule paused.
    fn deliver_new_session(
        &self,
        schedule: i64,
        (task_id, start): (i64, &SessionSetup),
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
        let sent = self
            .session_start(session.id, Auth::default())
            .and_then(|()| self.through_queue(schedule, session.id, prompt, origin));
        match sent {
            Ok(_) => Ok(Went::Started(session.id)),
            Err(error) => self.start_failed(schedule, session.id, &error),
        }
    }

    /// Deletes `session`, which a run of schedule `schedule` made and could not start or send
    /// to, and pauses the schedule, saying `error`, once.
    fn start_failed(&self, schedule: i64, session: i64, error: &Error) -> Result<Went> {
        // An error only means it is gone already.
        self.session_delete(session).ok();
        let why = format!("{START_FAILED}: {error}");
        let paused = self.store().schedule_pause_if_running(schedule, &why)?;
        self.told_paused(schedule, paused, &why);
        Ok(Went::Paused(why))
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
        let paused = Went::Paused(SESSION_CLOSED.to_string());
        assert_eq!(paused.said(None), "Not sent: its session is closed");
        assert_eq!(paused.session(), None);
        assert_eq!(lowered(""), "");
    }
}
