//! What a pin keeps (#613): a session or a task the user pinned stays until they unpin it.
//!
//! A pin puts a row above its siblings that are not pinned (`order.rs`), and keeps what it is
//! on, whoever asks: the user in a window or on the command line, an agent (`close_session`),
//! or what Swarmed does by itself.
//!
//! - **A pinned session** is not closed or deleted.
//! - **A pinned task** is not put away or removed: by hand, by the user's rules
//!   (`put_away.rs`) or by the clean-up (`cleanup.rs`).
//! - **Nor what would take a pinned one along.** A task one of whose open sessions is pinned is
//!   not put away or removed, a repository with such a task is not removed, and a session is not
//!   closed with the sessions that work for it, nor a task put away with the sessions of other
//!   tasks that work for its own, while one of those is pinned. A group's task goes with its
//!   members (`groups.rs`), so a pin on any of them, or on an open session of any, keeps all.
//! - **Asked before anything changes.** A refusal ([`Error::SessionPinned`],
//!   [`Error::TaskPinned`]) comes before an agent, a stack or a row is touched, so it leaves
//!   everything as it was. Front ends offer nothing a pin refuses, and say to unpin first; the
//!   rules and the clean-up pass over what a pin keeps, as they pass over a task at work.
//! - **Only a pin the sidebar shows keeps.** A session closed, or a task put away, keeps its pin
//!   for when it comes back, and cannot be unpinned until then (`order.rs`): kept by it, one
//!   pinned before pins kept anything could never go. So the pin of a closed session, or of a
//!   task put away, keeps nothing; that of an open session of a task put away does.
//!
//! Unpinned, everything goes as before. A repository's own pin only puts it in order.

use rusqlite::{OptionalExtension, params};

use crate::Core;
use crate::error::{Error, Result};
use crate::sessions::SESSION_ORDER;
use crate::store::{Project, Store, Task};

/// A pinned open session, as a refusal names it.
struct Pinned {
    id: i64,
    title: String,
}

impl Store {
    /// The first of sessions `ids` that is open and pinned.
    fn pinned_among(&self, ids: &[i64]) -> Result<Option<Pinned>> {
        // The first that is pinned, or the first error.
        let first = ids
            .iter()
            .map(|&id| self.pinned_open(id))
            .find(|found| !matches!(found, Ok(None)));
        first.transpose().map(Option::flatten)
    }

    /// Session `id`, if it is open and pinned.
    fn pinned_open(&self, id: i64) -> Result<Option<Pinned>> {
        let sql = "SELECT title FROM sessions WHERE id = ?1 AND pinned AND closed_at IS NULL";
        let title: Option<String> = self
            .conn
            .query_row(sql, params![id], |row| row.get(0))
            .optional()?;
        Ok(title.map(|title| Pinned { id, title }))
    }

    /// The first open session of task `task` that is pinned, in the sidebar's order.
    fn pinned_of_task(&self, task: i64) -> Result<Option<Pinned>> {
        let sql = format!(
            "SELECT id, title FROM sessions WHERE task_id = ?1 AND pinned AND closed_at IS NULL \
             ORDER BY {SESSION_ORDER} LIMIT 1"
        );
        let found = self
            .conn
            .query_row(&sql, params![task], |row| {
                Ok(Pinned {
                    id: row.get(0)?,
                    title: row.get(1)?,
                })
            })
            .optional()?;
        Ok(found)
    }
}

impl Core {
    /// Refuses ([`Error::SessionPinned`]) while one of sessions `ids` is open and pinned: one
    /// about to be closed or deleted.
    pub(crate) fn none_pinned(&self, ids: &[i64]) -> Result<()> {
        match self.store().pinned_among(ids)? {
            Some(pinned) => Err(session_pinned(&pinned, None)),
            None => Ok(()),
        }
    }

    /// Refuses while a pin keeps `task` of `project`: [`Error::TaskPinned`] for the task's own,
    /// [`Error::SessionPinned`] for one of its open sessions'. Before it is put away or removed.
    /// A group's task is kept by its members' pins too, each refusal naming the member.
    pub(crate) fn task_unpinned(&self, project: &Project, task: &Task) -> Result<()> {
        self.one_unpinned(project, task)?;
        let members = if project.group {
            self.members_of(task)?
        } else {
            Vec::new()
        };
        members
            .iter()
            .try_for_each(|(repository, member)| self.one_unpinned(repository, member))
    }

    /// Refuses while `task`'s own pin, or one of its open sessions', keeps it.
    fn one_unpinned(&self, project: &Project, task: &Task) -> Result<()> {
        if listed_pinned(task) {
            return Err(Error::TaskPinned {
                project: project.name.clone(),
                task: task.name.clone(),
            });
        }
        match self.store().pinned_of_task(task.id)? {
            Some(pinned) => Err(session_pinned(&pinned, Some(&task.name))),
            None => Ok(()),
        }
    }

    /// Whether a pin keeps `task`, for what passes over it: the rules and the clean-up. A
    /// group's task is kept by any of its members' too.
    pub(crate) fn pin_keeps(&self, task: &Task) -> Result<bool> {
        if self.one_kept(task)? {
            return Ok(true);
        }
        let members = self.members_of(task)?;
        // The first that is kept, or the first error.
        let first = members
            .iter()
            .map(|(_, member)| self.one_kept(member))
            .find(|kept| !matches!(kept, Ok(false)));
        first.unwrap_or(Ok(false))
    }

    /// Whether `task`'s own pin, or one of its open sessions', keeps it.
    fn one_kept(&self, task: &Task) -> Result<bool> {
        Ok(listed_pinned(task) || self.store().pinned_of_task(task.id)?.is_some())
    }
}

/// Whether `task` is pinned and listed with the open tasks: a task put away keeps its pin, but
/// the pin keeps nothing until it is brought back.
fn listed_pinned(task: &Task) -> bool {
    task.pinned && task.done_at.is_none()
}

/// The refusal for `pinned`, named by its number and title, and by its task's name if `task`
/// says it.
fn session_pinned(pinned: &Pinned, task: Option<&str>) -> Error {
    let title = if pinned.title.is_empty() {
        String::new()
    } else {
        format!(" (\"{}\")", pinned.title)
    };
    let task = task.map_or_else(String::new, |task| format!(" of task `{task}`"));
    Error::SessionPinned {
        id: pinned.id,
        name: format!("session {}{title}{task}", pinned.id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_names_the_session_by_its_number_title_and_task() {
        let pinned = |title: &str| Pinned {
            id: 7,
            title: title.into(),
        };
        let said = |error: Error| error.to_string();
        assert_eq!(
            said(session_pinned(&pinned("Fix login"), None)),
            "session 7 (\"Fix login\") is pinned: unpin it first"
        );
        assert_eq!(
            said(session_pinned(&pinned(""), Some("one"))),
            "session 7 of task `one` is pinned: unpin it first"
        );
    }
}
