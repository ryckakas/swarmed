//! When each session was last active, and since when it stands as it does: what orders the
//! sessions the new-task screen offers to pick up again, and what says how long one has waited,
//! failed or held an answer nobody has read.
//!
//! - `Session::active_at` is derived, never kept: when the session's latest event was stored
//!   (`session_events.created_at`), or when the session was made if it has none. It is looked up
//!   in the query every reading of a session goes through (`SESSION_SELECT` in `sessions.rs`),
//!   one seek down the events' index per session, never a scan: the overview reads every
//!   session. Any stored event counts, closing and renaming too; an event that is only shown
//!   (`TextDelta` and the like) is not stored, and does not.
//! - `Session::status_since` is kept in its own column, and moves only when the status or the
//!   unread flag actually changes, which the store compares in SQL, in one place:
//!   [`Store::session_set_standing`]. Every write of either goes through it: an event recorded,
//!   busy sessions settled, a session closed or marked read, a fork's copy. A new session
//!   starts it.
//! - Front ends hear both on the events that change them (`SessionEvent::active_at`,
//!   `SessionEvent::status_since`), so their copy stays right without a reading again. Marking
//!   read has no event of its own: the window that reads it moves its own copy as it clears
//!   the flag, and every other front end reads the lists again (`TreeChanged`).
//! - Several Swarmeds share the data directory, and an older one writes the status without the
//!   time: it is then behind, or none for a session that one made. Front ends take none as not
//!   known and fall back on `active_at`; neither is ever an error.
//!
//! Times are seconds since 1970, as `continue_at` and `snoozed_until` are.

use rusqlite::params;

use crate::account_usage::seconds_now;
use crate::error::Result;
use crate::sessions::SessionStatus;
use crate::store::Store;

impl Store {
    /// Sets session `id`'s status and unread flag, each that is given, and notes now as when
    /// it came to stand so if either changed. Says when, if one did; `None` leaves the time as
    /// it was, and so does a session that is not there. One that does not wait has no request
    /// an architect could have (`Session::waits_on`).
    pub(crate) fn session_set_standing(
        &self,
        id: i64,
        status: Option<SessionStatus>,
        unread: Option<bool>,
    ) -> Result<Option<i64>> {
        if status.is_none() && unread.is_none() {
            return Ok(None);
        }
        let now = seconds_now();
        let changed = self.conn.execute(
            "UPDATE sessions SET status = COALESCE(?2, status), unread = COALESCE(?3, unread), \
             status_since = ?4, \
             waits_on = CASE COALESCE(?2, status) WHEN 'waiting' THEN waits_on END \
             WHERE id = ?1 AND (status <> COALESCE(?2, status) OR unread <> COALESCE(?3, unread))",
            params![id, status.map(SessionStatus::as_str), unread, now],
        )?;
        Ok((changed > 0).then_some(now))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use rusqlite::params;

    use super::*;
    use crate::SessionOptions;
    use crate::agent::AgentEvent;
    use crate::store::NewTask;

    /// A store with one session in it, and that session's id.
    fn store_with_session(dir: &Path) -> (Store, i64) {
        let store = Store::open(&dir.join("swarmed.db")).expect("opens");
        let project = store.project_insert("p", dir).expect("inserts");
        let task = store
            .task_insert(&NewTask {
                project_id: project.id,
                name: "t",
                branch: "b",
                base_ref: "main",
                worktree_path: dir,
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
        let options = SessionOptions::default();
        let id = store.session_insert(task.id, &options).expect("inserts").id;
        (store, id)
    }

    /// Puts session `id`'s time back to `at`, and its events and its making with it, as if
    /// all of it had happened then.
    fn back_to(store: &Store, id: i64, at: i64) {
        store
            .conn
            .execute(
                "UPDATE sessions SET status_since = ?2, created_at = datetime(?2, 'unixepoch') \
                 WHERE id = ?1",
                params![id, at],
            )
            .expect("sets");
        store
            .conn
            .execute(
                "UPDATE session_events SET created_at = datetime(?2, 'unixepoch') \
                 WHERE session_id = ?1",
                params![id, at],
            )
            .expect("sets");
    }

    fn done() -> AgentEvent {
        AgentEvent::TurnDone {
            is_error: false,
            result: None,
            cost_usd: None,
            duration_ms: None,
            tokens: None,
        }
    }

    fn said(text: &str) -> AgentEvent {
        AgentEvent::Text {
            text: text.to_string(),
        }
    }

    /// Whether `at` is now, give or take the second a test may cross.
    fn is_now(at: i64) -> bool {
        (seconds_now() - at).abs() <= 2
    }

    #[test]
    fn a_new_session_was_active_and_stands_as_it_does_since_it_was_made() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (store, id) = store_with_session(dir.path());
        let session = store.session_by_id(id).expect("there");
        assert!(is_now(session.active_at), "{session:?}");
        assert_eq!(session.status_since, Some(session.active_at));
    }

    #[test]
    fn a_session_was_last_active_when_its_latest_event_was_stored() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (store, id) = store_with_session(dir.path());
        let long_ago = seconds_now() - 86_400;
        back_to(&store, id, long_ago);
        assert_eq!(store.session_by_id(id).expect("there").active_at, long_ago);
        store
            .record(id, &said("looking"), None, None)
            .expect("records");
        let session = store.session_by_id(id).expect("there");
        assert!(is_now(session.active_at), "{session:?}");
        // Nothing about how it stands changed.
        assert_eq!(session.status_since, Some(long_ago));
        // Every reading goes through the same query.
        let listed = store.sessions_all().expect("lists");
        assert_eq!(listed[0].active_at, session.active_at);
    }

    #[test]
    fn the_time_moves_only_when_the_status_or_the_unread_flag_changes() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (store, id) = store_with_session(dir.path());
        let long_ago = seconds_now() - 3600;
        let since = || store.session_by_id(id).expect("there").status_since;
        back_to(&store, id, long_ago);

        let kept = store.record(id, &said("still idle"), Some(SessionStatus::Idle), None);
        assert_eq!(kept.expect("records").status_since, None);
        assert_eq!(since(), Some(long_ago), "idle again is no change");

        let working = store.record(id, &said("on it"), Some(SessionStatus::Working), None);
        let moved = working.expect("records").status_since.expect("changed");
        assert!(is_now(moved));
        assert_eq!(since(), Some(moved));

        back_to(&store, id, long_ago);
        let answered = store.record(id, &done(), Some(SessionStatus::Idle), Some(true));
        assert!(answered.expect("records").status_since.is_some());
        back_to(&store, id, long_ago);
        let more = store.record(id, &done(), Some(SessionStatus::Idle), Some(true));
        assert_eq!(more.expect("records").status_since, None);
        assert_eq!(since(), Some(long_ago), "unread again is no change");

        assert!(store.session_mark_read(id).expect("marks"), "it was unread");
        assert!(since().is_some_and(is_now), "reading it changes the flag");
        back_to(&store, id, long_ago);
        assert!(!store.session_mark_read(id).expect("marks"), "it was read");
        assert_eq!(since(), Some(long_ago), "read again is no change");
    }

