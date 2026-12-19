//! A schedule's row: how it is read and written, and the takes that keep a run from going
//! twice.
//!
//! A run is taken off its row before anything is sent, by one statement that changes the row
//! only if it still says what was read: the time due (`schedule_take_if_due`) or the time Run
//! now was asked at (`schedule_take_asked`). Two Swarmeds, or a pause, an edit or a removal
//! that came first, leave nothing to take. The take returns the prompt, rule and place as the
//! row holds them at that moment, and that is what is sent: an edit racing a run sends the old
//! schedule or the new one, never the old prompt to the new place.
//!
//! Why it is paused and how its last run went are written as words and as kinds in the same
//! statement, and the kinds read as `kinds.rs` says: from the words where an older Swarmed left
//! none, or left one the words contradict.
//!
//! Where it goes is kept in the columns a watch's row has too ([`columns_of`], [`target_of`]):
//! a session, a task or a repository by id, and a new session's setup in `start`. A new task
//! with more than its first session's setup (its issue, pull request, branch, environment,
//! account, files, mentions or pasted images: [`TaskSetup`]) is kept whole instead, in
//! `new_task`, with `start` NULL: an older Swarmed then reads the row as one it cannot, passes
//! it over and never starts the task without what it was set up with. A plain one is written
//! as before, for an older Swarmed to run.
//!
//! `new_task` is read strictly ([`whole_read`]): a key this Swarmed does not know, at any
//! depth, makes the row one it cannot read. A later part of a new task's setup is added as a
//! key of its own, and Swarmeds older than it then pass the row over, as they pass over a rule
//! or a place they cannot read: dropped while reading, the part would be lost when an edit here
//! wrote the row back without it.
//!
//! The images kept for a new task are handed on once its run started it
//! (`schedule_images_handed_on`): their names are emptied only on a row that is done, not one
//! an edit, a pause or Run now set to go again meanwhile, which keeps its images for that run.

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::kinds::{Pause, PausedKind, Ran, RunKind, kind_read};
use super::{
    NewSchedule, Schedule, ScheduleRule, ScheduleTarget, Scheduled, SessionSetup, TargetParts,
    TaskSetup,
};
use crate::agent::AgentEvent;
use crate::error::Result;
use crate::sessions::event_from_json;
use crate::store::Store;

/// A schedule's row as this Swarmed reads it, with whether Run now was asked for.
#[derive(Debug, Clone)]
pub(crate) struct Kept {
    pub(super) schedule: Schedule,
    /// When the user asked for it to run now, if they did and it has not run since.
    pub(super) asked_at: Option<i64>,
}

/// What taking a due run off a schedule's row writes there.
#[derive(Debug, Clone, Copy)]
pub(super) struct Taken<'a> {
    /// Its next time.
    pub(super) next: Option<i64>,
    /// When it came due and was taken.
    pub(super) at: i64,
    /// How the run went, if that is known already: missed or skipped.
    pub(super) last: Option<&'a Ran>,
    /// How many runs it missed with this one.
    pub(super) missed: u32,
}

/// What taking the run the user asked for writes on a schedule's row.
#[derive(Debug, Clone, Copy)]
pub(super) struct Asking {
    /// When Run now was asked for, as the row says.
    pub(super) asked: i64,
    /// When it is taken.
    pub(super) at: i64,
    /// Whether it runs once: it is done with then.
    pub(super) once: bool,
    /// The time due this run stands for, asked for when it came: the schedule moves on to
    /// `next` then, if its row is still due at it.
    pub(super) folded: Option<i64>,
    /// The time after `folded`.
    pub(super) next: Option<i64>,
}

/// What a take found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Took {
    /// Nothing: the row no longer said what was read.
    Left,
    /// The run, as the row held it when it was taken.
    Taken(Box<NewSchedule>),
    /// A run whose row, as it was taken, this Swarmed cannot read: a newer one edited it.
    Unreadable,
}

const SCHEDULE_SELECT: &str = "SELECT id, prompt, rule, session_id, task_id, project_id, start, \
                               next_at, asked_at, paused, last_at, last, last_session, missed, \
                               created_at, paused_kind, last_kind, new_task FROM schedules";

/// What a take returns of the row it took.
const TOOK: &str = "RETURNING prompt, rule, session_id, task_id, project_id, start, new_task";

/// Where `target` goes as the columns hold it: the session, the task, the repository, and a
/// new session's setup as JSON.
pub(crate) type Columns = (Option<i64>, Option<i64>, Option<i64>, Option<String>);

/// The columns that hold where `target` goes, as [`Columns`] says.
pub(crate) fn columns_of(target: &ScheduleTarget) -> Result<Columns> {
    Ok(match target {
        ScheduleTarget::Session { session_id } => (Some(*session_id), None, None, None),
        ScheduleTarget::NewSession { task_id, start } => (
            None,
            Some(*task_id),
            None,
            Some(serde_json::to_string(start)?),
        ),
        ScheduleTarget::NewTask {
            project_id, start, ..
        } => (
            None,
            None,
            Some(*project_id),
            Some(serde_json::to_string(start)?),
        ),
    })
}

