//! Schedules: a prompt sent at a time, or again and again, into a session or a new one (#372).
//!
//! Some work comes back on its own: a dependency check every Monday, a nightly "run the flaky
//! tests", a reminder to an agent at 9:00 to pick up where it left off. Without schedules the
//! user has to be there at that time to type it: a queue (`queue.rs`) waits for a turn's end,
//! never for a time, and lives in memory. A schedule is a prompt, a time and where it goes.
//!
//! - **When** ([`ScheduleRule`]): once at a time, or again: every N hours from a first time,
//!   daily at a time of day, or on chosen weekdays at a time of day. Times of day are local, as
//!   the clock shows them, across changes of clocks too (`times.rs`).
//! - **Where** ([`ScheduleTarget`]): an existing session, a chat's among them; a new session in
//!   a task each time, on the agent and settings chosen; or a new task in a repository, named
//!   as a new task is (`naming.rs`), in its default environment. Only a schedule that runs once
//!   may start a new task, since each would make a worktree and run its setup
//!   ([`Error::ScheduleRepeatsNewTask`]; the user's decision).
//! - **What:** the prompt as the user wrote it. A `/skill` in it is called as in any message.
//! - **In the database, not a file** (`schedules` in `store.rs`): a schedule points at a
//!   session, task or repository by id, which only the database has, and its next time changes
//!   as it runs. Deleting a session or a repository deletes the schedules into it through their
//!   keys; removing a task only archives it, so the removal deletes those into the task and its
//!   sessions itself ([`Core::schedules_forgotten`]).
//! - **Sent by one Swarmed:** the one that keeps house (`presence.rs`), which looks every few
//!   seconds ([`follow_schedules`]); a command sends nothing. A run is taken off its row before
//!   anything is sent, and only if the row still says it is due (`schedule_take_if_due`): two
//!   Swarmeds, or an edit racing a run, never send one twice.
//! - **Through the queue, never into a turn** (`delivery.rs`): into an idle session it goes at
//!   once, starting its agent; behind a busy one, or one another Swarmed runs, it waits last in
//!   the queue, behind what the user queued, and goes when the turn ends. Nothing stops a turn.
//! - **Recorded as what it is:** with `scheduled` on the message ([`Scheduled`]): the schedule,
//!   when it was due and whether it went late. It is not the user's now, so it does not wake a
//!   snoozed session (`snooze.rs`); a permission request it leads to does. Kept for a new
//!   task's setup, it keeps `scheduled` in memory only: after a restart it goes as the user's,
//!   since the database keeps the text of what waits for a setup alone (`setup_prompt`).
//! - **Skipped while its last run works** (the user's decision): a run that comes due while
//!   the previous run of the same schedule is still busy (its message waiting in the queue, its
//!   session busy with it, or the session it started busy or waiting for its setup) is skipped
//!   and counted as missed.
//! - **Late and missed:** up to ten minutes late is on time (`GRACE`). A repeating run later
//!   than that was missed while no Swarmed kept house: it is skipped and counted, and the
//!   schedule runs at its next time. A one-off later than that goes, recorded as late, up to a
//!   day (`LATE_LIMIT`), and past that is missed and not sent (the user's decision, with no
//!   setting). A one-off that
//!   went or was missed keeps its row, without a next time, so that how it went can be read.
//! - **A closed session pauses it:** a schedule into a closed session cannot send. It is paused,
//!   saying why, and the house tells the user once ([`AgentEvent::SchedulePaused`], a notice).
//!   Resuming works its next time out from now; a one-off whose time passed is refused.
//! - **Run now** is the user's own ask: the house sends it within seconds, even while the last
//!   run works. Asked from the command line with no app open, it goes once one keeps house.
//! - **It keeps its task:** a task a live schedule points at, itself or through one of its
//!   sessions, is not put away by itself (`put_away.rs`).
//! - **Agents may propose, never set** (`configure.rs`): a schedule outlives the session and
//!   starts work unattended later, so an agent that read something hostile could plant one.
//!   Listing is done at once; adding and removing are only proposed, shown as they would be.
//! - **Every front end follows:** each change, made here or by a run, is published as
//!   [`AgentEvent::ConfigChanged`] of kind `schedule`, and another Swarmed hears of the rows
//!   changing (`elsewhere.rs`).

