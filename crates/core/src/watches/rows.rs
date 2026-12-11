//! A watch's row: how it is read and written, the take that keeps an item from starting
//! twice, and what it started.
//!
//! A look moves what the watch saw last (`seen`, `seen_id`: a [`Mark`]) on by one statement
//! that changes the row only if it still says what was read: what it saw, what it looks for
//! (its text as stored, never written again, so that a field a newer Swarmed added does not
//! keep it from matching), its repository, and that it looks at all ([`Store::watch_take`]).
//! Two Swarmeds, or a pause, an edit or a removal that came first, leave nothing to take; the
//! look that lost still moves the pace on ([`Store::watch_look_lost`]), so it does not ask
//! `gh` again at once. The take returns the prompt, place and limit as the row holds them at
//! that moment, and that is what is sent, as a schedule's take does (`schedules/rows.rs`).
//!
//! What a watch started is kept with whether it counts toward its limit for the hour: an item
//! refused for the repository's stacks, or a note that more appeared than one look reads,
//! started nothing and does not.
//!
//! Why it is paused, and how each run went, are written as words and as kinds together, and
//! the kinds read as `schedules/kinds.rs` says: from the words where an older Swarmed left
//! none, or left one the words contradict.

use rusqlite::{OptionalExtension, Row, params};

use super::items::Mark;
use super::{NewWatch, Watch, WatchFor, WatchRun, WatchedKind};
use crate::error::Result;
use crate::schedules::{Pause, columns_of, kind_read, target_of};
use crate::store::Store;
use crate::{PausedKind, RunKind, ScheduleTarget, TargetParts};

/// A watch's row as this Swarmed reads it, with what only its looks need.
#[derive(Debug, Clone)]
pub(super) struct Kept {
    pub(super) watch: Watch,
    /// What it looks for, as the row holds it: what a take compares.
    pub(super) looks_for_raw: String,
    /// What it saw last; `None` until its first look takes stock.
    pub(super) seen: Option<Mark>,
    /// How many looks in a row `gh` failed.
    pub(super) failing: u32,
}

/// What a look writes on a watch's row as it takes what it saw.
#[derive(Debug, Clone, Copy)]
pub(super) struct Taking<'a> {
    /// The repository it looks at, as it was read.
    pub(super) project_id: i64,
    /// What the watch saw last, as it was read.
    pub(super) seen: Option<Mark>,
    /// What it looks for, as the row held it when it was read.
    pub(super) looks_for: &'a str,
    /// What it saw last now.
    pub(super) now_seen: Mark,
    /// When it looked.
    pub(super) at: i64,
    /// How the look went, in words, before anything is started.
    pub(super) look: &'a str,
}

/// What a take returns: what is sent, where, and how many an hour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Taken {
    pub(super) prompt: String,
    pub(super) target: ScheduleTarget,
    pub(super) per_hour: u32,
}

const WATCH_SELECT: &str = "SELECT id, project_id, looks_for, prompt, session_id, task_id, \
                            new_task, start, per_hour, paused, seen, looked_at, look, failing, \
                            created_at, seen_id, paused_kind FROM watches";

/// What a take returns of the row it took.
const TOOK: &str = "RETURNING prompt, session_id, task_id, new_task, project_id, start, per_hour";

/// Where a watch's prompt goes as the columns hold it: the session, the task, whether a new
/// task, and a new session's setup as JSON.
type Columns = (Option<i64>, Option<i64>, bool, Option<String>);

fn columns(target: &ScheduleTarget) -> Result<Columns> {
    let (session, task, project, start) = columns_of(target)?;
    Ok((session, task, project.is_some(), start))
}

/// The target the columns hold in repository `project`, or `None` for one this Swarmed
/// cannot read: a newer one's.
fn target(project: i64, (session, task, new_task, start): Columns) -> Option<ScheduleTarget> {
    target_of((session, task, new_task.then_some(project), start))
}