/// The target the columns hold, or `None` for what this Swarmed cannot read: a newer one's. A
/// new task read from them is a plain one, with nothing but its session's setup.
pub(crate) fn target_of(columns: Columns) -> Option<ScheduleTarget> {
    let start = |json: Option<String>| serde_json::from_str::<SessionSetup>(&json?).ok();
    match columns {
        (Some(session_id), ..) => Some(ScheduleTarget::Session { session_id }),
        (None, Some(task_id), _, json) => Some(ScheduleTarget::NewSession {
            task_id,
            start: start(json)?,
        }),
        (None, None, Some(project_id), json) => Some(ScheduleTarget::NewTask {
            project_id,
            start: start(json)?,
            task: TaskSetup::default(),
        }),
        (None, None, None, _) => None,
    }
}

/// A new task kept whole, as `new_task` holds it: its first session's setup and the rest.
#[derive(Debug, Deserialize)]
struct Whole {
    start: SessionSetup,
    task: TaskSetup,
}

/// A new task kept whole, as it is written ([`Whole`]).
#[derive(Debug, Serialize)]
struct WholeWritten<'a> {
    start: &'a SessionSetup,
    task: &'a TaskSetup,
}

/// The JSON a new task whose session runs as `start`, set up as `task`, is kept whole as.
pub(super) fn whole_of(start: &SessionSetup, task: &TaskSetup) -> Result<String> {
    Ok(serde_json::to_string(&WholeWritten { start, task })?)
}

/// Where `target` goes as a schedule's row holds it: the columns a watch's row has too, and
/// its new task kept whole. One with more than its session's setup is kept whole, as is any
/// with `whole`, and the columns then hold its repository alone; a plain one is kept in the
/// columns, as before.
fn schedule_columns(target: &ScheduleTarget, whole: bool) -> Result<(Columns, Option<String>)> {
    match target {
        ScheduleTarget::NewTask {
            project_id,
            start,
            task,
        } if whole || !task.is_plain() => {
            let columns = (None, None, Some(*project_id), None);
            Ok((columns, Some(whole_of(start, task)?)))
        }
        _ => Ok((columns_of(target)?, None)),
    }
}

/// A new task kept whole as `json` holds it, or `None` for one this Swarmed cannot read: not
/// JSON of one, or with a key it does not know, at any depth: a later Swarmed's.
fn whole_read(json: &str) -> Option<Whole> {
    let mut unknown = false;
    let mut reading = serde_json::Deserializer::from_str(json);
    let whole: Whole = serde_ignored::deserialize(&mut reading, |_| unknown = true).ok()?;
    reading.end().ok()?;
    (!unknown).then_some(whole)
}

/// The target a schedule's row holds, or `None` for what this Swarmed cannot read: a new task
/// kept whole in `new_task` ([`whole_read`]), else what the columns hold ([`target_of`]).
fn schedule_target(columns: Columns, new_task: Option<String>) -> Option<ScheduleTarget> {
    match (columns, new_task) {
        ((None, None, Some(project_id), _), Some(json)) => {
            let Whole { start, task } = whole_read(&json)?;
            Some(ScheduleTarget::NewTask {
                project_id,
                start,
                task,
            })
        }
        (columns, _) => target_of(columns),
    }
}

/// The schedule a row holds, or `None` for one this Swarmed cannot read: a rule or a target
/// a newer Swarmed wrote. It costs only itself: left out of lists, and never run here.
fn kept_from_row(row: &Row<'_>) -> rusqlite::Result<Option<Kept>> {
    let rule = serde_json::from_str::<ScheduleRule>(&row.get::<_, String>(2)?).ok();
    let columns = (row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?);
    let target = schedule_target(columns, row.get(17)?);
    let (Some(rule), Some(target)) = (rule, target) else {
        return Ok(None);
    };
    let paused: Option<String> = row.get(9)?;
    let paused_kind: Option<String> = row.get(15)?;
    let paused_kind = paused.as_deref().map(|words| {
        let kept = paused_kind.as_deref();
        kind_read(kept, words, PausedKind::named, PausedKind::of_words)
    });
    let last: Option<String> = row.get(11)?;
    let last_kind: Option<String> = row.get(16)?;
    let last_kind = last.as_deref().map(|words| {
        kind_read(
            last_kind.as_deref(),
            words,
            RunKind::named,
            RunKind::of_words,
        )
    });
    let schedule = Schedule {
        id: row.get(0)?,
        prompt: row.get(1)?,
        rule,
        target,
        place: String::new(),
        target_parts: TargetParts::default(),
        next_at: row.get(7)?,
        paused,
        paused_kind,
        last_at: row.get(10)?,
        last,
        last_kind,
        last_session: row.get(12)?,
        missed: u32::try_from(row.get::<_, i64>(13)?).unwrap_or(u32::MAX),
        created_at: row.get(14)?,
    };
    Ok(Some(Kept {
        schedule,
        asked_at: row.get(8)?,
    }))
}