mod delivery;
mod times;

use std::sync::Weak;
use std::time::Duration;

use jiff::tz::TimeZone;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::account_usage::seconds_now;
use crate::agent::{AgentEvent, Effort, Supervision};
use crate::error::{Error, Result};
use crate::sessions::{SessionOptions, event_from_json};
use crate::store::{Store, Task};
use crate::{Core, lock, roles};
pub(crate) use times::MAX_HOURS;

/// The kind of configuration a change of the schedules is published as.
const KIND: &str = "schedule";

/// Why a schedule the user paused is paused.
const PAUSED_BY_YOU: &str = "Paused by you";

/// Why a schedule into a closed session is paused.
const SESSION_CLOSED: &str = "Its session is closed";

/// How a run missed while no Swarmed kept house went.
const MISSED: &str = "Missed: Swarmed was not running";

/// How a run skipped while the previous run of its schedule worked went.
const SKIPPED: &str = "Skipped: the previous run is still busy";

/// How often [`follow_schedules`] looks for a schedule that is due.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// How long the house waits after a run before the next: schedules due at the same minute
/// do not all start their agents at once.
const APART: Duration = Duration::from_secs(3);

/// A day of the week, as a schedule names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weekday {
    /// Monday.
    Mon,
    /// Tuesday.
    Tue,
    /// Wednesday.
    Wed,
    /// Thursday.
    Thu,
    /// Friday.
    Fri,
    /// Saturday.
    Sat,
    /// Sunday.
    Sun,
}

impl Weekday {
    /// The day `word` names, by its first three letters or in full, in any case: `mon`,
    /// `Monday`. `None` for anything else.
    #[must_use]
    pub fn named(word: &str) -> Option<Self> {
        let word = word.trim().to_ascii_lowercase();
        let days = [
            (Self::Mon, "monday"),
            (Self::Tue, "tuesday"),
            (Self::Wed, "wednesday"),
            (Self::Thu, "thursday"),
            (Self::Fri, "friday"),
            (Self::Sat, "saturday"),
            (Self::Sun, "sunday"),
        ];
        let named = |(_, full): &&(Self, &str)| word.len() >= 3 && full.starts_with(&word);
        days.iter().find(named).map(|(day, _)| *day)
    }

    /// Its short name: `Mon`.
    #[must_use]
    pub const fn short(self) -> &'static str {
        match self {
            Self::Mon => "Mon",
            Self::Tue => "Tue",
            Self::Wed => "Wed",
            Self::Thu => "Thu",
            Self::Fri => "Fri",
            Self::Sat => "Sat",
            Self::Sun => "Sun",
        }
    }

    /// Whether it is the day jiff calls `day`.
    fn is(self, day: jiff::civil::Weekday) -> bool {
        use jiff::civil::Weekday as Day;
        let same = match self {
            Self::Mon => Day::Monday,
            Self::Tue => Day::Tuesday,
            Self::Wed => Day::Wednesday,
            Self::Thu => Day::Thursday,
            Self::Fri => Day::Friday,
            Self::Sat => Day::Saturday,
            Self::Sun => Day::Sunday,
        };
        same == day
    }
}

/// When a schedule runs. Times of day are local, `HH:MM`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScheduleRule {
    /// Once, at a time.
    Once {
        /// When, in seconds since 1970.
        at: i64,
    },
    /// At `from`, then every `hours` after it, 1 to 168.
    Every {
        /// How many hours apart.
        hours: u32,
        /// The first time, in seconds since 1970.
        from: i64,
    },
    /// Every day at a time of day.
    Daily {
        /// The time of day, `HH:MM`, local.
        time: String,
    },
    /// On the days chosen, at a time of day.
    Weekdays {
        /// The days it runs on.
        days: Vec<Weekday>,
        /// The time of day, `HH:MM`, local.
        time: String,
    },
}

impl ScheduleRule {
    /// Whether it runs once, rather than again and again.
    #[must_use]
    pub const fn is_once(&self) -> bool {
        matches!(self, Self::Once { .. })
    }

