//! Who works for whom. Each session can work for one other, its parent: the session whose agent
//! started it (`spawn_session`, `start_task`, or `swarmed session run` in an agent's shell), or
//! one the user chose. The parents make a tree, across the tasks of one repository, which the
//! sidebar draws and the agents are told of.
//!
//! What the user chooses is checked here: no session works for itself or for one that works for
//! it, however far up, for a closed one, or for one of another repository. Each change is
//! recorded as [`AgentEvent::ParentChanged`] in the sessions it concerns, and their agents are
//! told who works with them now along with their next message, so that one given a new parent,
//! or one that lost a session working for it, does not carry on as before.
//!
//! A session a usage limit stopped whose work goes on in a new session on another account
//! (`switching.rs`) hands its place on to that one ([`Core::parent_handed_on`]): the new
//! session works for its parent from its start, counted as that parent's agent started it, so
//! that the agent may close and reopen it as it could the first (`peers.rs`), and the first
//! works for nobody from then on, so that as many work for the parent as before. A fork the
//! user makes keeps nobody's place.
//!
//! Closing a session leaves the ones that work for it open, unless the user asks to close them
//! too (#470): [`Core::session_descendants`] lists every session under one, at every depth and
//! in any task, and closing takes them along, the deepest first, or none of them at all.

use std::collections::HashSet;

use rusqlite::params;
use serde::Serialize;

use crate::Core;
use crate::agent::AgentEvent;
use crate::error::{Error, Result};
use crate::peers::Starting;
use crate::sessions::{Brought, Session};
use crate::store::{Store, Task};

/// How far up a chain of parents is followed at most. No cycle can be made, but one written by
/// hand into the database must not keep a check from ending: a chain this long is taken for one.
pub(crate) const MAX_CHAIN: usize = 64;

/// The heading of what an agent is told at its start of who works with it.
const HEADING: &str = "# Who you work with";

/// Who works with a session: the session it works for, and the open ones that work for it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Relations {
    /// The session it works for, if any, and whether that one is closed.
    pub(crate) parent: Option<(Session, bool)>,
    /// The open sessions that work for it, oldest first.
    pub(crate) children: Vec<Session>,
}

/// A session that works for another, directly or through others, as
/// [`Core::session_descendants`] lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Descendant {
    /// The session.
    pub session: Session,
    /// How far below the one it was listed for: 1 for a session that works for that one, 2 for
    /// one that works for such a session, and so on.
    pub depth: usize,
    /// Whether it is closed.
    pub closed: bool,
}

/// The open ones of `descendants` in the order they are closed: the deepest first, so that
/// none is closed before the sessions that work for it.
pub(crate) fn deepest_first(descendants: &[Descendant]) -> Vec<i64> {
    let mut open: Vec<&Descendant> = descendants.iter().filter(|one| !one.closed).collect();
    // Stable: the same depth keeps the order it was listed in.
    open.sort_by_key(|one| std::cmp::Reverse(one.depth));
    open.into_iter().map(|one| one.session.id).collect()
}

/// A session as an agent is told of it: its number, its title in quotes, and its role if it
/// has one.
pub(crate) fn named(session: &Session) -> String {
    let title = if session.title.is_empty() {
        "untitled"
    } else {
        &session.title
    };
    let role = session
        .role
        .as_deref()
        .map_or_else(String::new, |role| format!(", {role}"));
    format!("session {} (\"{title}\"{role})", session.id)
}

