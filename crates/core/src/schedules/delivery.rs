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
//! - **Sent as a watch's are** (`sending.rs`): through the queue, never into a turn; a new
//!   session that cannot start is deleted, and the schedule paused, so that an agent removed
//!   since does not leave an empty session behind every run; a new task is started as the
//!   window's New task starts one, with everything it was set up with, its prompt waiting for
//!   the setup.
//! - **A new task that cannot start pauses** (the user's decision, #721): whatever keeps it
//!   from starting (a pull request or a mention `gh` cannot read, an environment removed
//!   since, a file or an image gone, a git error) pauses the schedule, saying why. What is
//!   checked before anything is made (the mentions, files, images, agent and environment, the
//!   pull request read and fetched) fails with nothing made; a step after the task is written
//!   down that fails leaves the task as it got, with nothing undone. Its images stay; resumed
//!   within a day, it goes late, as any paused one-off does. Once the task is started, the
//!   images kept for it are deleted and its row names none.

use std::sync::Arc;

use jiff::tz::TimeZone;

use super::kinds::{Pause, Ran, RunKind};
use super::rows::{self, Asking, Kept, Taken, Took};
use super::sending::{Blocked, NewTaskPlan, Went};
use super::times::{self, GRACE, Run};
use super::{MISSED, SKIPPED, Schedule, ScheduleTarget, Scheduled, SessionSetup, TaskSetup};
use crate::Core;
use crate::agent::AgentEvent;
use crate::error::{Error, Result};
use crate::pasted;
use crate::sessions::{Origin, is_busy_status, title_from};

/// How a run whose schedule a newer Swarmed changed, as it was taken, went.
pub(super) const UNREADABLE: &str = "Failed: a newer Swarmed changed this schedule as it ran";

/// What a run passed over writes: the schedule's next time, when, how it went, and how many
/// runs it missed with it.
type PassedOver = (Option<i64>, i64, Ran, u32);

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
                let missed = Ran::new(RunKind::Missed, MISSED);
                self.pass_over(schedule.id, due, (next, now, missed, count))?;
                return Ok(true);
            }
            Run::Goes { late, next } => (late, next),
        };
        match self.blocked(&schedule.target) {
            Blocked::Waits => return Ok(false),
            Blocked::Pause(pause) => {
                let paused = self.store().schedule_pause_due(
                    schedule.id,
                    due,
                    &pause,
                    (now, &pause.not_sent()),
                )?;
                self.told_paused(schedule.id, paused, &pause);
                return Ok(true);
            }
            Blocked::No => {}
        }
        if self.previous_busy(schedule) {
            let skipped = Ran::new(RunKind::Skipped, SKIPPED);
            self.pass_over(schedule.id, due, (next, now, skipped, 1))?;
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
    fn pass_over(&self, id: i64, due: i64, passed: PassedOver) -> Result<()> {
        let (next, at, last, missed) = passed;
        let taken = Taken {
            next,
            at,
            last: Some(&last),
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
            Blocked::Pause(pause) => {
                self.pause_asked(schedule, asked, &pause, now)?;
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
    /// gone, and pauses it as `pause` says, telling the user if it was not paused already.
    fn pause_asked(&self, schedule: &Schedule, asked: i64, pause: &Pause, now: i64) -> Result<()> {
        let last = pause.not_sent();
        let dropped = self
            .store()
            .schedule_pause_asked(schedule.id, asked, pause, (now, &last))?;
        if dropped && schedule.paused.is_none() {
            self.told_paused(schedule.id, true, pause);
        } else if dropped {
            self.schedules_changed();
        }
        Ok(())
    }

    /// Tells every front end that schedule `id` was paused as `pause` says, once: when
    /// `paused` says this pause is the one that paused it.
    fn told_paused(&self, id: i64, paused: bool, pause: &Pause) {
        if !paused {
            return;
        }
        self.live.publish_apart(AgentEvent::SchedulePaused {
            schedule: id,
            why: pause.why.clone(),
            kind: pause.kind,
        });
        self.schedules_changed();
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
                let failed = Ran::new(RunKind::Failed, UNREADABLE);
                self.store().schedule_ran(schedule.id, &failed, None)?;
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
            Ok(went) => (went.ran(late.as_deref()), went.session()),
            Err(error) => (Ran::failed(&error), None),
        };
        self.store().schedule_ran(schedule.id, &last, session)?;
        self.schedules_changed();
        Ok(())
    }

    /// Sends `schedule`'s prompt where it goes, recorded as its run `scheduled`. A new session
    /// that could not start pauses the schedule, saying why, once.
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
        let went = match &schedule.target {
            ScheduleTarget::Session { session_id } => {
                self.deliver_into(*session_id, prompt, origin)?
            }
            ScheduleTarget::NewSession { task_id, start } => {
                let options = start.options();
                self.deliver_new_session((*task_id, &options), prompt, origin)?
            }
            ScheduleTarget::NewTask {
                project_id,
                start,
                task,
            } => {
                let new_task = (*project_id, start, task);
                let started = self.start_new_task(schedule, new_task, origin).await;
                started.unwrap_or_else(|error| Went::Paused(Pause::start_failed(&error)))
            }
        };
        if let Went::Paused(pause) = &went {
            let paused = self.store().schedule_pause_if_running(schedule.id, pause)?;
            self.told_paused(schedule.id, paused, pause);
        }
        Ok(went)
    }

    /// Starts `schedule`'s new task in repository `project_id`, its session as `start` says,
    /// set up as `task` says, with the images kept for it; once it is started, those are
    /// deleted and the row names none.
    async fn start_new_task(
        self: &Arc<Self>,
        schedule: &Schedule,
        (project_id, start, task): (i64, &SessionSetup, &TaskSetup),
        origin: Origin,
    ) -> Result<Went> {
        let folder = self.paths.schedule_images(schedule.id);
        let images = pasted::read_back(&folder, &task.images).map_err(|error| match error {
            Error::NotPastedImage(_) => Error::ScheduleInvalid(
                "an image pasted for it is not kept any more: edit it and paste it again"
                    .to_string(),
            ),
            error => error,
        })?;
        let prompt = schedule.prompt.as_str();
        let plan = NewTaskPlan {
            named: task.name.clone().map(|name| (name, title_from(prompt))),
            issue: task.issue,
            tracker_issue: task.tracker_issue.clone(),
            existing_branch: task.branch.as_deref(),
            environment: task.environment.clone(),
            account: task.account.clone(),
            pull: task.pull,
            files: task.files.clone(),
            sessions: task.sessions.clone(),
            github: task.github.clone(),
            images,
        };
        let went = self
            .deliver_new_task((project_id, start), plan, prompt, origin)
            .await?;
        if matches!(went, Went::StartedTask { .. }) && !task.images.is_empty() {
            // The task is started whatever this comes to: images left go with the schedule.
            self.images_handed_on(schedule.id, start, task).ok();
        }
        Ok(went)
    }

    /// Empties the names of the images kept for schedule `id`, whose run started its task set
    /// up as `task` says, on its row, and deletes them, unless an edit, a pause or Run now came
    /// meanwhile: that run goes again, with them.
    fn images_handed_on(&self, id: i64, start: &SessionSetup, task: &TaskSetup) -> Result<()> {
        let none = TaskSetup {
            images: Vec::new(),
            ..task.clone()
        };
        let (was, now) = (rows::whole_of(start, task)?, rows::whole_of(start, &none)?);
        if self.store().schedule_images_handed_on(id, &was, &now)? {
            self.schedule_images_forget(id);
        }
        Ok(())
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