    /// When it runs, in words, in the local time zone: "Daily at 09:00".
    #[must_use]
    pub fn said(&self) -> String {
        times::rule_said(self, &TimeZone::system())
    }
}

/// What a session a schedule starts runs with, as the window's new session takes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSetup {
    /// The id of the agent to run on; `None` is Claude Code.
    pub agent: Option<String>,
    /// The model; `None` leaves the agent's default.
    pub model: Option<String>,
    /// How much the agent may do without asking.
    pub supervision: Supervision,
    /// How hard the model thinks; `None` leaves the agent's default.
    pub effort: Option<Effort>,
    /// Whether the agent is asked for its fast mode, where it has one.
    #[serde(default)]
    pub fast: bool,
    /// The name of its role (`roles.rs`); `None` for no role.
    #[serde(default)]
    pub role: Option<String>,
}

impl SessionSetup {
    /// The options a session is made with from it, without a title.
    pub(crate) fn options(&self) -> SessionOptions {
        SessionOptions {
            agent: self.agent.clone(),
            title: None,
            model: self.model.clone(),
            supervision: self.supervision,
            effort: self.effort,
            fast: self.fast,
            role: self.role.clone(),
        }
    }
}

/// Where a schedule sends its prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScheduleTarget {
    /// Into an existing session, each time.
    Session {
        /// The session.
        session_id: i64,
    },
    /// Into a new session in a task, each time.
    NewSession {
        /// The task.
        task_id: i64,
        /// What the session runs with.
        start: SessionSetup,
    },
    /// Into a new task in a repository, with a session of its own. Only for a schedule that
    /// runs once.
    NewTask {
        /// The repository.
        project_id: i64,
        /// What its first session runs with.
        start: SessionSetup,
    },
}

/// A schedule as it is asked for: its prompt, when and where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewSchedule {
    /// What is sent.
    pub prompt: String,
    /// When.
    pub rule: ScheduleRule,
    /// Where.
    pub target: ScheduleTarget,
}

/// A schedule as it is kept, with how it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Schedule {
    /// The database id.
    pub id: i64,
    /// What is sent.
    pub prompt: String,
    /// When.
    pub rule: ScheduleRule,
    /// Where.
    pub target: ScheduleTarget,
    /// Where, in words: "Fix login (demo / one)", "A new session in demo / one".
    #[serde(rename = "where")]
    pub place: String,
    /// When it runs next, in seconds since 1970; `None` while it is paused, and for a one-off
    /// that went or was missed.
    pub next_at: Option<i64>,
    /// Why it is paused, in words ("Paused by you", "Its session is closed"); `None` while it
    /// runs.
    pub paused: Option<String>,
    /// When it last ran, in seconds since 1970.
    pub last_at: Option<i64>,
    /// How its last run went, in words: "Sent", "Queued behind a turn", "Started session 42",
    /// "Sent 2 h late", "Skipped: the previous run is still busy", "Failed: …".
    pub last: Option<String>,
    /// The session its last run went to or started.
    pub last_session: Option<i64>,
    /// How many runs it missed or skipped.
    pub missed: u32,
    /// When it was made, in seconds since 1970.
    pub created_at: i64,
}

/// Which run of a schedule sent a message, as it is recorded with the message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scheduled {
    /// The schedule, by its id.
    pub schedule: i64,
    /// When the run was due, or asked for with Run now, in seconds since 1970.
    pub due: i64,
    /// Whether it went late: a one-off sent more than ten minutes after its time.
    #[serde(default)]
    pub late: bool,
}

/// A schedule's row as this Swarmed reads it, with whether Run now was asked for.
#[derive(Debug, Clone)]
pub(crate) struct Kept {
    schedule: Schedule,
    /// When the user asked for it to run now, if they did and it has not run since.
    asked_at: Option<i64>,
}

/// What taking a due run off a schedule's row writes there.
#[derive(Debug, Clone, Copy)]
struct Taken<'a> {
    /// Its next time.
    next: Option<i64>,
    /// When it ran.
    at: i64,
    /// How the run went, if that is known already: missed or skipped.
    last: Option<&'a str>,
    /// How many runs it missed with this one.
    missed: u32,
}