/// Who works with a session, in sentences for its agent; `None` for nobody.
pub(crate) fn sentences(relations: &Relations) -> Option<String> {
    let parent = relations.parent.as_ref().map(|(parent, closed)| {
        if *closed {
            format!(
                "You work for {}, which is closed now: report to the user instead.",
                named(parent)
            )
        } else {
            format!(
                "You work for {}, which handed you your work. When you are done, report what \
                 you did and found to it with `send_message`.",
                named(parent)
            )
        }
    });
    let children = match relations.children.as_slice() {
        [] => None,
        children => {
            let listed: Vec<String> = children.iter().map(named).collect();
            Some(format!(
                "Working for you: {}. They report back to you with messages, and \
                 `read_session` shows what they are at.",
                listed.join(", ")
            ))
        }
    };
    let lines: Vec<String> = [parent, children].into_iter().flatten().collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// What an agent is told of who works with it when it starts, as part of Swarmed's guidance;
/// `None` when nobody does.
pub(crate) fn guidance(relations: &Relations) -> Option<String> {
    sentences(relations).map(|said| format!("{HEADING}\n\n{said}"))
}

/// What an agent is told along with its next message when who works with it changed since its
/// last: who does now, nobody included.
pub(crate) fn note(relations: &Relations) -> String {
    let now = sentences(relations)
        .unwrap_or_else(|| "You work for no other session now, and none works for you.".into());
    format!(
        "<sessions>\nWho you work with among the user's agent sessions has changed. As it \
         stands now:\n{now}\n</sessions>"
    )
}

/// What `session` is for and who works with it, in a line for another session's agent that
/// reads it; `None` for no role and nobody.
pub(crate) fn about(session: &Session, relations: &Relations) -> Option<String> {
    let id = session.id;
    let role = session
        .role
        .as_deref()
        .map(|role| format!("Session {id}'s role is {role}."));
    let parent = relations.parent.as_ref().map(|(parent, closed)| {
        let closed = if *closed { ", which is closed" } else { "" };
        format!("Session {id} works for {}{closed}.", named(parent))
    });
    let children = (!relations.children.is_empty()).then(|| {
        let listed: Vec<String> = relations.children.iter().map(named).collect();
        format!("Working for it: {}.", listed.join(", "))
    });
    let parts: Vec<String> = [role, parent, children].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| format!("({})", parts.join(" ")))
}

/// Whether who works with a session changed since the last message its agent was sent, by
/// `events`, its history so far: then it is told along with the next one. A message that `brought`
/// the model nothing is passed over.
pub(crate) fn regrouped(events: &[AgentEvent], brought: &Brought) -> bool {
    let told = |(at, event): &(usize, &AgentEvent)| {
        matches!(event, AgentEvent::UserMessage { .. }) && brought.something(*at)
    };
    let since = events.iter().enumerate().rev();
    since
        .take_while(|event| !told(event))
        .any(|(_, event)| matches!(event, AgentEvent::ParentChanged { .. }))
}

/// Whether following `parent_of` up from `start` reaches `target`, `start` itself included. A
/// chain longer than [`MAX_CHAIN`] is taken for a cycle, and so as reaching it.
fn reaches(start: i64, target: i64, parent_of: impl Fn(i64) -> Option<i64>) -> bool {
    let mut at = Some(start);
    for _ in 0..MAX_CHAIN {
        match at {
            None => return false,
            Some(now) if now == target => return true,
            Some(now) => at = parent_of(now),
        }
    }
    true
}

/// A task's sessions in the order the sidebar lists them, each with how deep it is nested.
///
/// A session that works for another of them comes right after that one and the others that
/// work for it, one step deeper; one whose parent is not among them stays in line. `sessions`
/// are in the task's own order, which each level keeps.
#[must_use]
pub fn nested_sessions(sessions: &[Session]) -> Vec<(&Session, usize)> {
    let here = |id: i64| sessions.iter().any(|session| session.id == id);
    let under = |session: &Session, parent: Option<i64>| match session.parent {
        Some(by) if by != session.id && here(by) => Some(by) == parent,
        _ => parent.is_none(),
    };
    let mut listed = Vec::with_capacity(sessions.len());
    // Depth first, the next level of each session right under it. A cycle written by hand into
    // the database has no root to start from, and is left out rather than followed for ever.
    let mut stack: Vec<(&Session, usize)> = sessions
        .iter()
        .rev()
        .filter(|session| under(session, None))
        .map(|session| (session, 0))
        .collect();
    while let Some((session, depth)) = stack.pop() {
        if listed
            .iter()
            .any(|(seen, _): &(&Session, usize)| seen.id == session.id)
        {
            continue;
        }
        listed.push((session, depth));
        let children = sessions
            .iter()
            .rev()
            .filter(|child| under(child, Some(session.id)));
        stack.extend(children.map(|child| (child, depth + 1)));
    }
    listed
}

/// A session that works for another, as one step of the walk down: whether it is closed, and
/// whether its task was removed, which took it out of every list for good.
struct Worker {
    id: i64,
    closed: bool,
    gone: bool,
}