/// The run a take returned ([`TOOK`]).
fn took_from_row(row: &Row<'_>) -> rusqlite::Result<Took> {
    let rule = serde_json::from_str::<ScheduleRule>(&row.get::<_, String>(1)?).ok();
    let columns = (row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?);
    let target = schedule_target(columns, row.get(6)?);
    Ok(match (rule, target) {
        (Some(rule), Some(target)) => Took::Taken(Box::new(NewSchedule {
            prompt: row.get(0)?,
            rule,
            target,
            images: Vec::new(),
        })),
        _ => Took::Unreadable,
    })
}

/// The columns a pause is kept in: its words and its kind's name; none for no pause.
fn pause_columns(pause: Option<&Pause>) -> (Option<&str>, Option<&'static str>) {
    pause.map_or((None, None), |pause| {
        (Some(pause.why.as_str()), Some(pause.kind.name()))
    })
}

impl Store {
    /// Every schedule this Swarmed can read, oldest first.
    pub(super) fn schedules_kept(&self) -> Result<Vec<Kept>> {
        let sql = format!("{SCHEDULE_SELECT} ORDER BY id");
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map([], kept_from_row)?;
        let kept = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(kept.into_iter().flatten().collect())
    }

    /// Schedule `id`, if there is one this Swarmed can read.
    pub(super) fn schedule_kept(&self, id: i64) -> Result<Option<Kept>> {
        let sql = format!("{SCHEDULE_SELECT} WHERE id = ?1");
        let row = self
            .conn
            .query_row(&sql, params![id], kept_from_row)
            .optional()?;
        Ok(row.flatten())
    }

