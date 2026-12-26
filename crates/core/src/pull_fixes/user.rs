//! When the user last wrote in a task: where the count of sends starts over while its agent is
//! asked to push its fixes ([`Found::counted_since`](super::state::Found)), and what ends a
//! pause that came of sending without them.
//!
//! - **Whose sessions:** the task's, and for a member of a group's task its group's task's too,
//!   open or closed: wherever its pull request's news may go (`session_for_news`).
//! - **What counts:** a message of the user's own ([`AgentEvent::is_the_users`]): typed here or
//!   on claude.ai, or sent as they chose to go on after an error. What another session left, a
//!   schedule, a watch, a limit's reset or this very feature sent does not.
//! - **Two that are recorded as the user's and are not** are passed over. The first message of a
//!   session an agent started (`sessions.started_by`) is that agent's prompt. And what a session
//!   begins with up to its [`AgentEvent::Forked`] or [`AgentEvent::TakenIn`] is a copy, stored
//!   at the time it was copied: a switch to another account forks a session by itself
//!   (`switching.rs`). Were either counted, agents would start the count over without anybody.
//! - **Known limits.** What an agent runs with the `swarmed` command in its own shell is taken for
//!   the user's, as it is everywhere else: a message (`swarmed session send`), going on after an
//!   error (`swarmed session go-on`), and a resume (`swarmed task pull --resume`), which ends the
//!   pause without a message. And with Remote Control on, whatever Claude Code says back that
//!   Swarmed did not send is recorded as typed on claude.ai (`heard_as` in `sessions.rs`), so it
//!   counts. Whether Claude Code's own notices, such as of a background command that ended or of
//!   another local session's message, come that way without a mark is not known.

use rusqlite::params;

use crate::agent::AgentEvent;
use crate::error::Result;
use crate::sessions::event_from_json;
use crate::store::Store;

impl Store {
    /// When the user last wrote in one of the sessions the news of `task`'s pull request may go
    /// to, open or closed, in seconds since 1970; `None` if they never did.
    pub(crate) fn user_wrote_at(&self, task: i64) -> Result<Option<i64>> {
        let sql = "SELECT id, started_by IS NOT NULL FROM sessions WHERE task_id = ?1 \
                   OR task_id = (SELECT group_task FROM tasks WHERE id = ?1)";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map(params![task], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut latest = None;
        for (session, by_agent) in rows.collect::<rusqlite::Result<Vec<(i64, bool)>>>()? {
            latest = latest.max(self.user_wrote_in(session, by_agent)?);
        }
        Ok(latest)
    }

    /// When the user last wrote in `session`, which an agent started if `by_agent` says so.
    fn user_wrote_in(&self, session: i64, by_agent: bool) -> Result<Option<i64>> {
        // The event's type is the first thing in its JSON, which keeps these prefix matches; the
        // events' index gives a session's latest first, and reading stops at the one looked for.
        let sql = "SELECT event, CAST(strftime('%s', created_at) AS INTEGER) \
                   FROM session_events WHERE session_id = ?1 \
                   AND (event LIKE '{\"type\":\"user_message\"%' \
                     OR event LIKE '{\"type\":\"forked\"%' \
                     OR event LIKE '{\"type\":\"taken_in\"%') ORDER BY id DESC";
        let mut statement = self.conn.prepare(sql)?;
        let mut said = statement.query_map(params![session], |row| {
            Ok((event_from_json(&row.get::<_, String>(0)?), row.get(1)?))
        })?;
        let left_by_others =
            |(event, _): &(AgentEvent, i64)| !event.is_the_users() && !ends_a_copy(event);
        let found = said.find(|row| !row.as_ref().is_ok_and(left_by_others));
        let Some((event, at)) = found.transpose()? else {
            return Ok(None);
        };
        // With nothing before it, it is the first.
        let first = by_agent && said.next().is_none();
        Ok((event.is_the_users() && !first).then_some(at))
    }
}

/// Whether what a session has up to `event` is a copy it began with.
const fn ends_a_copy(event: &AgentEvent) -> bool {
    matches!(
        event,
        AgentEvent::Forked { .. } | AgentEvent::TakenIn { .. }
    )
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::*;
    use crate::sessions::SessionOptions;
    use crate::store::NewTask;

    /// A store with a task in it, on the disk under `dir`, and that task's id.
    fn store_with_task(dir: &Path) -> (Store, i64) {
        let store = Store::open(&dir.join("swarmed.db")).expect("opens");
        let task = task_of(&store, "t", dir, None);
        (store, task)
    }

    /// The task `name` in a project of its own, of the group's task `group_task` if given.
    fn task_of(store: &Store, name: &str, dir: &Path, group_task: Option<i64>) -> i64 {
        let project = store.project_insert(name, &dir.join(name));
        let task = NewTask {
            project_id: project.expect("inserts").id,
            name,
            branch: name,
            base_ref: "main",
            worktree_path: &dir.join(name),
            slot: 1,
            environment: None,
            branch_made: true,
            issue: None,
            tracker_issue: None,
            fetched_head: None,
            account: None,
            group_task,
        };
        store.task_insert(&task).expect("inserts").id
    }

    fn session_in(store: &Store, task: i64) -> i64 {
        let options = SessionOptions::default();
        store.session_insert(task, &options).expect("inserts").id
    }

    /// Records `event` in `session` as if at `at`.
    fn at(store: &Store, session: i64, at: i64, event: &AgentEvent) {
        store.record(session, event, None, None).expect("records");
        let sql = "UPDATE session_events SET created_at = datetime(?1, 'unixepoch') \
                   WHERE id = (SELECT MAX(id) FROM session_events)";
        store.conn.execute(sql, params![at]).expect("sets");
    }

    /// A message as recorded, with `marks` besides its text.
    fn message(marks: &serde_json::Value) -> AgentEvent {
        let mut event = json!({ "type": "user_message", "text": "go on" });
        for (key, value) in marks.as_object().expect("an object") {
            event[key] = value.clone();
        }
        serde_json::from_value(event).expect("a message")
    }

    fn typed() -> AgentEvent {
        message(&json!({}))
    }

    #[test]
    fn only_what_the_user_wrote_counts_in_any_session_of_the_task_open_or_closed() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (store, task) = store_with_task(dir.path());
        let (one, two) = (session_in(&store, task), session_in(&store, task));
        assert_eq!(store.user_wrote_at(task).expect("reads"), None);
        let by_others = [
            json!({ "from_session": two }),
            json!({ "at_reset": true }),
            json!({ "scheduled": { "schedule": 1, "due": 400 } }),
            json!({ "watched": { "watch": 1, "kind": "issue", "number": 7, "url": "u" } }),
            json!({ "pull_fix": { "number": 142 } }),
        ];
        for marks in &by_others {
            at(&store, one, 500, &message(marks));
            let wrote = store.user_wrote_at(task).expect("reads");
            assert_eq!(wrote, None, "{marks}");
        }
        let by_the_user = [
            json!({}),
            json!({ "remote": true }),
            json!({ "after_error": true }),
        ];
        for (when, marks) in (601..).zip(&by_the_user) {
            at(&store, one, when, &message(marks));
            let wrote = store.user_wrote_at(task).expect("reads");
            assert_eq!(wrote, Some(when), "{marks}");
        }
        // What others left after it takes nothing back, and a closed session counts too.
        at(&store, one, 700, &message(&by_others[0]));
        assert_eq!(store.user_wrote_at(task).expect("reads"), Some(603));
        at(&store, two, 800, &typed());
        let close = "UPDATE sessions SET closed_at = CURRENT_TIMESTAMP WHERE id = ?1";
        store.conn.execute(close, params![two]).expect("closes");
        assert_eq!(store.user_wrote_at(task).expect("reads"), Some(800));
    }