const SCHEDULE_SELECT: &str = "SELECT id, prompt, rule, session_id, task_id, project_id, start, \
                               next_at, asked_at, paused, last_at, last, last_session, missed, \
                               created_at FROM schedules";

/// Where `target` goes as the columns hold it: the session, the task, the repository, and a
/// new session's setup as JSON.
type Columns = (Option<i64>, Option<i64>, Option<i64>, Option<String>);

fn columns_of(target: &ScheduleTarget) -> Result<Columns> {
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
fn target_of(columns: Columns) -> Option<ScheduleTarget> {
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
    let schedule = Schedule {
        id: row.get(0)?,
        prompt: row.get(1)?,
        rule,
        target,
        place: String::new(),
        next_at: row.get(7)?,
        paused: row.get(9)?,
        last_at: row.get(10)?,
        last: row.get(11)?,
        last_session: row.get(12)?,
        missed: u32::try_from(row.get::<_, i64>(13)?).unwrap_or(u32::MAX),
        created_at: row.get(14)?,
    };
    Ok(Some(Kept {
        schedule,
        asked_at: row.get(8)?,
    }))
}

impl Store {
    /// Every schedule this Swarmed can read, oldest first.
    fn schedules_kept(&self) -> Result<Vec<Kept>> {
        let sql = format!("{SCHEDULE_SELECT} ORDER BY id");
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map([], kept_from_row)?;
        let kept = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(kept.into_iter().flatten().collect())
    }

    /// Schedule `id`, if there is one this Swarmed can read.
    fn schedule_kept(&self, id: i64) -> Result<Option<Kept>> {
        let sql = format!("{SCHEDULE_SELECT} WHERE id = ?1");
        let row = self
            .conn
            .query_row(&sql, params![id], kept_from_row)
            .optional()?;
        Ok(row.flatten())
    }

    /// The schedule to run first at `now`: one the user asked to run now, or one running and
    /// due, the one asked for or due first first. One this Swarmed cannot read is passed over.
    fn schedule_first_due(&self, now: i64) -> Result<Option<Kept>> {
        let sql = format!(
            "{SCHEDULE_SELECT} WHERE asked_at IS NOT NULL OR (paused IS NULL AND next_at <= ?1) \
             ORDER BY COALESCE(asked_at, next_at), id"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map(params![now], kept_from_row)?;
        let mut readable = rows.filter_map(rusqlite::Result::transpose);
        Ok(readable.next().transpose()?)
    }

    /// Writes a new schedule, running from `next_at`, made at `now`; returns its id.
    fn schedule_insert(&self, new: &NewSchedule, next_at: Option<i64>, now: i64) -> Result<i64> {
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
    /// paused. Says whether it was there.
    fn schedule_update(&self, id: i64, new: &NewSchedule, next_at: Option<i64>) -> Result<bool> {
        let (session_id, task_id, project_id, start) = columns_of(&new.target)?;
        let changed = self.conn.execute(
            "UPDATE schedules SET prompt = ?2, rule = ?3, session_id = ?4, task_id = ?5, \
             project_id = ?6, start = ?7, \
             next_at = CASE WHEN paused IS NULL THEN ?8 ELSE NULL END WHERE id = ?1",
            params![
                id,
                new.prompt,
                serde_json::to_string(&new.rule)?,
                session_id,
                task_id,
                project_id,
                start,
                next_at
            ],
        )?;
        Ok(changed > 0)
    }

    /// Pauses schedule `id` for `paused`, or with `None` lets it run from `next_at`.
    fn schedule_set_paused(
        &self,
        id: i64,
        paused: Option<&str>,
        next_at: Option<i64>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE schedules SET paused = ?2, next_at = ?3 WHERE id = ?1",
            params![id, paused, next_at],
        )?;
        Ok(())
    }

    /// Pauses schedule `id` for `why` if it runs, and says whether it did: one paused already
    /// is left, so that the user is told once.
    fn schedule_pause_if_running(&self, id: i64, why: &str) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE schedules SET paused = ?2, next_at = NULL WHERE id = ?1 AND paused IS NULL",
            params![id, why],
        )?;
        Ok(changed > 0)
    }

    /// Notes that the user asked schedule `id` to run now, at `at`. Says whether it was there.
    fn schedule_ask(&self, id: i64, at: i64) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE schedules SET asked_at = ?2 WHERE id = ?1",
            params![id, at],
        )?;
        Ok(changed > 0)
    }

    /// Takes the run of schedule `id` that is due at `due` off its row, as `taken` says, if
    /// the row still says it is due then and the schedule runs; says whether it did. A run
    /// another Swarmed took, or an edit, pause or removal since the row was read, is left.
    fn schedule_take_if_due(&self, id: i64, due: i64, taken: &Taken<'_>) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE schedules SET next_at = ?3, last_at = ?4, last = COALESCE(?5, last), \
             missed = missed + ?6 WHERE id = ?1 AND next_at = ?2 AND paused IS NULL",
            params![id, due, taken.next, taken.at, taken.last, taken.missed],
        )?;
        Ok(changed > 0)
    }

    /// Takes the run the user asked for at `asked` off schedule `id`'s row, ran at `at`, if it
    /// is still asked for; says whether it did. A one-off is done with then.
    fn schedule_take_asked(&self, id: i64, asked: i64, at: i64, once: bool) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE schedules SET asked_at = NULL, last_at = ?3, \
             next_at = CASE WHEN ?4 THEN NULL ELSE next_at END \
             WHERE id = ?1 AND asked_at = ?2",
            params![id, asked, at, once],
        )?;
        Ok(changed > 0)
    }

    /// Writes how schedule `id`'s run went, and the session it went to or started.
    fn schedule_ran(&self, id: i64, last: &str, session: Option<i64>) -> Result<()> {
        self.conn.execute(
            "UPDATE schedules SET last = ?2, last_session = COALESCE(?3, last_session) \
             WHERE id = ?1",
            params![id, last, session],
        )?;
        Ok(())
    }

    /// Deletes schedule `id`; says whether it was there.
    fn schedule_delete(&self, id: i64) -> Result<bool> {
        let changed = self
            .conn
            .execute("DELETE FROM schedules WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    /// Deletes the schedules into task `task` and into its sessions; says how many there were.
    fn schedules_delete_into_task(&self, task: i64) -> Result<usize> {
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
    fn latest_message_scheduled(&self, session: i64) -> Result<Option<Scheduled>> {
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

/// Refuses a rule that cannot run, or a one-off whose time is not later than `now`.
fn rule_checked(rule: &ScheduleRule, now: i64) -> Result<()> {
    match rule {
        ScheduleRule::Once { at } if *at <= now => Err(Error::SchedulePast),
        ScheduleRule::Every { hours, .. } if !(1..=MAX_HOURS).contains(hours) => {
            Err(Error::ScheduleInvalid(format!(
                "a schedule runs every 1 to {MAX_HOURS} hours, not {hours}: pick a number in \
                 between"
            )))
        }
        ScheduleRule::Daily { time } | ScheduleRule::Weekdays { time, .. }
            if times::time_of_day(time).is_none() =>
        {
            Err(Error::ScheduleInvalid(format!(
                "`{time}` is not a time of day: write it as HH:MM, such as 09:00"
            )))
        }
        ScheduleRule::Weekdays { days, .. } if days.is_empty() => Err(Error::ScheduleInvalid(
            "a schedule on weekdays runs on at least one: pick the days".to_string(),
        )),
        _ => Ok(()),
    }
}

/// The time `text` names, in seconds since 1970: RFC 3339, or a local date and time.
pub(crate) fn time_named(text: &str) -> Option<i64> {
    times::time_named(text, &TimeZone::system())
}

/// `at`, in seconds since 1970, as the local clock shows it: day, date and time.
pub(crate) fn local_said(at: i64) -> String {
    times::local(at, &TimeZone::system())
}

/// When `rule` runs first from `now` on, this second included.
fn first_from(rule: &ScheduleRule, now: i64) -> Option<i64> {
    times::next_after(rule, now - 1, &TimeZone::system())
}

impl Core {
    /// Every schedule, oldest first, with where each goes in words.
    pub fn schedules(&self) -> Result<Vec<Schedule>> {
        let kept = self.store().schedules_kept()?;
        Ok(kept
            .into_iter()
            .map(|kept| self.placed(kept.schedule))
            .collect())
    }

    /// Schedule `id`, with where it goes in words.
    pub fn schedule(&self, id: i64) -> Result<Schedule> {
        let kept = self.store().schedule_kept(id)?;
        let kept = kept.ok_or(Error::ScheduleNotFound(id))?;
        Ok(self.placed(kept.schedule))
    }

    /// Keeps a new schedule, running from now, and returns every schedule. Refused for an
    /// empty prompt ([`Error::EmptyMessage`]), a one-off whose time has passed
    /// ([`Error::SchedulePast`]), a repeating one into a new task
    /// ([`Error::ScheduleRepeatsNewTask`]), a time, hours or weekdays that cannot be used
    /// ([`Error::ScheduleInvalid`]), and a place that is not there or a closed session.
    pub fn schedule_add(&self, new: &NewSchedule) -> Result<Vec<Schedule>> {
        self.schedule_checked(new)?;
        let now = seconds_now();
        self.store()
            .schedule_insert(new, first_from(&new.rule, now), now)?;
        self.schedules_changed();
        self.schedules()
    }

    /// Gives schedule `id` a new prompt, time and place, refused as [`Core::schedule_add`]
    /// refuses them, and returns every schedule. It runs from now; a paused one stays paused.
    pub fn schedule_edit(&self, id: i64, new: &NewSchedule) -> Result<Vec<Schedule>> {
        self.schedule(id)?;
        self.schedule_checked(new)?;
        let next = first_from(&new.rule, seconds_now());
        if !self.store().schedule_update(id, new, next)? {
            return Err(Error::ScheduleNotFound(id));
        }
        self.schedules_changed();
        self.schedules()
    }

    /// Pauses schedule `id`, or with `paused` false lets it run again from now, and returns
    /// every schedule. Resuming is refused for a one-off whose time has passed
    /// ([`Error::SchedulePast`]) and for a place that is gone or a closed session.
    pub fn schedule_pause(&self, id: i64, paused: bool) -> Result<Vec<Schedule>> {
        let schedule = self.schedule(id)?;
        if paused {
            self.store()
                .schedule_set_paused(id, Some(PAUSED_BY_YOU), None)?;
        } else {
            self.schedule_resume(&schedule)?;
        }
        self.schedules_changed();
        self.schedules()
    }

    /// Lets `schedule` run again from now, as [`Core::schedule_pause`] does.
    fn schedule_resume(&self, schedule: &Schedule) -> Result<()> {
        self.target_checked(&schedule.target)?;
        let next = first_from(&schedule.rule, seconds_now());
        let next = next.ok_or(Error::SchedulePast)?;
        self.store()
            .schedule_set_paused(schedule.id, None, Some(next))
    }

    /// Asks for schedule `id` to run now, paused or not, and even while its last run works.
    /// The Swarmed that keeps house sends it within seconds: the app, never the command line,
    /// which leaves it to the app. A one-off is done with once it went.
    pub fn schedule_run_now(&self, id: i64) -> Result<()> {
        if !self.store().schedule_ask(id, seconds_now())? {
            return Err(Error::ScheduleNotFound(id));
        }
        self.schedules_changed();
        Ok(())
    }

    /// Deletes schedule `id` and returns every schedule left.
    pub fn schedule_remove(&self, id: i64) -> Result<Vec<Schedule>> {
        if !self.store().schedule_delete(id)? {
            return Err(Error::ScheduleNotFound(id));
        }
        self.schedules_changed();
        self.schedules()
    }

    /// Deletes the schedules into a removed task and into its sessions: removal only archives
    /// the task, which no key follows.
    pub(crate) fn schedules_forgotten(&self, task: i64) -> Result<()> {
        if self.store().schedules_delete_into_task(task)? > 0 {
            self.schedules_changed();
        }
        Ok(())
    }

    /// Runs the schedule that is due first, or that the user asked to run now, if this is the
    /// Swarmed that keeps house, and says which. Must be called from within a tokio runtime.
    pub async fn schedules_due(self: &std::sync::Arc<Self>) -> Result<Option<i64>> {
        if lock(&self.house).is_none() {
            return Ok(None);
        }
        let now = seconds_now();
        let due = self.store().schedule_first_due(now)?;
        let Some(kept) = due else {
            return Ok(None);
        };
        let id = kept.schedule.id;
        self.run_schedule(kept, now).await?;
        Ok(Some(id))
    }

    /// Tells every front end that the schedules are no longer what they read.
    pub(crate) fn schedules_changed(&self) {
        let kind = KIND.to_string();
        self.live.publish_apart(AgentEvent::ConfigChanged { kind });
    }

    /// Refuses what [`Core::schedule_add`] refuses.
    pub(crate) fn schedule_checked(&self, new: &NewSchedule) -> Result<()> {
        if new.prompt.trim().is_empty() {
            return Err(Error::EmptyMessage);
        }
        rule_checked(&new.rule, seconds_now())?;
        let repeats = !new.rule.is_once();
        if repeats && matches!(new.target, ScheduleTarget::NewTask { .. }) {
            return Err(Error::ScheduleRepeatsNewTask);
        }
        self.target_checked(&new.target)
    }

    /// Refuses a place that is not there: a session that is gone, closed or of a removed task,
    /// a removed task, a repository that is gone or the chats', an agent or role there is not.
    fn target_checked(&self, target: &ScheduleTarget) -> Result<()> {
        match target {
            ScheduleTarget::Session { session_id } => self.open_session_checked(*session_id),
            ScheduleTarget::NewSession { task_id, start } => {
                self.live_task(*task_id)?;
                self.setup_checked(start)
            }
            ScheduleTarget::NewTask { project_id, start } => {
                self.repository_checked(*project_id)?;
                self.setup_checked(start)
            }
        }
    }

    /// Refuses a session that is gone, closed or of a removed task.
    fn open_session_checked(&self, id: i64) -> Result<()> {
        let session = self.session(id)?;
        if self.store().session_is_closed(id)? {
            return Err(Error::SessionClosed(id));
        }
        self.live_task(session.task_id).map(drop)
    }

    /// Refuses a repository that is gone, and the chats', which has none.
    fn repository_checked(&self, id: i64) -> Result<()> {
        let project = self.store().project_by_id(id)?;
        let project = project.ok_or_else(|| Error::ScheduleNowhere(format!("repository {id}")))?;
        if project.chats {
            return Err(Error::ScheduleInvalid(
                "a new task goes into a repository, and the chats have none: send it into a \
                 chat's session instead"
                    .to_string(),
            ));
        }
        Ok(())
    }

    /// Refuses an agent or a role there is not.
    fn setup_checked(&self, start: &SessionSetup) -> Result<()> {
        if let Some(agent) = &start.agent {
            self.agents_now().backend(agent)?;
        }
        if let Some(role) = &start.role {
            roles::known(role)?;
        }
        Ok(())
    }

    /// Task `id`, unless it is gone or removed.
    pub(crate) fn live_task(&self, id: i64) -> Result<Task> {
        let task = self.store().task_by_id(id)?.filter(|task| !task.archived);
        task.ok_or_else(|| Error::ScheduleNowhere(format!("task {id}")))
    }

    /// `schedule` with where it goes in words.
    fn placed(&self, schedule: Schedule) -> Schedule {
        Schedule {
            place: self.target_said(&schedule.target),
            ..schedule
        }
    }

    /// Where `target` goes, in words: "Fix login (demo / one)", "A new session in demo / one",
    /// "A new task in demo"; "Nowhere" for a place that is gone.
    pub(crate) fn target_said(&self, target: &ScheduleTarget) -> String {
        let said = match target {
            ScheduleTarget::Session { session_id } => self.session_said(*session_id),
            ScheduleTarget::NewSession { task_id, .. } => self
                .live_task(*task_id)
                .ok()
                .and_then(|task| self.task_place(&task))
                .map(|place| format!("A new session in {place}")),
            ScheduleTarget::NewTask { project_id, .. } => {
                let project = self.store().project_by_id(*project_id).ok().flatten();
                project.map(|project| format!("A new task in {}", project.name))
            }
        };
        said.unwrap_or_else(|| "Nowhere".to_string())
    }

    /// Session `id` by its title, or its number, and where it is.
    fn session_said(&self, id: i64) -> Option<String> {
        let session = self.session(id).ok()?;
        let task = self.store().task_by_id(session.task_id).ok()??;
        let place = self.task_place(&task)?;
        let title = if session.title.is_empty() {
            format!("Session {id}")
        } else {
            session.title
        };
        Some(format!("{title} ({place})"))
    }

    /// Where `task` is, as the sidebar shows it: `repository / task`, or a chat's name.
    fn task_place(&self, task: &Task) -> Option<String> {
        let project = self.store().project_by_id(task.project_id).ok()??;
        Some(if project.chats {
            task.name.clone()
        } else {
            format!("{} / {}", project.name, task.name)
        })
    }
}

/// Runs schedules as they come due, for a front end that stays.
///
/// It calls [`Core::schedules_due`] every two seconds, which does nothing unless this is the
/// Swarmed that keeps house, and pauses a few seconds after each run, so that schedules due at
/// the same minute start one by one. It holds the core only while it looks and runs, and ends
/// once nobody else holds it.
pub async fn follow_schedules(core: Weak<Core>) {
    let mut looks = tokio::time::interval(LOOK_EVERY);
    looks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        looks.tick().await;
        let Some(core) = core.upgrade() else {
            return;
        };
        // A look that failed is made again next time; a run that failed says so on its row.
        let ran = core.schedules_due().await;
        drop(core);
        if !matches!(ran, Ok(None)) {
            tokio::time::sleep(APART).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_schedule_reads_and_writes_as_the_window_sends_it() {
        let json = serde_json::json!({
            "prompt": "Run the flaky tests",
            "rule": { "kind": "weekdays", "days": ["mon", "wed"], "time": "09:00" },
            "target": {
                "kind": "new_session",
                "task_id": 4,
                "start": { "agent": null, "model": null, "supervision": "auto", "effort": null }
            }
        });
        let new: NewSchedule = serde_json::from_value(json.clone()).expect("reads");
        assert_eq!(
            new.rule,
            ScheduleRule::Weekdays {
                days: vec![Weekday::Mon, Weekday::Wed],
                time: "09:00".to_string()
            }
        );
        let ScheduleTarget::NewSession { task_id, start } = &new.target else {
            panic!("a new session: {new:?}");
        };
        assert_eq!(
            (*task_id, start.fast, start.role.as_deref()),
            (4, false, None)
        );
        let written = serde_json::to_value(&new).expect("writes");
        assert_eq!(written["target"]["kind"], "new_session");
        assert_eq!(written["rule"], json["rule"]);
        let once: ScheduleRule =
            serde_json::from_value(serde_json::json!({ "kind": "once", "at": 5 })).expect("reads");
        assert_eq!(once, ScheduleRule::Once { at: 5 });
    }

    #[test]
    fn a_day_is_named_by_its_first_letters_or_in_full() {
        assert_eq!(Weekday::named("mon"), Some(Weekday::Mon));
        assert_eq!(Weekday::named(" Thursday "), Some(Weekday::Thu));
        assert_eq!(Weekday::named("SAT"), Some(Weekday::Sat));
        assert_eq!(Weekday::named("tu"), None);
        assert_eq!(Weekday::named("someday"), None);
    }

    #[test]
    fn a_rule_that_cannot_run_is_refused() {
        let now = 10_000;
        assert!(matches!(
            rule_checked(&ScheduleRule::Once { at: now }, now),
            Err(Error::SchedulePast)
        ));
        assert!(rule_checked(&ScheduleRule::Once { at: now + 1 }, now).is_ok());
        for hours in [0, MAX_HOURS + 1] {
            let rule = ScheduleRule::Every { hours, from: now };
            assert!(matches!(
                rule_checked(&rule, now),
                Err(Error::ScheduleInvalid(_))
            ));
        }
        let rule = ScheduleRule::Daily {
            time: "25:00".to_string(),
        };
        assert!(matches!(
            rule_checked(&rule, now),
            Err(Error::ScheduleInvalid(_))
        ));
        let rule = ScheduleRule::Weekdays {
            days: vec![],
            time: "09:00".to_string(),
        };
        assert!(matches!(
            rule_checked(&rule, now),
            Err(Error::ScheduleInvalid(_))
        ));
    }
}
