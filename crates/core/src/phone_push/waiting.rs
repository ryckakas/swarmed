//! What waits for the user, as a phone is told it.
//!
//! - **What makes a sound here is told there, and nothing else.** The inbox says what waits
//!   (`inbox.rs`), without what is snoozed and what an architect decides. Of that, the rules of the
//!   notices decide (`notices.rs`): notices on, the kind's level the one with sound, the repository
//!   not muted, and a session that reports to another one not finished for the user.
//! - **In the order a phone shows it:** what needs the user, what failed, what is finished, and of
//!   each the newest first.
//! - **Known again by its session, its kind and since when it waits** ([`Told`]). A request and an
//!   error wait since the status changed (`session_times.rs`), which looking at the session does not
//!   move, and an answer since it came. So what is asked again later is something new, and what the
//!   user only looked at is not.
//! - **Names, a kind and a time are all of it.** Nothing here reads a conversation. A session that has
//!   no title of its own is called by the beginning of its first message, as everywhere.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use swarmed_protocol::{Waiting, WaitingKind};

use crate::error::Result;
use crate::inbox::{Inbox, InboxItem, InboxKind};
use crate::notices::{NoticeKind, muted, sounds};
use crate::store::{Project, Task};
use crate::{Core, Session};

/// One session that waits, by all that tells it from the same session at another time.
///
/// It is stored for each phone, so fields are only added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) struct Told {
    session: i64,
    kind: WaitingKind,
    since: i64,
}

impl Told {
    pub(super) const fn of(waiting: &Waiting) -> Self {
        Self {
            session: waiting.session,
            kind: waiting.kind,
            since: waiting.since,
        }
    }

    /// Whether the session waits only because it is done.
    pub(super) const fn is_finished(&self) -> bool {
        matches!(self.kind, WaitingKind::Finished)
    }
}

/// What waits at one moment.
#[derive(Debug, Default)]
pub(super) struct NowWaiting {
    /// All that waits for the user, whether a phone is told or not.
    pub(super) all: HashSet<Told>,
    /// What phones are told, in its order.
    told: Vec<Waiting>,
    /// When a snoozed session wakes that would wait, in seconds since 1970.
    pub(super) wakes_at: Option<i64>,
}

impl NowWaiting {
    /// What a phone is told on which these kinds are off.
    pub(super) fn without(&self, off: &BTreeSet<WaitingKind>) -> Vec<Waiting> {
        let on = |waiting: &&Waiting| !off.contains(&waiting.kind);
        self.told.iter().filter(on).cloned().collect()
    }
}

/// A session with all that is asked of it here.
struct Placed<'a> {
    session: &'a Session,
    task: &'a Task,
    project: &'a Project,
}

/// Why a phone is told of a session that the inbox lists as `kind`.
const fn told_as(kind: InboxKind) -> Option<(WaitingKind, NoticeKind)> {
    match kind {
        InboxKind::NeedsYou => Some((WaitingKind::NeedsYou, NoticeKind::NeedsYou)),
        InboxKind::Failed => Some((WaitingKind::Failed, NoticeKind::Failed)),
        InboxKind::Unread => Some((WaitingKind::Finished, NoticeKind::Finished)),
        InboxKind::Works | InboxKind::InBackground => None,
    }
}

/// What a phone is told of `item`, whose session has this place, and as which notice, or none if it
/// does not wait for the user.
fn as_told(
    item: &InboxItem,
    placed: &Placed<'_>,
    changed: &HashMap<i64, i64>,
) -> Option<(Waiting, NoticeKind)> {
    let (kind, notice) = told_as(item.kind)?;
    let waiting = Waiting {
        session: item.session_id,
        title: item.title.clone(),
        repository: (!placed.project.chats).then(|| item.project.clone()),
        task: placed.task.name.clone(),
        kind,
        since: since(item, kind, changed),
        quiet: false,
    };
    Some((waiting, notice))
}

/// Since when `item` waits, by when each session's status last changed.
fn since(item: &InboxItem, kind: WaitingKind, changed: &HashMap<i64, i64>) -> i64 {
    let changed = changed.get(&item.session_id).copied();
    match kind {
        WaitingKind::NeedsYou | WaitingKind::Failed => changed.unwrap_or(item.since),
        WaitingKind::Finished => item.since,
    }
}

impl Core {
    /// What waits at `now`, in seconds since 1970.
    pub(super) fn waiting_for_phones(&self, now: i64) -> Result<NowWaiting> {
        let settings = self.settings()?;
        let (projects, tasks, sessions, changed) = {
            let store = self.store();
            (
                store.projects()?,
                store.tasks_all()?,
                store.sessions_all()?,
                store.sessions_waiting_since()?,
            )
        };
        let inbox = Inbox::of(&projects, &tasks, &sessions, settings.style, now);
        let placed = by_session(&projects, &tasks, &sessions);
        let mut waits = NowWaiting {
            wakes_at: inbox.wakes_at,
            ..NowWaiting::default()
        };
        let each = inbox.waits.iter().filter_map(|item| {
            let placed = placed.get(&item.session_id)?;
            Some((placed, as_told(item, placed, &changed)?))
        });
        for (placed, (waiting, notice)) in each {
            waits.all.insert(Told::of(&waiting));
            let heard = sounds(&settings, notice) && !muted(Some(placed.project));
            let told = heard && !self.finished_for_another(placed.session, waiting.kind)?;
            waits.told.extend(told.then_some(waiting));
        }
        let shown = |waiting: &Waiting| (waiting.kind, Reverse((waiting.since, waiting.session)));
        waits.told.sort_by_key(shown);
        Ok(waits)
    }

    /// Whether `session` waits only because it finished, and reports that to another session.
    fn finished_for_another(&self, session: &Session, kind: WaitingKind) -> Result<bool> {
        Ok(kind == WaitingKind::Finished && self.reports_to_a_session(session)?)
    }
}

/// Each of the sessions with its task and its repository, by its id.
fn by_session<'a>(
    projects: &'a [Project],
    tasks: &'a [Task],
    sessions: &'a [Session],
) -> HashMap<i64, Placed<'a>> {
    let projects: HashMap<i64, &Project> = projects.iter().map(|one| (one.id, one)).collect();
    let tasks: HashMap<i64, &Task> = tasks.iter().map(|one| (one.id, one)).collect();
    let placed = |session: &'a Session| {
        let task = *tasks.get(&session.task_id)?;
        let project = *projects.get(&task.project_id)?;
        let placed = Placed {
            session,
            task,
            project,
        };
        Some((session.id, placed))
    };
    sessions.iter().filter_map(placed).collect()
}
