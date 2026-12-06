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

use rusqlite::{OptionalExtension, Row, params};

use super::kinds::{Pause, PausedKind, Ran, RunKind, kind_read};
use super::{
    NewSchedule, Schedule, ScheduleRule, ScheduleTarget, Scheduled, SessionSetup, TargetParts,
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
    Taken(NewSchedule),
    /// A run whose row, as it was taken, this Swarmed cannot read: a newer one edited it.
    Unreadable,
}

const SCHEDULE_SELECT: &str = "SELECT id, prompt, rule, session_id, task_id, project_id, start, \
                               next_at, asked_at, paused, last_at, last, last_session, missed, \
                               created_at, paused_kind, last_kind FROM schedules";

/// What a take returns of the row it took.
const TOOK: &str = "RETURNING prompt, rule, session_id, task_id, project_id, start";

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
        ScheduleTarget::NewTask { project_id, start } => (
            None,
            None,
            Some(*project_id),
            Some(serde_json::to_string(start)?),
        ),
    })
}

/// The target the columns hold, or `None` for what this Swarmed cannot read: a newer one's.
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
        }),
        (None, None, None, _) => None,
    }
}

/// The schedule a row holds, or `None` for one this Swarmed cannot read: a rule or a target
/// a newer Swarmed wrote. It costs only itself: left out of lists, and never run here.
fn kept_from_row(row: &Row<'_>) -> rusqlite::Result<Option<Kept>> {
    let rule = serde_json::from_str::<ScheduleRule>(&row.get::<_, String>(2)?).ok();
    let target = target_of((row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?));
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
    let target = target_of((row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?));
    Ok(match (rule, target) {
        (Some(rule), Some(target)) => Took::Taken(NewSchedule {
            prompt: row.get(0)?,
            rule,
            target,
        }),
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

    /// Writes a new schedule, running from `next_at`, made at `now`; returns its id.
    pub(super) fn schedule_insert(
        &self,
        new: &NewSchedule,
        next_at: Option<i64>,
        now: i64,
    ) -> Result<i64> {
        let (session_id, task_id, project_id, start) = columns_of(&new.target)?;
        self.conn.execute(
            "INSERT INTO schedules (prompt, rule, session_id, task_id, project_id, start, \
             next_at, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                new.prompt,
                serde_json::to_string(&new.rule)?,
                session_id,
                task_id,
                project_id,
                start,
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
        let (session_id, task_id, project_id, start) = columns_of(&new.target)?;
        // Every expression reads the row as it was: `paused` in the first is the old one.
        let changed = self.conn.execute(
            "UPDATE schedules SET prompt = ?2, rule = ?3, session_id = ?4, task_id = ?5, \
             project_id = ?6, start = ?7, \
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
                unpause
            ],
        )?;
        Ok(changed > 0)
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
                fetched_head: None,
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
}