    #[test]
    fn the_first_message_of_a_session_an_agent_started_is_that_agents() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (store, task) = store_with_task(dir.path());
        let starter = session_in(&store, task);
        at(&store, starter, 100, &typed());
        // Beside it, or from its shell or in a task of its own: each is kept before its prompt.
        let beside = session_in(&store, task);
        store
            .session_set_spawned_by(beside, starter)
            .expect("writes");
        let apart = session_in(&store, task);
        store
            .session_set_started_by(apart, starter)
            .expect("writes");
        for started in [beside, apart] {
            at(&store, started, 200, &typed());
        }
        assert_eq!(store.user_wrote_at(task).expect("reads"), Some(100));
        // Whom it works for is the user's to change, and says nothing of who started it.
        store.session_set_parent(beside, None).expect("writes");
        assert_eq!(store.user_wrote_at(task).expect("reads"), Some(100));
        // From its second message on, what is typed there is the user's.
        at(&store, beside, 300, &typed());
        assert_eq!(store.user_wrote_at(task).expect("reads"), Some(300));
    }

    #[test]
    fn what_a_fork_or_a_conversation_taken_in_begins_with_is_a_copy() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (store, task) = store_with_task(dir.path());
        let source = session_in(&store, task);
        at(&store, source, 100, &typed());
        let fork = session_in(&store, task);
        // Copied now, long after it was said.
        store
            .session_copy_events(
                fork,
                &[typed(), typed()],
                &AgentEvent::Forked { from: source },
            )
            .expect("copies");
        assert_eq!(store.user_wrote_at(task).expect("reads"), Some(100));
        at(&store, fork, 300, &typed());
        assert_eq!(store.user_wrote_at(task).expect("reads"), Some(300));

        let taken: AgentEvent = serde_json::from_value(json!({
            "type": "taken_in", "agent": "claude", "conversation": "x",
        }))
        .expect("a take-in");
        let outside = session_in(&store, task);
        at(&store, outside, 400, &message(&json!({ "outside": true })));
        at(&store, outside, 400, &taken);
        assert_eq!(store.user_wrote_at(task).expect("reads"), Some(300));
    }

    #[test]
    fn a_members_task_counts_what_the_user_wrote_in_its_groups_task_and_no_other() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (store, group) = store_with_task(dir.path());
        let member = task_of(&store, "api", dir.path(), Some(group));
        let other = task_of(&store, "other", dir.path(), None);
        at(&store, session_in(&store, group), 100, &typed());
        assert_eq!(store.user_wrote_at(member).expect("reads"), Some(100));
        assert_eq!(store.user_wrote_at(other).expect("reads"), None);
        at(&store, session_in(&store, member), 200, &typed());
        assert_eq!(store.user_wrote_at(member).expect("reads"), Some(200));
        assert_eq!(store.user_wrote_at(group).expect("reads"), Some(100));
    }
}