fn count(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// The watch a row holds, or `None` for one this Swarmed cannot read: what it looks for or
/// where it goes as a newer Swarmed wrote it. It costs only itself: left out of lists, and
/// never looked at here.
fn kept_from_row(row: &Row<'_>) -> rusqlite::Result<Option<Kept>> {
    let project_id: i64 = row.get(1)?;
    let looks_for_raw: String = row.get(2)?;
    let looks_for = serde_json::from_str::<WatchFor>(&looks_for_raw).ok();
    let columns = (row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?);
    let (Some(looks_for), Some(target)) = (looks_for, target(project_id, columns)) else {
        return Ok(None);
    };
    let paused: Option<String> = row.get(9)?;
    let paused_kind: Option<String> = row.get(16)?;
    let paused_kind = paused.as_deref().map(|words| {
        let kept = paused_kind.as_deref();
        kind_read(kept, words, PausedKind::named, PausedKind::of_words)
    });
    let watch = Watch {
        id: row.get(0)?,
        project_id,
        project: String::new(),
        looks_for,
        prompt: row.get(3)?,
        target,
        place: String::new(),
        target_parts: TargetParts::default(),
        per_hour: count(row.get(8)?),
        paused,
        paused_kind,
        looked_at: row.get(11)?,
        look: row.get(12)?,
        started: Vec::new(),
        created_at: row.get(14)?,
    };
    let seen: Option<i64> = row.get(10)?;
    let seen_id: Option<i64> = row.get(15)?;
    Ok(Some(Kept {
        watch,
        looks_for_raw,
        seen: seen.map(|seen| (seen, seen_id.unwrap_or(seen))),
        failing: count(row.get(13)?),
    }))
}

/// What a take returned ([`TOOK`]), or `None` for a place this Swarmed cannot read.
fn taken_from_row(row: &Row<'_>) -> rusqlite::Result<Option<Taken>> {
    let project: i64 = row.get(4)?;
    let columns = (row.get(1)?, row.get(2)?, row.get(3)?, row.get(5)?);
    Ok(target(project, columns).map(|target| Taken {
        prompt: row.get(0).unwrap_or_default(),
        target,
        per_hour: row.get::<_, i64>(6).map_or(1, count),
    }))
}

fn run_from_row(row: &Row<'_>) -> rusqlite::Result<WatchRun> {
    let went: String = row.get(5)?;
    let went_kind: Option<String> = row.get(8)?;
    let went_kind = kind_read(
        went_kind.as_deref(),
        &went,
        RunKind::named,
        RunKind::of_words,
    );
    Ok(WatchRun {
        at: row.get(0)?,
        kind: WatchedKind::named(&row.get::<_, String>(1)?),
        number: u64::try_from(row.get::<_, i64>(2)?).unwrap_or_default(),
        title: row.get(3)?,
        url: row.get(4)?,
        went,
        went_kind,
        session_id: row.get(6)?,
        task_id: row.get(7)?,
    })
}

/// How many of a watch's runs are kept: enough for the most an hour may start.
const RUNS_KEPT: i64 = 25;

impl Store {
    /// Every watch this Swarmed can read, oldest first.
    pub(super) fn watches_kept(&self) -> Result<Vec<Watch>> {
        Ok(self
            .watches_read()?
            .into_iter()
            .map(|kept| kept.watch)
            .collect())
    }

    /// Every watch this Swarmed can read, with what its looks need, oldest first.
    pub(super) fn watches_read(&self) -> Result<Vec<Kept>> {
        let sql = format!("{WATCH_SELECT} ORDER BY id");
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map([], kept_from_row)?;
        let kept = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(kept.into_iter().flatten().collect())
    }

    /// Watch `id`, if there is one this Swarmed can read.
    pub(super) fn watch_kept(&self, id: i64) -> Result<Option<Watch>> {
        let sql = format!("{WATCH_SELECT} WHERE id = ?1");
        let row = self
            .conn
            .query_row(&sql, params![id], kept_from_row)
            .optional()?;
        Ok(row.flatten().map(|kept| kept.watch))
    }

    /// Writes a new watch, made at `now`, whose first look takes stock; returns its id.
    pub(super) fn watch_insert(&self, new: &NewWatch, now: i64) -> Result<i64> {
        let (session_id, task_id, new_task, start) = columns(&new.target)?;
        self.conn.execute(
            "INSERT INTO watches (project_id, looks_for, prompt, session_id, task_id, new_task, \
             start, per_hour, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                new.project_id,
                serde_json::to_string(&new.looks_for)?,
                new.prompt,
                session_id,
                task_id,
                new_task,
                start,
                new.per_hour,
                now
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Gives watch `id` what `new` says; with `restock`, its next look takes stock again, and
    /// with `unpause`, a pause is taken off too, which takes stock again as well. Says whether
    /// it was there.
    pub(super) fn watch_update(
        &self,
        id: i64,
        new: &NewWatch,
        restock: bool,
        unpause: bool,
    ) -> Result<bool> {
        let (session_id, task_id, new_task, start) = columns(&new.target)?;
        // Every expression reads the row as it was.
        let changed = self.conn.execute(
            "UPDATE watches SET project_id = ?2, looks_for = ?3, prompt = ?4, session_id = ?5, \
             task_id = ?6, new_task = ?7, start = ?8, per_hour = ?9, \
             seen = CASE WHEN ?10 OR ?11 THEN NULL ELSE seen END, \
             seen_id = CASE WHEN ?10 OR ?11 THEN NULL ELSE seen_id END, \
             looked_at = CASE WHEN ?10 OR ?11 THEN NULL ELSE looked_at END, \
             failing = CASE WHEN ?10 OR ?11 THEN 0 ELSE failing END, \
             paused = CASE WHEN ?11 THEN NULL ELSE paused END, \
             paused_kind = CASE WHEN ?11 THEN NULL ELSE paused_kind END WHERE id = ?1",
            params![
                id,
                new.project_id,
                serde_json::to_string(&new.looks_for)?,
                new.prompt,
                session_id,
                task_id,
                new_task,
                start,
                new.per_hour,
                restock,
                unpause
            ],
        )?;
        Ok(changed > 0)
    }

    /// Pauses watch `id` as `paused` says, or with `None` lets it look again, soon, taking
    /// stock first.
    pub(super) fn watch_set_paused(&self, id: i64, paused: Option<&Pause>) -> Result<()> {
        let why = paused.map(|pause| pause.why.as_str());
        let kind = paused.map(|pause| pause.kind.name());
        self.conn.execute(
            "UPDATE watches SET paused = ?2, paused_kind = ?3, \
             seen = CASE WHEN ?2 IS NULL THEN NULL ELSE seen END, \
             seen_id = CASE WHEN ?2 IS NULL THEN NULL ELSE seen_id END, \
             looked_at = CASE WHEN ?2 IS NULL THEN NULL ELSE looked_at END, \
             failing = CASE WHEN ?2 IS NULL THEN 0 ELSE failing END WHERE id = ?1",
            params![id, why, kind],
        )?;
        Ok(())
    }

    /// Pauses watch `id` as `pause` says if it looks, and says whether it did: one paused
    /// already is left, so that the user is told once.
    pub(super) fn watch_pause_if_running(&self, id: i64, pause: &Pause) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE watches SET paused = ?2, paused_kind = ?3 WHERE id = ?1 AND paused IS NULL",
            params![id, pause.why, pause.kind.name()],
        )?;
        Ok(changed > 0)
    }

    /// Notes that a look of watch `id` at `at` could not ask GitHub, as `look` says: its next
    /// look waits longer.
    pub(super) fn watch_look_failed(&self, id: i64, at: i64, look: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE watches SET looked_at = ?2, look = ?3, failing = failing + 1 WHERE id = ?1",
            params![id, at, look],
        )?;
        Ok(())
    }

    /// Takes what a look of watch `id` saw, as `taking` says, if the row still says what was
    /// read and the watch looks; returns what is sent, as the row holds it then.
    pub(super) fn watch_take(&self, id: i64, taking: &Taking<'_>) -> Result<Option<Taken>> {
        let sql = format!(
            "UPDATE watches SET seen = ?6, seen_id = ?7, looked_at = ?8, look = ?9, failing = 0 \
             WHERE id = ?1 AND project_id = ?2 AND seen IS ?3 AND seen_id IS ?4 \
             AND looks_for = ?5 AND paused IS NULL {TOOK}"
        );
        let (seen, seen_id) = taking.seen.unzip();
        let values = params![
            id,
            taking.project_id,
            seen,
            seen_id,
            taking.looks_for,
            taking.now_seen.0,
            taking.now_seen.1,
            taking.at,
            taking.look
        ];
        let taken = self
            .conn
            .query_row(&sql, values, taken_from_row)
            .optional()?;
        Ok(taken.flatten())
    }

    /// Moves watch `id`'s pace on to a look at `at` that took nothing, another having come
    /// first, if its last look is still the one read (`read`): one an edit or a resume reset,
    /// to look again soon, is left so.
    pub(super) fn watch_look_lost(&self, id: i64, read: Option<i64>, at: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE watches SET looked_at = ?3 WHERE id = ?1 AND looked_at IS ?2",
            params![id, read, at],
        )?;
        Ok(())
    }

    /// Writes how watch `id`'s last look went, once what it saw was started.
    pub(super) fn watch_looked(&self, id: i64, look: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE watches SET look = ?2 WHERE id = ?1",
            params![id, look],
        )?;
        Ok(())
    }

    /// Keeps a run watch `id` started or tried to, and lets the oldest go past what is kept;
    /// with `counted`, it counts toward the watch's limit for the hour.
    pub(super) fn watch_ran(&self, id: i64, run: &WatchRun, counted: bool) -> Result<()> {
        self.conn.execute(
            "INSERT INTO watch_runs (watch_id, at, kind, number, title, url, went, session_id, \
             task_id, counted, went_kind) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                id,
                run.at,
                run.kind.name(),
                i64::try_from(run.number).unwrap_or(i64::MAX),
                run.title,
                run.url,
                run.went,
                run.session_id,
                run.task_id,
                counted,
                run.went_kind.name()
            ],
        )?;
        self.conn.execute(
            "DELETE FROM watch_runs WHERE watch_id = ?1 AND id NOT IN \
             (SELECT id FROM watch_runs WHERE watch_id = ?1 ORDER BY id DESC LIMIT ?2)",
            params![id, RUNS_KEPT],
        )?;
        Ok(())
    }

    /// How many runs watch `id` started after `since` that count toward its limit.
    pub(super) fn watch_runs_since(&self, id: i64, since: i64) -> Result<u32> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM watch_runs WHERE watch_id = ?1 AND at > ?2 AND counted",
            params![id, since],
            |row| row.get(0),
        )?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// The last `n` runs watch `id` started, the latest first.
    pub(super) fn watch_runs_latest(&self, id: i64, n: usize) -> Result<Vec<WatchRun>> {
        let mut statement = self.conn.prepare(
            "SELECT at, kind, number, title, url, went, session_id, task_id, went_kind \
             FROM watch_runs WHERE watch_id = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let n = i64::try_from(n).unwrap_or(i64::MAX);
        let rows = statement.query_map(params![id, n], run_from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Deletes watch `id`; says whether it was there.
    pub(super) fn watch_delete(&self, id: i64) -> Result<bool> {
        let changed = self
            .conn
            .execute("DELETE FROM watches WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    /// Deletes the watches into task `task` and into its sessions; says how many there were.
    pub(super) fn watches_delete_into_task(&self, task: i64) -> Result<usize> {
        let deleted = self.conn.execute(
            "DELETE FROM watches WHERE task_id = ?1 \
             OR session_id IN (SELECT id FROM sessions WHERE task_id = ?1)",
            params![task],
        )?;
        Ok(deleted)
    }

    /// Whether a watch that looks points at task `task` or at one of its sessions.
    pub(crate) fn watch_live_into_task(&self, task: i64) -> Result<bool> {
        let live = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM watches WHERE paused IS NULL AND (task_id = ?1 \
             OR session_id IN (SELECT id FROM sessions WHERE task_id = ?1)))",
            params![task],
            |row| row.get(0),
        )?;
        Ok(live)
    }

    /// Whether any watch goes into session `session`.
    pub(crate) fn watches_into_session(&self, session: i64) -> Result<bool> {
        let any = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM watches WHERE session_id = ?1)",
            params![session],
            |row| row.get(0),
        )?;
        Ok(any)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SessionSetup, agent::Supervision};

    /// A store with one repository, and a watch for its issues that starts a new task; with
    /// what it looks for as its row holds it, and the repository.
    fn with_a_watch() -> (tempfile::TempDir, Store, i64, String, i64) {
        let dir = tempfile::tempdir().expect("temp dir");
        let store = Store::open(&dir.path().join("swarmed.db")).expect("opens");
        let project = store.project_insert("p", dir.path()).expect("inserts");
        let looks_for = WatchFor::Issues { label: None };
        let new = NewWatch {
            project_id: project.id,
            looks_for: looks_for.clone(),
            prompt: "Look at {{issue.title}}".to_string(),
            target: ScheduleTarget::NewTask {
                project_id: project.id,
                start: SessionSetup {
                    agent: None,
                    model: None,
                    supervision: Supervision::Ask,
                    effort: None,
                    fast: false,
                    role: None,
                },
                task: crate::TaskSetup::default(),
            },
            per_hour: 3,
        };
        let id = store.watch_insert(&new, 1_000).expect("inserts");
        let raw = store.watches_read().expect("reads")[0]
            .looks_for_raw
            .clone();
        (dir, store, id, raw, project.id)
    }

    fn taking(project_id: i64, seen: Option<i64>, raw: &str, now_seen: i64) -> Taking<'_> {
        Taking {
            project_id,
            seen: seen.map(|seen| (seen, seen)),
            looks_for: raw,
            now_seen: (now_seen, now_seen),
            at: 2_000,
            look: "Nothing new",
        }
    }

    #[test]
    fn what_a_look_saw_is_taken_once() {
        let (_dir, store, id, raw, project) = with_a_watch();
        let stock = store.watch_take(id, &taking(project, None, &raw, 12));
        let stock = stock.expect("takes").expect("taken");
        assert!(matches!(stock.target, ScheduleTarget::NewTask { .. }));
        assert_eq!(stock.per_hour, 3);
        let first = store.watch_take(id, &taking(project, Some(12), &raw, 13));
        assert!(first.expect("takes").is_some());
        // Taken already: a second look that read the same, here or in another Swarmed, finds
        // nothing to take.
        let again = store.watch_take(id, &taking(project, Some(12), &raw, 13));
        assert_eq!(again.expect("looks"), None);
        // Nor does one that read another repository.
        let elsewhere = store.watch_take(id, &taking(project + 1, Some(13), &raw, 14));
        assert_eq!(elsewhere.expect("looks"), None);
    }

    #[test]
    fn a_look_takes_by_the_text_stored_with_a_field_a_newer_swarmed_added() {
        let (_dir, store, id, _, project) = with_a_watch();
        let newer = r#"{"kind":"issues","label":null,"since":"newer"}"#;
        store
            .conn
            .execute(
                "UPDATE watches SET looks_for = ?2 WHERE id = ?1",
                params![id, newer],
            )
            .expect("writes");
        let read = store.watches_read().expect("reads");
        assert_eq!(read[0].watch.looks_for, WatchFor::Issues { label: None });
        assert_eq!(read[0].looks_for_raw, newer);
        let took = store.watch_take(id, &taking(project, None, newer, 12));
        assert!(took.expect("takes").is_some(), "the text as stored matches");
    }

    #[test]
    fn a_look_that_lost_its_take_still_moves_the_pace_on() {
        let (_dir, store, id, _, _) = with_a_watch();
        store.watch_look_lost(id, None, 2_000).expect("writes");
        let looked = |store: &Store| store.watches_read().expect("reads")[0].watch.looked_at;
        assert_eq!(looked(&store), Some(2_000));
        // A last look other than the one read, as a resume resets it, is left as it is.
        store
            .watch_look_lost(id, Some(1_500), 2_300)
            .expect("writes");
        assert_eq!(looked(&store), Some(2_000));
    }

    #[test]
    fn a_pause_or_an_edit_to_look_for_something_else_leaves_what_was_seen() {
        let (_dir, store, id, raw, project) = with_a_watch();
        store
            .watch_take(id, &taking(project, None, &raw, 12))
            .expect("takes");
        store
            .watch_set_paused(id, Some(&Pause::of(PausedKind::ByYou)))
            .expect("pauses");
        let paused = store.watch_take(id, &taking(project, Some(12), &raw, 13));
        assert_eq!(paused.expect("looks"), None);
        // Resumed, it takes stock again.
        store.watch_set_paused(id, None).expect("resumes");
        let read = store.watches_read().expect("reads");
        assert_eq!((read[0].seen, read[0].watch.looked_at), (None, None));

        store
            .watch_take(id, &taking(project, None, &raw, 12))
            .expect("takes");
        let watch = store.watch_kept(id).expect("reads").expect("there");
        let labelled = WatchFor::Issues {
            label: Some("bug".to_string()),
        };
        let edited = NewWatch {
            project_id: watch.project_id,
            looks_for: labelled,
            prompt: watch.prompt,
            target: watch.target,
            per_hour: 3,
        };
        store.watch_update(id, &edited, true, false).expect("edits");
        // A look that read the old kind takes nothing.
        let stale = store.watch_take(id, &taking(project, Some(12), &raw, 13));
        assert_eq!(stale.expect("looks"), None);
    }

    #[test]
    fn runs_are_counted_by_the_hour_and_the_oldest_let_go() {
        let (_dir, store, id, _, _) = with_a_watch();
        for at in 0..30 {
            let run = WatchRun {
                at: 1_000 + at,
                kind: WatchedKind::Issue,
                number: 1,
                title: "t".to_string(),
                url: String::new(),
                went: "Sent".to_string(),
                went_kind: RunKind::Sent,
                session_id: None,
                task_id: None,
            };
            // Every third started nothing, and does not count toward the limit.
            store.watch_ran(id, &run, at % 3 != 0).expect("keeps");
        }
        assert_eq!(store.watch_runs_since(id, 1_020).expect("counts"), 6);
        let latest = store.watch_runs_latest(id, 100).expect("reads");
        assert_eq!(latest.len(), 25);
        assert_eq!(latest[0].at, 1_029);
        assert_eq!(latest[0].went_kind, RunKind::Sent);
    }

    #[test]
    fn a_row_an_older_swarmed_wrote_has_its_kinds_read_from_its_words() {
        let (_dir, store, id, _, _) = with_a_watch();
        // As an older Swarmed writes them: words alone.
        store
            .conn
            .execute(
                "UPDATE watches SET paused = 'It reached its limit of 3 runs an hour' \
                 WHERE id = ?1",
                params![id],
            )
            .expect("writes");
        store
            .conn
            .execute(
                "INSERT INTO watch_runs (watch_id, at, kind, number, title, url, went) \
                 VALUES (?1, 5, 'issue', 12, 't', '', 'Started task issue-12')",
                params![id],
            )
            .expect("writes");
        let watch = store.watch_kept(id).expect("reads").expect("there");
        assert_eq!(watch.paused_kind, Some(PausedKind::AtLimit));
        let runs = store.watch_runs_latest(id, 1).expect("reads");
        assert_eq!(runs[0].went_kind, RunKind::StartedTask);
        // Paused here, with its kind; an older Swarmed resumes it and leaves the kind.
        store
            .watch_set_paused(id, Some(&Pause::of(PausedKind::SessionClosed)))
            .expect("pauses");
        let watch = store.watch_kept(id).expect("reads").expect("there");
        assert_eq!(watch.paused_kind, Some(PausedKind::SessionClosed));
        store
            .conn
            .execute(
                "UPDATE watches SET paused = NULL WHERE id = ?1",
                params![id],
            )
            .expect("writes");
        let watch = store.watch_kept(id).expect("reads").expect("there");
        assert_eq!((watch.paused, watch.paused_kind), (None, None));
    }
}