    #[test]
    fn settling_and_closing_move_the_time_of_a_busy_session_only() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (store, id) = store_with_session(dir.path());
        let long_ago = seconds_now() - 3600;
        let since = || store.session_by_id(id).expect("there").status_since;
        store
            .record(id, &said("on it"), Some(SessionStatus::Working), None)
            .expect("records");
        back_to(&store, id, long_ago);
        assert_eq!(store.sessions_settle(&[id]).expect("settles"), 0);
        assert_eq!(since(), Some(long_ago), "one passed over keeps it");
        assert_eq!(store.sessions_settle(&[]).expect("settles"), 1);
        assert!(since().is_some_and(is_now));

        back_to(&store, id, long_ago);
        store.session_close(id, None).expect("closes");
        assert_eq!(
            since(),
            Some(long_ago),
            "closing an idle one changes nothing"
        );
        store.session_reopen(id).expect("reopens");
        store
            .record(id, &said("again"), Some(SessionStatus::Waiting), None)
            .expect("records");
        back_to(&store, id, long_ago);
        store.session_close(id, None).expect("closes");
        assert!(
            since().is_some_and(is_now),
            "closing a waiting one puts it to idle"
        );
    }

    #[test]
    fn a_session_an_older_swarmed_made_has_no_time_and_is_still_read() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (store, id) = store_with_session(dir.path());
        store
            .conn
            .execute(
                "UPDATE sessions SET status_since = NULL WHERE id = ?1",
                params![id],
            )
            .expect("sets");
        let session = store.session_by_id(id).expect("there");
        assert_eq!(session.status_since, None);
        assert!(is_now(session.active_at));
        // The next change sets it.
        store
            .record(id, &said("on it"), Some(SessionStatus::Working), None)
            .expect("records");
        let since = store.session_by_id(id).expect("there").status_since;
        assert!(since.is_some_and(is_now));
    }
}