    /// The schedules to run at `now`, in the order to try them: those the user asked to run
    /// now, and those running and due, the one asked for or due first first. One this Swarmed
    /// cannot read is passed over.
    pub(super) fn schedules_due_now(&self, now: i64) -> Result<Vec<Kept>> {
        let sql = format!(
            "{SCHEDULE_SELECT} WHERE asked_at IS NOT NULL OR (paused IS NULL AND next_at <= ?1) \
             ORDER BY COALESCE(asked_at, next_at), id"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map(params![now], kept_from_row)?;
        let kept = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(kept.into_iter().flatten().collect())
    }

    /// Writes a new schedule, running from `next_at`, made at `now`; returns its id. One with
    /// images still to keep is kept whole, for their names to be written in once they are.
    pub(super) fn schedule_insert(
        &self,
        new: &NewSchedule,
        next_at: Option<i64>,
        now: i64,
    ) -> Result<i64> {
        let whole = !new.images.is_empty();
        let ((session_id, task_id, project_id, start), new_task) =
            schedule_columns(&new.target, whole)?;
        self.conn.execute(
            "INSERT INTO schedules (prompt, rule, session_id, task_id, project_id, start, \
             new_task, next_at, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                new.prompt,
                serde_json::to_string(&new.rule)?,
                session_id,
                task_id,
                project_id,
                start,
                new_task,
                next_at,
                now
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Gives schedule `id` a new prompt, time and place, running from `next_at` unless it is
    /// paused; with `unpause`, a pause is taken off too. Says whether it was there.
    pub(super) fn schedule_update(
        &self,
        id: i64,
        new: &NewSchedule,
        next_at: Option<i64>,
        unpause: bool,
    ) -> Result<bool> {
        let whole = !new.images.is_empty();
        let ((session_id, task_id, project_id, start), new_task) =
            schedule_columns(&new.target, whole)?;
        // Every expression reads the row as it was: `paused` in the first is the old one.
        let changed = self.conn.execute(
            "UPDATE schedules SET prompt = ?2, rule = ?3, session_id = ?4, task_id = ?5, \
             project_id = ?6, start = ?7, new_task = ?10, \
             next_at = CASE WHEN paused IS NULL OR ?9 THEN ?8 ELSE NULL END, \
             paused = CASE WHEN ?9 THEN NULL ELSE paused END, \
             paused_kind = CASE WHEN ?9 THEN NULL ELSE paused_kind END WHERE id = ?1",
            params![
                id,
                new.prompt,
                serde_json::to_string(&new.rule)?,
                session_id,
                task_id,
                project_id,
                start,
                next_at,
                unpause,
                new_task
            ],
        )?;
        Ok(changed > 0)
    }

    /// Writes `now` as the new task schedule `id` keeps whole, if it keeps `was` still, both as
    /// [`whole_of`] writes them: an edit or a removal that came first is never written over.
    /// Says whether it did.
    pub(super) fn schedule_whole_swap(&self, id: i64, was: &str, now: &str) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE schedules SET new_task = ?3 WHERE id = ?1 AND new_task = ?2",
            params![id, was, now],
        )?;
        Ok(changed > 0)
    }

    /// Writes `now` as the new task schedule `id` keeps whole, once its run started the task,
    /// if it keeps `was` still and is done: it has no time to come, no Run now asked and no
    /// pause, all of which mean it goes again, with its images. Says whether it did.
    pub(super) fn schedule_images_handed_on(&self, id: i64, was: &str, now: &str) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE schedules SET new_task = ?3 WHERE id = ?1 AND new_task = ?2 \
             AND next_at IS NULL AND asked_at IS NULL AND paused IS NULL",
            params![id, was, now],
        )?;
        Ok(changed > 0)
    }

    /// Whether there is a row for schedule `id`, whether or not this Swarmed can read it.
    pub(crate) fn schedule_there(&self, id: i64) -> Result<bool> {
        let there = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM schedules WHERE id = ?1)",
            params![id],
            |row| row.get(0),
        )?;
        Ok(there)
    }

    /// Pauses schedule `id` as `paused` says, or with `None` lets it run from `next_at`.
    pub(super) fn schedule_set_paused(
        &self,
        id: i64,
        paused: Option<&Pause>,
        next_at: Option<i64>,
    ) -> Result<()> {
        let (why, kind) = pause_columns(paused);
        self.conn.execute(
            "UPDATE schedules SET paused = ?2, paused_kind = ?3, next_at = ?4 WHERE id = ?1",
            params![id, why, kind, next_at],
        )?;
        Ok(())
    }

    /// Takes the pause off schedule `id`, a one-off resumed more than a day past its time, and
    /// counts it as missed, at `at`, as `last` says.
    pub(super) fn schedule_missed_on_resume(&self, id: i64, at: i64, last: &Ran) -> Result<()> {
        self.conn.execute(
            "UPDATE schedules SET paused = NULL, paused_kind = NULL, next_at = NULL, \
             last_at = ?2, last = ?3, last_kind = ?4, missed = missed + 1 WHERE id = ?1",
            params![id, at, last.said, last.kind.name()],
        )?;
        Ok(())
    }

    /// Pauses schedule `id` as `pause` says if it runs, and says whether it did: one paused
    /// already is left, so that the user is told once.
    pub(super) fn schedule_pause_if_running(&self, id: i64, pause: &Pause) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE schedules SET paused = ?2, paused_kind = ?3, next_at = NULL \
             WHERE id = ?1 AND paused IS NULL",
            params![id, pause.why, pause.kind.name()],
        )?;
        Ok(changed > 0)
    }

    /// Pauses schedule `id` as `pause` says in place of its run due at `due`, which is not
    /// taken, writing `last` as of `at`; says whether it did. One whose row moved on is left.
    pub(super) fn schedule_pause_due(
        &self,
        id: i64,
        due: i64,
        pause: &Pause,
        (at, last): (i64, &Ran),
    ) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE schedules SET paused = ?3, paused_kind = ?4, next_at = NULL, last_at = ?5, \
             last = ?6, last_kind = ?7 WHERE id = ?1 AND next_at = ?2 AND paused IS NULL",
            params![
                id,
                due,
                pause.why,
                pause.kind.name(),
                at,
                last.said,
                last.kind.name()
            ],
        )?;
        Ok(changed > 0)
    }

    /// Drops the run the user asked for at `asked` off schedule `id` and pauses it as `pause`
    /// says, unless it is paused already, writing `last` as of `at`; says whether it was still
    /// asked.
    pub(super) fn schedule_pause_asked(
        &self,
        id: i64,
        asked: i64,
        pause: &Pause,
        (at, last): (i64, &Ran),
    ) -> Result<bool> {
        // Every expression reads the row as it was: a pause there already stays, kind and all.
        let changed = self.conn.execute(
            "UPDATE schedules SET asked_at = NULL, \
             paused_kind = CASE WHEN paused IS NULL THEN ?4 ELSE paused_kind END, \
             paused = COALESCE(paused, ?3), next_at = NULL, last_at = ?5, last = ?6, \
             last_kind = ?7 WHERE id = ?1 AND asked_at = ?2",
            params![
                id,
                asked,
                pause.why,
                pause.kind.name(),
                at,
                last.said,
                last.kind.name()
            ],
        )?;
        Ok(changed > 0)
    }

    /// Notes that the user asked schedule `id` to run now, at `at`. Says whether it was there.
    pub(super) fn schedule_ask(&self, id: i64, at: i64) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE schedules SET asked_at = ?2 WHERE id = ?1",
            params![id, at],
        )?;
        Ok(changed > 0)
    }

    /// Takes the run of schedule `id` that is due at `due` off its row, as `taken` says, if
    /// the row still says it is due then and the schedule runs; returns the run as taken.
    pub(super) fn schedule_take_if_due(
        &self,
        id: i64,
        due: i64,
        taken: &Taken<'_>,
    ) -> Result<Took> {
        let sql = format!(
            "UPDATE schedules SET next_at = ?3, last_at = ?4, last = COALESCE(?5, last), \
             last_kind = COALESCE(?6, last_kind), missed = missed + ?7 \
             WHERE id = ?1 AND next_at = ?2 AND paused IS NULL {TOOK}"
        );
        let last = taken.last.map(|last| last.said.as_str());
        let kind = taken.last.map(|last| last.kind.name());
        let values = params![id, due, taken.next, taken.at, last, kind, taken.missed];
        let took = self
            .conn
            .query_row(&sql, values, took_from_row)
            .optional()?;
        Ok(took.unwrap_or(Took::Left))
    }

    /// Takes the run the user asked for off schedule `id`'s row, as `asking` says, if it is
    /// still asked for; returns the run as taken. A one-off is done with then, and a run that
    /// stands for a time due moves the schedule on.
    pub(super) fn schedule_take_asked(&self, id: i64, asking: &Asking) -> Result<Took> {
        let sql = format!(
            "UPDATE schedules SET asked_at = NULL, last_at = ?3, \
             next_at = CASE WHEN ?4 THEN NULL WHEN next_at = ?5 THEN ?6 ELSE next_at END \
             WHERE id = ?1 AND asked_at = ?2 {TOOK}"
        );
        let values = params![
            id,
            asking.asked,
            asking.at,
            asking.once,
            asking.folded,
            asking.next
        ];
        let took = self
            .conn
            .query_row(&sql, values, took_from_row)
            .optional()?;
        Ok(took.unwrap_or(Took::Left))
    }

    /// Writes how schedule `id`'s run went, and the session it went to or started.
    pub(super) fn schedule_ran(&self, id: i64, last: &Ran, session: Option<i64>) -> Result<()> {
        self.conn.execute(
            "UPDATE schedules SET last = ?2, last_kind = ?3, \
             last_session = COALESCE(?4, last_session) WHERE id = ?1",
            params![id, last.said, last.kind.name(), session],
        )?;
        Ok(())
    }

    /// Deletes schedule `id`; says whether it was there.
    pub(super) fn schedule_delete(&self, id: i64) -> Result<bool> {
        let changed = self
            .conn
            .execute("DELETE FROM schedules WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    /// Deletes the schedules into task `task` and into its sessions; says how many there were.
    pub(super) fn schedules_delete_into_task(&self, task: i64) -> Result<usize> {
        let deleted = self.conn.execute(
            "DELETE FROM schedules WHERE task_id = ?1 \
             OR session_id IN (SELECT id FROM sessions WHERE task_id = ?1)",
            params![task],
        )?;
        Ok(deleted)
    }

    /// Whether a schedule that runs, with a time to come, points at task `task` or at one of
    /// its sessions.
    pub(crate) fn schedule_live_into_task(&self, task: i64) -> Result<bool> {
        let live = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM schedules WHERE paused IS NULL \
             AND next_at IS NOT NULL AND (task_id = ?1 \
             OR session_id IN (SELECT id FROM sessions WHERE task_id = ?1)))",
            params![task],
            |row| row.get(0),
        )?;
        Ok(live)
    }

    /// Whether any schedule goes into session `session`.
    pub(crate) fn schedules_into_session(&self, session: i64) -> Result<bool> {
        let any = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM schedules WHERE session_id = ?1)",
            params![session],
            |row| row.get(0),
        )?;
        Ok(any)
    }

    /// Which run of a schedule sent session `session`'s latest message, if one did.
    pub(super) fn latest_message_scheduled(&self, session: i64) -> Result<Option<Scheduled>> {
        // The event's type is the first thing in its JSON, which keeps this prefix match.
        let latest: Option<String> = self
            .conn
            .query_row(
                "SELECT event FROM session_events WHERE session_id = ?1 AND event LIKE ?2 \
                 ORDER BY id DESC LIMIT 1",
                params![session, "{\"type\":\"user_message\"%"],
                |row| row.get(0),
            )
            .optional()?;
        let event = latest.as_deref().map(event_from_json);
        Ok(match event {
            Some(AgentEvent::UserMessage { scheduled, .. }) => scheduled,
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A store with one session, and a schedule into it every hour, due at `due`.
    fn with_a_schedule(due: i64) -> (tempfile::TempDir, Store, i64) {
        let dir = tempfile::tempdir().expect("temp dir");
        let store = Store::open(&dir.path().join("swarmed.db")).expect("opens");
        let project = store.project_insert("p", dir.path()).expect("inserts");
        let task = store
            .task_insert(&crate::store::NewTask {
                project_id: project.id,
                name: "t",
                branch: "b",
                base_ref: "main",
                worktree_path: dir.path(),
                slot: 1,
                environment: None,
                branch_made: true,
                issue: None,
                tracker_issue: None,
                fetched_head: None,
                account: None,
                group_task: None,
            })
            .expect("inserts");
        let options = crate::SessionOptions::default();
        let session = store.session_insert(task.id, &options).expect("inserts");
        let new = NewSchedule {
            prompt: "first".to_string(),
            rule: ScheduleRule::Every {
                hours: 1,
                from: due,
            },
            target: ScheduleTarget::Session {
                session_id: session.id,
            },
            images: Vec::new(),
        };
        let id = store
            .schedule_insert(&new, Some(due), due)
            .expect("inserts");
        (dir, store, id)
    }

    fn taken(next: i64) -> Taken<'static> {
        Taken {
            next: Some(next),
            at: next - 3600,
            last: None,
            missed: 0,
        }
    }

    #[test]
    fn a_run_is_taken_once_and_as_the_row_is_then() {
        let (_dir, store, id) = with_a_schedule(1_000);
        let first = store.schedule_take_if_due(id, 1_000, &taken(4_600));
        assert!(matches!(first.expect("takes"), Took::Taken(run) if run.prompt == "first"));
        // Taken already: a second take of the same run, here or in another Swarmed, finds none.
        let again = store.schedule_take_if_due(id, 1_000, &taken(4_600));
        assert_eq!(again.expect("looks"), Took::Left);
    }

    #[test]
    fn a_pause_or_an_edit_that_came_first_leaves_the_run() {
        let (_dir, store, id) = with_a_schedule(1_000);
        store
            .schedule_set_paused(id, Some(&Pause::of(PausedKind::ByYou)), None)
            .expect("pauses");
        let paused = store.schedule_take_if_due(id, 1_000, &taken(4_600));
        assert_eq!(paused.expect("looks"), Took::Left);

        let (_dir, store, id) = with_a_schedule(1_000);
        let kept = store.schedule_kept(id).expect("reads").expect("there");
        let edited = NewSchedule {
            prompt: "second".to_string(),
            rule: kept.schedule.rule.clone(),
            target: kept.schedule.target.clone(),
            images: Vec::new(),
        };
        store
            .schedule_update(id, &edited, Some(9_000), false)
            .expect("edits");
        let moved = store.schedule_take_if_due(id, 1_000, &taken(4_600));
        assert_eq!(moved.expect("looks"), Took::Left);
        // An edit that kept the time is sent as edited, never the prompt read before it.
        store
            .schedule_update(id, &edited, Some(1_000), false)
            .expect("edits");
        let run = store.schedule_take_if_due(id, 1_000, &taken(4_600));
        assert!(matches!(run.expect("takes"), Took::Taken(run) if run.prompt == "second"));
    }

    #[test]
    fn a_run_asked_for_is_taken_once_and_stands_for_the_time_due_it_came_at() {
        let (_dir, store, id) = with_a_schedule(1_000);
        store.schedule_ask(id, 1_010).expect("asks");
        let asking = Asking {
            asked: 1_010,
            at: 1_012,
            once: false,
            folded: Some(1_000),
            next: Some(4_600),
        };
        let first = store.schedule_take_asked(id, &asking).expect("takes");
        assert!(matches!(first, Took::Taken(_)));
        let row = store.schedule_kept(id).expect("reads").expect("there");
        assert_eq!((row.asked_at, row.schedule.next_at), (None, Some(4_600)));
        assert_eq!(
            store.schedule_take_asked(id, &asking).expect("looks"),
            Took::Left
        );
        // Asked again meanwhile: the earlier ask is not the one there.
        store.schedule_ask(id, 1_020).expect("asks");
        assert_eq!(
            store.schedule_take_asked(id, &asking).expect("looks"),
            Took::Left
        );
    }

    #[test]
    fn an_edit_that_moves_it_elsewhere_takes_a_pause_off_and_one_by_you_stays() {
        let (_dir, store, id) = with_a_schedule(1_000);
        store
            .schedule_set_paused(id, Some(&Pause::of(PausedKind::SessionClosed)), None)
            .expect("pauses");
        let kept = store.schedule_kept(id).expect("reads").expect("there");
        let new = NewSchedule {
            prompt: "first".to_string(),
            rule: kept.schedule.rule.clone(),
            target: kept.schedule.target.clone(),
            images: Vec::new(),
        };
        store
            .schedule_update(id, &new, Some(5_000), false)
            .expect("edits");
        let row = store.schedule_kept(id).expect("reads").expect("there");
        assert_eq!(
            row.schedule.paused.as_deref(),
            Some("Its session is closed")
        );
        assert_eq!(row.schedule.paused_kind, Some(PausedKind::SessionClosed));
        assert_eq!(row.schedule.next_at, None);
        store
            .schedule_update(id, &new, Some(5_000), true)
            .expect("edits");
        let row = store.schedule_kept(id).expect("reads").expect("there");
        assert_eq!(
            (
                row.schedule.paused,
                row.schedule.paused_kind,
                row.schedule.next_at
            ),
            (None, None, Some(5_000))
        );
    }

    #[test]
    fn a_row_an_older_swarmed_wrote_has_its_kinds_read_from_its_words() {
        let (_dir, store, id) = with_a_schedule(1_000);
        let kinds = |store: &Store| {
            let row = store.schedule_kept(id).expect("reads").expect("there");
            (row.schedule.paused_kind, row.schedule.last_kind)
        };
        assert_eq!(kinds(&store), (None, None), "none before a pause or a run");
        // As an older Swarmed writes them: words alone.
        store
            .conn
            .execute(
                "UPDATE schedules SET paused = 'Its task was removed', \
                 last = 'Started session 4, 2 h late' WHERE id = ?1",
                params![id],
            )
            .expect("writes");
        assert_eq!(
            kinds(&store),
            (Some(PausedKind::TaskRemoved), Some(RunKind::StartedSession))
        );
        // Written here, with their kinds.
        store
            .schedule_set_paused(id, Some(&Pause::of(PausedKind::SessionClosed)), None)
            .expect("pauses");
        store
            .schedule_ran(id, &Ran::failed(&"no such agent"), None)
            .expect("writes");
        assert_eq!(
            kinds(&store),
            (Some(PausedKind::SessionClosed), Some(RunKind::Failed))
        );
        // An older Swarmed writes new words over them, and leaves the kinds as they were.
        store
            .conn
            .execute(
                "UPDATE schedules SET paused = 'Paused by you', last = 'Sent' WHERE id = ?1",
                params![id],
            )
            .expect("writes");
        assert_eq!(
            kinds(&store),
            (Some(PausedKind::ByYou), Some(RunKind::Sent))
        );
        // A newer Swarmed's words, which this one does not know, with a kind it does.
        store
            .conn
            .execute(
                "UPDATE schedules SET last = 'Echoed', last_kind = 'queued' WHERE id = ?1",
                params![id],
            )
            .expect("writes");
        assert_eq!(kinds(&store).1, Some(RunKind::Queued));
    }

    /// The columns schedule `id`'s place is kept in, as an older Swarmed reads them, and
    /// `new_task`.
    fn raw(store: &Store, id: i64) -> (Columns, Option<String>) {
        store
            .conn
            .query_row(
                "SELECT session_id, task_id, project_id, start, new_task FROM schedules \
                 WHERE id = ?1",
                params![id],
                |row| {
                    let columns = (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?);
                    Ok((columns, row.get(4)?))
                },
            )
            .expect("reads")
    }

    fn setup() -> SessionSetup {
        SessionSetup {
            agent: None,
            model: Some("opus".to_string()),
            supervision: crate::agent::Supervision::Ask,
            effort: None,
            fast: false,
            role: Some("planner".to_string()),
        }
    }

    #[test]
    fn every_place_reads_back_as_written_and_a_task_kept_whole_only_where_it_must_be() {
        let (_dir, store, id) = with_a_schedule(1_000);
        let first = |sql: &str| -> i64 {
            store
                .conn
                .query_row(sql, [], |row| row.get(0))
                .expect("one")
        };
        let (project_id, task_id) = (
            first("SELECT id FROM projects"),
            first("SELECT id FROM tasks"),
        );
        let session_id = first("SELECT id FROM sessions");
        let whole = TaskSetup {
            name: Some("export".to_string()),
            branch: Some("export".to_string()),
            environment: crate::EnvironmentChoice::Named("staging".to_string()),
            issue: Some(12),
            tracker_issue: Some(crate::TrackerIssue {
                tracker: crate::Tracker::Linear,
                key: "BON-12".to_string(),
            }),
            files: vec!["/tmp/notes.md".into()],
            sessions: vec![session_id],
            github: vec![14],
            images: vec!["pasted-1.png".to_string()],
            ..TaskSetup::default()
        };
        let places = [
            ScheduleTarget::Session { session_id },
            ScheduleTarget::NewSession {
                task_id,
                start: setup(),
            },
            ScheduleTarget::NewTask {
                project_id,
                start: setup(),
                task: TaskSetup::default(),
            },
            ScheduleTarget::NewTask {
                project_id,
                start: setup(),
                task: whole,
            },
        ];
        for target in places {
            let new = NewSchedule {
                prompt: "first".to_string(),
                rule: ScheduleRule::Once { at: 5_000 },
                target: target.clone(),
                images: Vec::new(),
            };
            store
                .schedule_update(id, &new, Some(5_000), false)
                .expect("edits");
            let kept = store.schedule_kept(id).expect("reads").expect("readable");
            assert_eq!(kept.schedule.target, target);
            let taken = store
                .schedule_take_if_due(id, 5_000, &taken(8_600))
                .expect("takes");
            assert!(
                matches!(&taken, Took::Taken(run) if run.target == target),
                "{taken:?}"
            );
            // An older Swarmed reads the columns alone: a task kept whole is none it can.
            let (columns, new_task) = raw(&store, id);
            let kept_whole =
                matches!(&target, ScheduleTarget::NewTask { task, .. } if !task.is_plain());
            assert_eq!(new_task.is_some(), kept_whole, "{target:?}");
            assert_eq!(target_of(columns).is_none(), kept_whole, "{target:?}");
        }
        // A newer Swarmed's new task this one cannot read costs only itself.
        store
            .conn
            .execute(
                "UPDATE schedules SET new_task = '{\"start\": 3}' WHERE id = ?1",
                params![id],
            )
            .expect("writes");
        assert!(store.schedule_kept(id).expect("reads").is_none());
        assert!(store.schedule_there(id).expect("looks"));
    }

    #[test]
    fn a_plain_task_with_images_to_keep_is_kept_whole_and_their_names_written_in_once() {
        let (_dir, store, _) = with_a_schedule(1_000);
        let project_id: i64 = store
            .conn
            .query_row("SELECT id FROM projects", [], |row| row.get(0))
            .expect("one");
        let new = NewSchedule {
            prompt: "first".to_string(),
            rule: ScheduleRule::Once { at: 5_000 },
            target: ScheduleTarget::NewTask {
                project_id,
                start: setup(),
                task: TaskSetup::default(),
            },
            images: vec!["iVBORw0KGgo=".to_string()],
        };
        let added = store
            .schedule_insert(&new, Some(5_000), 1_000)
            .expect("inserts");
        let (columns, new_task) = raw(&store, added);
        assert_eq!(columns.3, None);
        let was = whole_of(&setup(), &TaskSetup::default()).expect("writes");
        assert_eq!(new_task.as_deref(), Some(was.as_str()));
        let named = TaskSetup {
            images: vec!["pasted-1.png".to_string()],
            ..TaskSetup::default()
        };
        let now = whole_of(&setup(), &named).expect("writes");
        assert!(store.schedule_whole_swap(added, &was, &now).expect("swaps"));
        // Written over already: what was read before is not there to swap.
        assert!(!store.schedule_whole_swap(added, &was, &was).expect("looks"));
        let kept = store.schedule_kept(added).expect("reads").expect("there");
        assert!(
            matches!(kept.schedule.target, ScheduleTarget::NewTask { task, .. } if task == named)
        );
        assert!(store.schedule_delete(added).expect("deletes"));
        assert!(!store.schedule_there(added).expect("looks"));
    }

    /// A one-off into a new task kept whole with an image named, due at `5_000`, in the store of
    /// [`with_a_schedule`]; returns its id and the JSON its task is kept as.
    fn with_an_image(store: &Store) -> (i64, String) {
        let project_id: i64 = store
            .conn
            .query_row("SELECT id FROM projects", [], |row| row.get(0))
            .expect("one");
        let task = TaskSetup {
            images: vec!["pasted-1.png".to_string()],
            ..TaskSetup::default()
        };
        let new = NewSchedule {
            prompt: "first".to_string(),
            rule: ScheduleRule::Once { at: 5_000 },
            target: ScheduleTarget::NewTask {
                project_id,
                start: setup(),
                task: task.clone(),
            },
            images: Vec::new(),
        };
        let id = store
            .schedule_insert(&new, Some(5_000), 1_000)
            .expect("inserts");
        (id, whole_of(&setup(), &task).expect("writes"))
    }

    /// Takes the one-off `id` due at `5_000`, as a run does.
    fn take_once(store: &Store, id: i64) {
        let once = Taken {
            next: None,
            at: 5_000,
            last: None,
            missed: 0,
        };
        let took = store.schedule_take_if_due(id, 5_000, &once).expect("takes");
        assert!(matches!(took, Took::Taken(_)), "{took:?}");
    }

    /// What sets schedule `id`, taken, to go again.
    type SetAgain = fn(&Store, i64);

    /// An edit of its time alone.
    fn edited_later(store: &Store, id: i64) {
        let kept = store.schedule_kept(id).expect("reads").expect("there");
        let new = NewSchedule {
            prompt: "later".to_string(),
            rule: ScheduleRule::Once { at: 9_000 },
            target: kept.schedule.target,
            images: Vec::new(),
        };
        store
            .schedule_update(id, &new, Some(9_000), false)
            .expect("edits");
    }

    /// Run now.
    fn asked_again(store: &Store, id: i64) {
        assert!(store.schedule_ask(id, 6_000).expect("asks"));
    }

    /// A pause by the user.
    fn paused_by_you(store: &Store, id: i64) {
        let pause = Pause::of(PausedKind::ByYou);
        store
            .schedule_set_paused(id, Some(&pause), None)
            .expect("pauses");
    }

    #[test]
    fn images_are_handed_on_only_by_a_run_whose_schedule_does_not_go_again() {
        let (_dir, store, _) = with_a_schedule(1_000);
        let none = whole_of(&setup(), &TaskSetup::default()).expect("writes");
        let names = |store: &Store, id: i64| raw(store, id).1;

        // Done once it went: its names are emptied.
        let (id, was) = with_an_image(&store);
        take_once(&store, id);
        assert!(
            store
                .schedule_images_handed_on(id, &was, &none)
                .expect("swaps")
        );
        assert_eq!(names(&store, id).as_deref(), Some(none.as_str()));

        // Set to go again while its task started: an edit of its time, Run now, or a pause.
        let again: [SetAgain; 3] = [edited_later, asked_again, paused_by_you];
        for set_again in again {
            let (id, was) = with_an_image(&store);
            take_once(&store, id);
            set_again(&store, id);
            assert!(
                !store
                    .schedule_images_handed_on(id, &was, &none)
                    .expect("looks")
            );
            // It keeps them, for the run to come.
            assert_eq!(names(&store, id).as_deref(), Some(was.as_str()));
        }
    }

    #[test]
    fn a_new_task_kept_with_a_key_this_swarmed_does_not_know_is_unreadable() {
        let (_dir, store, _) = with_a_schedule(1_000);
        let (id, was) = with_an_image(&store);
        assert!(store.schedule_kept(id).expect("reads").is_some());
        let mut later: serde_json::Value = serde_json::from_str(&was).expect("json");
        later["task"]["reviewers"] = serde_json::json!(["ada"]);
        let at_the_top = serde_json::json!({
            "start": later["start"].clone(),
            "task": serde_json::from_str::<serde_json::Value>(&was).expect("json")["task"].clone(),
            "worktree": "shared"
        });
        for written in [later, at_the_top] {
            store
                .conn
                .execute(
                    "UPDATE schedules SET new_task = ?2 WHERE id = ?1",
                    params![id, written.to_string()],
                )
                .expect("writes");
            // Passed over, and so never edited here: what a later Swarmed added is kept.
            assert!(
                store.schedule_kept(id).expect("reads").is_none(),
                "{written}"
            );
            assert!(store.schedule_there(id).expect("looks"));
        }
    }
}