impl Store {
    /// The sessions that work for session `parent`, closed ones and those of removed tasks too,
    /// the oldest first.
    fn session_workers(&self, parent: i64) -> Result<Vec<Worker>> {
        let sql = "SELECT s.id, s.closed_at IS NOT NULL, t.archived_at IS NOT NULL \
                   FROM sessions s JOIN tasks t ON t.id = s.task_id \
                   WHERE s.spawned_by = ?1 AND s.id <> ?1 ORDER BY s.id";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map(params![parent], |row| {
            Ok(Worker {
                id: row.get(0)?,
                closed: row.get(1)?,
                gone: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every session under session `id`, closed ones too, as [`Core::session_descendants`] lists
    /// them. The walk goes on below a closed session, and below one of a removed task, which is
    /// not listed itself. A cycle written by hand into the database ends where it comes round.
    pub(crate) fn session_descendants(&self, id: i64) -> Result<Vec<Descendant>> {
        let mut listed = Vec::new();
        let mut seen = HashSet::from([id]);
        // Depth first, each one's workers right after it.
        let mut stack = self.workers_to_walk(id, 0, &mut seen)?;
        while let Some((worker, depth)) = stack.pop() {
            listed.extend(self.descendant(&worker, depth)?);
            stack.extend(self.workers_to_walk(worker.id, depth, &mut seen)?);
        }
        Ok(listed)
    }

    /// The workers of session `parent` not `seen` yet, each with its depth below one `depth`
    /// down, and noted as seen. The newest first: a stack is taken from its end, so the oldest
    /// is walked first.
    fn workers_to_walk(
        &self,
        parent: i64,
        depth: usize,
        seen: &mut HashSet<i64>,
    ) -> Result<Vec<(Worker, usize)>> {
        let workers = self.session_workers(parent)?.into_iter().rev();
        let new = workers.filter(|one| seen.insert(one.id));
        Ok(new.map(|one| (one, depth + 1)).collect())
    }

    /// `worker` as it is listed, `depth` down; `None` for one of a removed task.
    fn descendant(&self, worker: &Worker, depth: usize) -> Result<Option<Descendant>> {
        if worker.gone {
            return Ok(None);
        }
        Ok(Some(Descendant {
            session: self.session_by_id(worker.id)?,
            depth,
            closed: worker.closed,
        }))
    }

    /// Has session `to` work for the session `from` works for, counted as started by whoever
    /// started `from`, and `from` work for nobody: in one transaction, so that the parent's
    /// count of workers never passes through one more or one fewer.
    fn session_hand_on_parent(&self, from: i64, to: i64) -> Result<()> {
        let held = self.conn.unchecked_transaction()?;
        held.execute(
            "UPDATE sessions SET \
             spawned_by = (SELECT spawned_by FROM sessions WHERE id = ?1), \
             started_by = (SELECT started_by FROM sessions WHERE id = ?1), \
             spawned = (SELECT spawned FROM sessions WHERE id = ?1) WHERE id = ?2",
            params![from, to],
        )?;
        held.execute(
            "UPDATE sessions SET spawned_by = NULL WHERE id = ?1",
            params![from],
        )?;
        held.commit()?;
        Ok(())
    }

    /// Who works with session `id`: the session it works for, and the open ones that work for
    /// it. A parent that was deleted is none.
    pub(crate) fn relations(&self, id: i64) -> Result<Relations> {
        let session = self.session_by_id(id)?;
        let parent = match session.parent.filter(|parent| *parent != id) {
            Some(parent) => match self.session_by_id(parent) {
                Ok(found) => Some((found, self.session_is_closed(parent)?)),
                Err(Error::SessionNotFound(_)) => None,
                Err(error) => return Err(error),
            },
            None => None,
        };
        let children = self.session_children(id)?;
        Ok(Relations { parent, children })
    }
}

impl Core {
    /// The sessions that work for session `id`, however far down and in whichever task: each
    /// right after the one it works for, the oldest first among those that work for one. Those
    /// under a closed session are still under `id` and are listed; the closed ones themselves
    /// only with `closed`. None of a removed task is listed.
    pub fn session_descendants(&self, id: i64, closed: bool) -> Result<Vec<Descendant>> {
        self.session(id)?;
        let all = self.store().session_descendants(id)?;
        Ok(all
            .into_iter()
            .filter(|one| closed || !one.closed)
            .collect())
    }

    /// The open sessions of other tasks that work for a session of task `name`, its closed ones
    /// included, however far down: those that putting it away closes when asked to
    /// ([`Core::task_done`]). Each is listed once, under the first of the task's sessions it is
    /// found under, in the order of [`Core::session_descendants`]. For a group's task, those
    /// of its members' sessions too, which are put away with it, and none of its members'.
    pub fn task_descendants_elsewhere(&self, project: &str, name: &str) -> Result<Vec<Descendant>> {
        let (project, task) = self.task(project, name)?;
        self.workers_of(&self.kin_of(&project, &task)?)
    }

    /// The open sessions of other tasks that work for one of `task`'s, as
    /// [`Core::task_descendants_elsewhere`] lists them.
    pub(crate) fn descendants_elsewhere(&self, task: &Task) -> Result<Vec<Descendant>> {
        let store = self.store();
        let mut under = Vec::new();
        for id in store.session_ids(task.id)? {
            under.extend(store.session_descendants(id)?);
        }
        let mut seen = HashSet::new();
        let elsewhere = |one: &Descendant| one.session.task_id != task.id && !one.closed;
        Ok(under
            .into_iter()
            .filter(|one| elsewhere(one) && seen.insert(one.session.id))
            .collect())
    }

    /// Has session `id` work for session `parent`, or with `None` for nobody, as the user
    /// chooses: its agent reports to that one, and the sidebar lists it under it. Refused for a
    /// closed session, and for a parent that is not another open session of the same
    /// repository, in a task that is not archived, or that works for `id` itself, however far
    /// up ([`Error::CannotWorkFor`]): who works for whom stays a tree.
    ///
    /// The change is recorded as [`AgentEvent::ParentChanged`] in session `id` and in the ones
    /// it worked for and works for now, whose agents are told who works with them along with
    /// their next message, and front ends are told to read the tree again.
    pub fn session_set_parent(&self, id: i64, parent: Option<i64>) -> Result<Session> {
        let child = self.session(id)?;
        if self.store().session_is_closed(id)? {
            return Err(Error::SessionClosed(id));
        }
        if child.parent == parent {
            return Ok(child);
        }
        if let Some(parent) = parent {
            self.may_work_for(&child, parent)?;
        }
        self.store().session_set_parent(id, parent)?;
        let previous = child.parent;
        let event = AgentEvent::ParentChanged {
            child: id,
            parent,
            previous,
        };
        let mut concerned = vec![id];
        concerned.extend(previous.filter(|previous| *previous != id));
        concerned.extend(parent);
        // One it worked for may have been deleted since.
        concerned.retain(|session| self.session(*session).is_ok());
        for session in concerned {
            self.live.note(&self.store, session, event.clone())?;
        }
        self.live.publish_apart(AgentEvent::TreeChanged);
        self.session(id)
    }

    /// Has session `id` work for session `parent` from its start, as one that `parent`'s agent
    /// starts from its shell with the command line does: checked as
    /// [`Core::session_set_parent`] checks it, and front ends are told, but no change is
    /// recorded. The agent of `parent` started it, and its own learns whom it works for as it
    /// starts. Once something was said in it, this is [`Core::session_set_parent`].
    ///
    /// It is that agent's doing, not the user's choice, so it is also held to what
    /// `spawn_session` is: refused unless `parent` may start a session with this one's role
    /// where it works, in `parent`'s task or a task of its own (`may_start`), and while as many
    /// work for it as may (`room_for_another`). Taken, the session counts as one that agent
    /// started, which it may close (`peer_close`).
    pub fn session_parent_from_start(&self, id: i64, parent: i64) -> Result<Session> {
        let child = self.session(id)?;
        if child.parent != Some(parent)
            && let Ok(starter) = self.session(parent)
        {
            let what = Starting::of(&starter, &child);
            self.may_start(&starter, child.role.as_deref(), what)?;
            self.room_for_another(parent)?;
        }
        let said = self.session_events(id)?;
        if said
            .iter()
            .any(|event| matches!(event, AgentEvent::UserMessage { .. }))
        {
            return self.session_set_parent(id, Some(parent));
        }
        if self.store().session_is_closed(id)? {
            return Err(Error::SessionClosed(id));
        }
        self.may_work_for(&child, parent)?;
        self.store().session_set_started_by(id, parent)?;
        self.live.publish_apart(AgentEvent::TreeChanged);
        self.session(id)
    }

    /// Puts session `to`, a new session that carries on the work of `from` on another account
    /// (`switching.rs`), in `from`'s place under the session `from` works for, and says which
    /// that is; `None`, with nothing changed, when `from` works for nobody. `to` works for it
    /// from its start, as a session its agent started does, and its agent learns so as it
    /// starts; it counts as started by whoever started `from`, so that the parent's agent may
    /// close and reopen it (`started_for` in `peers.rs`). `from` works for nobody from then on,
    /// recorded as [`AgentEvent::ParentChanged`] in it and in the parent, as any change is.
    /// Not checked as a choice of the user's is: the parent had `from` already.
    pub(crate) fn parent_handed_on(&self, from: &Session, to: i64) -> Result<Option<i64>> {
        let Some(parent) = from.parent.filter(|parent| *parent != from.id) else {
            return Ok(None);
        };
        self.store().session_hand_on_parent(from.id, to)?;
        let event = AgentEvent::ParentChanged {
            child: from.id,
            parent: None,
            previous: Some(parent),
        };
        // The parent may have been deleted since.
        let concerned = [from.id, parent].into_iter();
        for session in concerned.filter(|session| self.session(*session).is_ok()) {
            self.live.note(&self.store, session, event.clone())?;
        }
        self.live.publish_apart(AgentEvent::TreeChanged);
        Ok(Some(parent))
    }

    /// Refuses `parent` for `child` unless it is another open session of the same repository,
    /// in a task that is not archived, that does not work for `child`, however far up.
    fn may_work_for(&self, child: &Session, parent: i64) -> Result<()> {
        let refuse = |why: &str| Error::CannotWorkFor {
            child: child.id,
            parent,
            why: why.to_string(),
        };
        if parent == child.id {
            return Err(refuse("a session cannot work for itself"));
        }
        let Ok(boss) = self.session(parent) else {
            return Err(refuse("there is no such session"));
        };
        if self.store().session_is_closed(parent)? {
            return Err(refuse("it is closed"));
        }
        let (own, theirs) = (self.task_of(child)?, self.task_of(&boss)?);
        if own.project_id != theirs.project_id {
            return Err(refuse("it works in another repository"));
        }
        if theirs.archived {
            return Err(refuse("its task is archived"));
        }
        let store = self.store();
        let parent_of = |id: i64| store.session_by_id(id).ok().and_then(|found| found.parent);
        if reaches(parent, child.id, parent_of) {
            return Err(refuse(
                "it works for this session, directly or through others",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::sessions::Turn;

    /// A session of task 1 with nothing about it but its number and title.
    pub(crate) fn session(id: i64, title: &str) -> Session {
        Session {
            id,
            task_id: 1,
            agent: "claude".into(),
            title: title.into(),
            agent_session_id: None,
            model: None,
            supervision: crate::agent::Supervision::default(),
            effort: None,
            status: crate::sessions::SessionStatus::Idle,
            unread: false,
            parent: None,
            spawned: false,
            role: None,
            fast: false,
            mark: None,
            waits_for_setup: false,
            pinned: false,
            continue_at: None,
            background: crate::BackgroundCount::default(),
            highlight: None,
            snoozed_until: None,
            interactive: false,
            active_at: 0,
            status_since: None,
            account: None,
            compact_window: None,
            waits_on: None,
        }
    }

    #[test]
    fn a_chain_of_parents_is_followed_up_and_a_cycle_ends() {
        // 4 works for 3, 3 for 2, 2 for 1.
        let parents = HashMap::from([(4, 3), (3, 2), (2, 1)]);
        let parent_of = |id: i64| parents.get(&id).copied();
        assert!(reaches(4, 1, parent_of), "its parent's parent's parent");
        assert!(reaches(2, 2, parent_of), "itself");
        assert!(!reaches(2, 4, parent_of), "not down");
        let round = HashMap::from([(1, 2), (2, 1)]);
        assert!(
            reaches(1, 9, |id| round.get(&id).copied()),
            "a cycle written by hand is taken as reaching anything"
        );
    }

    #[test]
    fn an_agent_is_told_whom_it_works_for_and_who_works_for_it() {
        let nobody = Relations::default();
        assert_eq!(guidance(&nobody), None);
        assert!(note(&nobody).contains("You work for no other session now"));

        let relations = Relations {
            parent: Some((session(5, "Plan the login"), false)),
            children: vec![session(7, "Build the form"), session(8, "")],
        };
        let said = guidance(&relations).expect("someone works with it");
        assert!(said.starts_with(HEADING));
        assert!(said.contains("You work for session 5 (\"Plan the login\")"));
        assert!(said.contains("`send_message`"));
        assert!(said.contains(
            "Working for you: session 7 (\"Build the form\"), session 8 (\"untitled\")."
        ));

        assert_eq!(
            about(&session(9, ""), &relations).as_deref(),
            Some(
                "(Session 9 works for session 5 (\"Plan the login\"). Working for it: session 7 \
                 (\"Build the form\"), session 8 (\"untitled\").)"
            )
        );
        assert_eq!(about(&session(9, ""), &nobody), None);
        let reviewer = Session {
            role: Some("reviewer".into()),
            ..session(9, "")
        };
        assert_eq!(
            about(&reviewer, &nobody).as_deref(),
            Some("(Session 9's role is reviewer.)")
        );
        let planner = Relations {
            parent: Some((
                Session {
                    role: Some("architect".into()),
                    ..session(5, "Shape it")
                },
                false,
            )),
            children: vec![],
        };
        assert!(
            guidance(&planner)
                .expect("works for one")
                .contains("session 5 (\"Shape it\", architect)")
        );

        let orphan = Relations {
            parent: Some((session(5, "Plan the login"), true)),
            children: vec![],
        };
        let said = note(&orphan);
        assert!(said.starts_with("<sessions>\n") && said.ends_with("\n</sessions>"));
        assert!(said.contains("which is closed now: report to the user instead"));
        assert!(!said.contains("Working for you"));
    }

    #[test]
    fn a_task_s_sessions_are_listed_each_under_the_one_it_works_for() {
        let with = |id: i64, parent: Option<i64>| Session {
            parent,
            ..session(id, "")
        };
        // 3 and 4 work for 1, 5 for 3, 6 for one elsewhere, and 7 for itself.
        let sessions = [
            with(1, None),
            with(2, None),
            with(3, Some(1)),
            with(4, Some(1)),
            with(5, Some(3)),
            with(6, Some(99)),
            with(7, Some(7)),
        ];
        let listed: Vec<(i64, usize)> = nested_sessions(&sessions)
            .into_iter()
            .map(|(session, depth)| (session.id, depth))
            .collect();
        assert_eq!(
            listed,
            [(1, 0), (3, 1), (5, 2), (4, 1), (2, 0), (6, 0), (7, 0)]
        );
    }

    #[test]
    fn a_change_is_told_once_with_the_next_message() {
        let changed = AgentEvent::ParentChanged {
            child: 2,
            parent: Some(1),
            previous: None,
        };
        let message = AgentEvent::UserMessage {
            text: "go on".into(),
            remote: false,
            outside: false,
            at_reset: false,
            after_error: false,
            from_session: None,
            scheduled: None,
            watched: None,
            pull_fix: None,
        };
        let renamed = AgentEvent::Renamed {
            title: "Fix it".into(),
        };
        assert!(
            regrouped(std::slice::from_ref(&changed), &Brought::default()),
            "before the first message"
        );
        assert!(regrouped(
            &[message.clone(), changed.clone(), renamed],
            &Brought::default()
        ));
        assert!(
            !regrouped(&[changed.clone(), message.clone()], &Brought::default()),
            "told with that message"
        );
        assert!(!regrouped(&[], &Brought::default()));
        // Not with a command, which goes alone.
        let commands = [message.clone(), changed.clone(), message.clone()];
        let brought = Brought::by(&commands, |_| Turn::Command);
        assert!(regrouped(&commands, &brought));
    }
}
