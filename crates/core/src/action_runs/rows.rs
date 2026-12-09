//! What the store keeps of the actions run in the background: one row per action and session,
//! the latest run of it (`action_runs.rs`).

use rusqlite::{OptionalExtension, Row, params};

use super::{ActionRun, KIND, ended_state};
use crate::account_usage::seconds_now;
use crate::actions::Action;
use crate::agent::BackgroundState;
use crate::background::BackgroundTask;
use crate::error::{Error, Result};
use crate::store::Store;

/// A run as its row keeps it.
#[derive(Debug, Clone)]
pub(super) struct Kept {
    pub(super) id: i64,
    pub(super) session_id: i64,
    session_title: String,
    name: String,
    icon: String,
    pub(super) pid: Option<u32>,
    pub(super) pid_started: Option<String>,
    pub(super) ended: bool,
    code: Option<i32>,
    stopped: bool,
}

/// Every reading of a run, with its session's title.
const RUN_SELECT: &str = "SELECT r.id, r.session_id, s.title, r.name, r.icon, r.pid, \
                          r.pid_started, r.ended_at IS NOT NULL, r.code, r.stopped \
                          FROM action_runs r JOIN sessions s ON s.id = r.session_id";

fn kept_from_row(row: &Row<'_>) -> rusqlite::Result<Kept> {
    Ok(Kept {
        id: row.get(0)?,
        session_id: row.get(1)?,
        session_title: row.get(2)?,
        name: row.get(3)?,
        icon: row.get(4)?,
        pid: row.get(5)?,
        pid_started: row.get(6)?,
        ended: row.get(7)?,
        code: row.get(8)?,
        stopped: row.get(9)?,
    })
}

impl Kept {
    fn state(&self) -> BackgroundState {
        if self.ended {
            ended_state(self.stopped, self.code)
        } else {
            BackgroundState::Running
        }
    }

    pub(super) fn run(&self) -> ActionRun {
        ActionRun {
            id: self.id,
            state: self.state(),
            code: self.code,
        }
    }

    /// The run as the task's background work lists it. `held` says whether this process holds
    /// it, and so what it printed and the way to stop it.
    pub(super) fn listed(self, held: bool) -> BackgroundTask {
        let state = self.state();
        let summary = (state == BackgroundState::Failed).then(|| match self.code {
            Some(code) => format!("ended with code {code}"),
            None => "ended by a signal".to_string(),
        });
        let description = format!("{} {}", self.icon, self.name).trim().to_string();
        BackgroundTask {
            session_id: self.session_id,
            session_title: self.session_title,
            task_id: format!("{KIND}-{}", self.id),
            description,
            kind: KIND.to_string(),
            state,
            summary,
            tool_use_id: None,
            output: held,
            stoppable: held && state == BackgroundState::Running,
            run: Some(self.id),
        }
    }
}

impl Store {
    /// Starts keeping a run of `action` in session `session`, in place of the one before it,
    /// which has ended: refused while that one runs. `claim` takes what says this process holds
    /// the new run, before any other can see it. Returns the new run's number, the one it took
    /// the place of, and what `claim` took.
    pub(super) fn action_run_begin<T>(
        &self,
        session: i64,
        action: &Action,
        claim: impl FnOnce(i64) -> Result<T>,
    ) -> Result<(i64, Option<i64>, T)> {
        let running = || Error::ActionRunning(action.name.clone());
        let going = self.conn.query_row(
            "SELECT id, ended_at IS NULL FROM action_runs WHERE session_id = ?1 AND name = ?2",
            params![session, action.name],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, bool>(1)?)),
        );
        let before = match going.optional()? {
            Some((_, true)) => return Err(running()),
            Some((before, false)) => Some(before),
            None => None,
        };
        let transaction = self.conn.unchecked_transaction()?;
        transaction.execute(
            "DELETE FROM action_runs WHERE session_id = ?1 AND name = ?2 AND ended_at IS NOT NULL",
            params![session, action.name],
        )?;
        let added = transaction.execute(
            "INSERT INTO action_runs (session_id, name, icon, started_at) VALUES (?1, ?2, ?3, ?4)",
            params![session, action.name, action.icon, seconds_now()],
        );
        // Another Swarmed started it at the same moment: one run of each at a time.
        match added {
            Err(rusqlite::Error::SqliteFailure(failure, _))
                if failure.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                return Err(running());
            }
            added => added?,
        };
        let id = transaction.last_insert_rowid();
        let claimed = claim(id)?;
        transaction.commit()?;
        Ok((id, before, claimed))
    }

    /// Notes the process that leads run `id`, and when it started.
    pub(super) fn action_run_started(
        &self,
        id: i64,
        pid: u32,
        started: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE action_runs SET pid = ?2, pid_started = ?3 WHERE id = ?1",
            params![id, pid, started],
        )?;
        Ok(())
    }

    /// Forgets run `id`, which never started.
    pub(super) fn action_run_forget(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM action_runs WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Records that run `id` ended, unless that is recorded already. Says whether it was
    /// recorded now: not for a run whose session is gone, nor twice.
    pub(super) fn action_run_ended(
        &self,
        id: i64,
        code: Option<i32>,
        stopped: bool,
    ) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE action_runs SET ended_at = ?2, code = ?3, stopped = ?4
             WHERE id = ?1 AND ended_at IS NULL",
            params![id, seconds_now(), code, stopped],
        )?;
        Ok(changed > 0)
    }

    /// How many runs of session `session` have not ended.
    pub(crate) fn action_runs_going(&self, session: i64) -> Result<u32> {
        let going: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM action_runs WHERE session_id = ?1 AND ended_at IS NULL",
            params![session],
            |row| row.get(0),
        )?;
        Ok(u32::try_from(going).unwrap_or(u32::MAX))
    }

    /// Whether a run in a session of task `task` has not ended.
    pub(crate) fn action_running_in_task(&self, task: i64) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM action_runs r JOIN sessions s ON s.id = r.session_id
                            WHERE s.task_id = ?1 AND r.ended_at IS NULL)",
            params![task],
            |row| row.get(0),
        )?)
    }

    /// Whether session `session` is open, in a task that is not removed: where a run goes on.
    pub(super) fn session_lives(&self, session: i64) -> Result<bool> {
        let lives = self.conn.query_row(
            "SELECT s.closed_at IS NULL AND t.archived_at IS NULL
             FROM sessions s JOIN tasks t ON t.id = s.task_id WHERE s.id = ?1",
            params![session],
            |row| row.get::<_, bool>(0),
        );
        Ok(lives.optional()?.unwrap_or(false))
    }

    pub(super) fn action_run(&self, id: i64) -> Result<Option<Kept>> {
        let sql = format!("{RUN_SELECT} WHERE r.id = ?1");
        Ok(self
            .conn
            .query_row(&sql, params![id], kept_from_row)
            .optional()?)
    }

    /// The runs of the task's open sessions, oldest first.
    pub(super) fn action_runs_of_task(&self, task: i64) -> Result<Vec<Kept>> {
        let sql =
            format!("{RUN_SELECT} WHERE s.task_id = ?1 AND s.closed_at IS NULL ORDER BY r.id");
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map(params![task], kept_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every run that has not ended, by whichever Swarmed started it.
    pub(super) fn action_runs_unended(&self) -> Result<Vec<Kept>> {
        let sql = format!("{RUN_SELECT} WHERE r.ended_at IS NULL ORDER BY r.id");
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map([], kept_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
