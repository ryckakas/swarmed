//! Checkpoints: the worktree's files as a git tree before each message goes to the agent and
//! when its turn ends, kept outside the repository, so that what one turn changed can be shown
//! on its own (#363).
//!
//! The trees and their objects are in a store of the task's own under the data directory
//! ([`Paths::checkpoints`]); a row of the `checkpoints` table names each, with the session,
//! the message's number (counted as a fork counts them) and its side. Nothing is written into
//! the repository. Each session keeps the latest [`KEPT_TURNS`] turns; the objects only older
//! ones needed are pruned on a thread of their own. A chat has no repository and no
//! checkpoints.
//!
//! A group's task's session works in a folder holding a worktree of each member (`groups.rs`),
//! so each of its checkpoints is a tree of every member, all taken at once and kept only if
//! every one was: the turn's row in `checkpoints` keeps its words, time and side with no tree,
//! and each member's tree is a row of `checkpoint_members`, in a store of the group's task's
//! own for that member ([`Paths::group_checkpoints`]), never the member's own, which a Swarmed
//! that knows nothing of these rows would prune. What such a turn changed is every member's,
//! each path after its member's folder (`web/src/x.ts`), and a path is read from the member its
//! folder names. Who else was at work beside a turn counts the sessions that could write into
//! the same worktrees (`Core::writers_of`): a member's group's task's, a group's task's
//! members', never a member's siblings'.
//!
//! Who wrote each line a task's diff adds, a turn of one of its sessions or the time between
//! turns, is read from the same checkpoints ([`authors`]): nothing more is recorded for it.

mod authors;
mod trees;

pub(crate) use trees::{
    Left, Restoring, Stopped, blob, blob_into, commits_since, entry, restore_all,
};

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;

use crate::changes::{FileChange, FileDiff, stays_inside};
use crate::error::{Error, Result};
use crate::sessions::{Live, is_busy_status, title_from};
use crate::store::{Store, Task};
use crate::versions::VersionSide;
use crate::{Core, Paths, groups, lock};

pub use authors::{AuthorRun, AuthorTurn, LineAuthor, LineAuthors, TurnRef, annotated};
pub use trees::{MAX_UNTRACKED_BYTES, SkippedFile};

/// How many turns of each session keep their checkpoints: the latest ones.
pub const KEPT_TURNS: usize = 50;

/// Which end of a turn a checkpoint was taken at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Side {
    /// Before the message that began the turn went to the agent.
    Before,
    /// When the turn ended.
    After,
}

impl Side {
    fn as_str(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::After => "after",
        }
    }
}

/// One checkpoint as the table keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Checkpoint {
    session: i64,
    message: usize,
    side: Side,
    /// The tree; empty for a group's task's, whose trees are its members'.
    tree: String,
    skipped: Vec<SkippedFile>,
    /// The commit the worktree was on; `None` on a branch with no commits yet, and for a
    /// checkpoint from before this was kept.
    head: Option<String>,
    /// The start of the message, kept with its `before`.
    words: String,
    at_ms: i64,
}

/// One worktree's part of a checkpoint: a task's own, or a member's of a group's task's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Part {
    /// The tree.
    pub(crate) tree: String,
    /// The files left out of it.
    pub(crate) skipped: Vec<SkippedFile>,
    /// The commit the worktree was on, if that was kept.
    pub(crate) head: Option<String>,
}

/// One turn of a session: a message sent to its agent, and what came of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Turn {
    /// The message that began it, by its number in the session: counting from 0 every message
    /// sent into it, as a fork counts them.
    pub message: usize,
    /// The start of that message.
    pub words: String,
    /// When the message went, in milliseconds since 1970.
    pub at_ms: i64,
    /// Whether its end was recorded. Without one, its changes are counted up to now: it is
    /// under way, or its agent went without ending it.
    pub ended: bool,
    /// The titles of the other sessions that were at work while it was and could write into
    /// the same worktrees: of its task, of a member's group's task, and of a group's task's
    /// members, never of a member's siblings. What they changed meanwhile is in its changes
    /// too: a checkpoint cannot tell who wrote a file.
    pub beside: Vec<String>,
}

/// What one turn changed in the worktree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TurnChanges {
    /// The files that differ from where the turn began to where it ended, sorted by path: for
    /// a group's task's session, every member's, each path after its member's folder.
    pub files: Vec<FileChange>,
    /// Files git does not track that were too large to keep, at either end: what became of
    /// them is not known.
    pub skipped: Vec<SkippedFile>,
    /// Whether the turn's end was recorded; without one, this is up to now.
    pub ended: bool,
}

/// What this process knows of the turns under way, and of the stores being pruned.
#[derive(Debug, Default)]
pub(crate) struct Checkpoints {
    /// The message whose turn each session is in, for a turn that has its `before`.
    under_way: Mutex<std::collections::HashMap<i64, usize>>,
    /// The stores being pruned now.
    pruning: Arc<Mutex<HashSet<PathBuf>>>,
}

impl Checkpoints {
    /// Forgets the turn session `id` was in: its agent went without ending it.
    pub(crate) fn forget(&self, id: i64) {
        lock(&self.under_way).remove(&id);
    }
}

/// Where one worktree's trees of a session's checkpoints are taken and kept.
#[derive(Debug, Clone)]
pub(crate) struct Place {
    /// The task whose worktree it is: the session's own, or a member of its group's task.
    pub(crate) task: i64,
    /// The worktree.
    pub(crate) worktree: PathBuf,
    /// The store its trees are kept in.
    pub(crate) store: PathBuf,
    /// A member's folder in its group's task's folder, which its files' paths are said after;
    /// `None` for a task's own worktree.
    pub(crate) folder: Option<String>,
}

impl Place {
    /// The member task a rewind's row names, `None` for a task's own worktree.
    pub(crate) fn member(&self) -> Option<i64> {
        self.folder.is_some().then_some(self.task)
    }
}

/// Where a session's checkpoints are taken and kept: one place for a task's session, one per
/// member, in the group's order, for a group's task's.
#[derive(Debug, Clone)]
pub(crate) struct Places {
    /// The group's task, for a group's task's session.
    pub(crate) group: Option<i64>,
    /// Each worktree's place.
    pub(crate) each: Vec<Place>,
}

/// The places of `task`'s sessions' checkpoints: nothing for a chat's, which has no
/// repository, nor for a group's task none of whose members is left.
fn places_of(store: &Store, paths: &Paths, task: &Task) -> Result<Option<Places>> {
    let Some(project) = store.project_by_id(task.project_id)? else {
        return Ok(None);
    };
    if !project.group {
        let own = Place {
            task: task.id,
            worktree: task.worktree_path.clone(),
            store: paths.checkpoints(task.id),
            folder: None,
        };
        let places = Places {
            group: None,
            each: vec![own],
        };
        return Ok(project.has_repository().then_some(places));
    }
    let mut each = vec![];
    let members = store.tasks_of_group(task.id)?;
    for member in members.into_iter().filter(|member| !member.archived) {
        let repository = store.project_by_id(member.project_id)?;
        let repository = repository.map_or_default(|repository| repository.name);
        each.push(Place {
            task: member.id,
            store: paths.group_checkpoints(task.id, member.id),
            folder: Some(groups::folder_of(&member, &repository)),
            worktree: member.worktree_path,
        });
    }
    let group = Some(task.id);
    Ok((!each.is_empty()).then_some(Places { group, each }))
}

/// Session `id`'s places, or nothing for a chat's, which has no repository.
fn place(store: &Mutex<Store>, paths: &Paths, id: i64) -> Option<Places> {
    let store = lock(store);
    let session = store.session_by_id(id).ok()?;
    let task = store.task_by_id(session.task_id).ok()??;
    places_of(&store, paths, &task).ok()?
}

/// Every one of `places`' worktrees as a tree now, all at once: none if any cannot be taken.
fn take_all(places: &Places) -> Result<Vec<trees::Taken>> {
    if let [one] = places.each.as_slice() {
        return Ok(vec![trees::take(&one.worktree, &one.store)?]);
    }
    std::thread::scope(|scope| {
        // Every one begun before any is waited for.
        let mut taking = Vec::with_capacity(places.each.len());
        for place in &places.each {
            taking.push(scope.spawn(|| trees::take(&place.worktree, &place.store)));
        }
        let lost = || {
            Err(Error::Io(std::io::Error::other(
                "a checkpoint was not taken",
            )))
        };
        taking
            .into_iter()
            .map(|taken| taken.join().unwrap_or_else(|_| lost()))
            .collect()
    })
}

/// What a checkpoint taken at `places` keeps: the turn's row, with the tree for a task's
/// session, and each member's tree, by its task, for a group's task's.
fn kept(
    (id, message, side): (i64, usize, Side),
    places: &Places,
    taken: Vec<trees::Taken>,
    words: String,
) -> (Checkpoint, u64, Vec<(i64, Part)>) {
    let took_ms = taken.iter().map(|taken| taken.took_ms).max().unwrap_or(0);
    let mut trees: Vec<(i64, Part)> = (places.each.iter())
        .zip(taken)
        .map(|(place, taken)| {
            let tree = Part {
                tree: taken.tree,
                skipped: taken.skipped,
                head: taken.head,
            };
            (place.task, tree)
        })
        .collect();
    let own = match (places.group, trees.as_slice()) {
        (None, [_]) => trees.pop().map(|(_, tree)| tree),
        _ => None,
    };
    let own = own.unwrap_or(Part {
        tree: String::new(),
        skipped: vec![],
        head: None,
    });
    let checkpoint = Checkpoint {
        session: id,
        message,
        side,
        tree: own.tree,
        skipped: own.skipped,
        head: own.head,
        words,
        at_ms: now_ms(),
    };
    (checkpoint, took_ms, trees)
}

/// The worktree as it stands before message number `message` of session `id`, whose text is
/// `text`, goes to its agent: called once the message is recorded, and finished before it
/// goes, so that nothing the agent writes is in it. A checkpoint that cannot be taken keeps
/// no message back: that turn is only not listed.
pub(crate) fn before_message(
    (store, live, paths): (&Mutex<Store>, &Live, &Paths),
    id: i64,
    (message, text): (usize, &str),
) {
    live.checkpoints.forget(id);
    let Some(places) = place(store, paths, id) else {
        return;
    };
    let Ok(taken) = take_all(&places) else {
        return;
    };
    let side = (id, message, Side::Before);
    let (checkpoint, took_ms, members) = kept(side, &places, taken, title_from(text));
    if lock(store)
        .checkpoint_keep(&checkpoint, took_ms, &members)
        .is_err()
    {
        return;
    }
    lock(&live.checkpoints.under_way).insert(id, message);
    let dropped = lock(store).checkpoints_drop_old(id, KEPT_TURNS);
    if dropped.is_ok_and(|dropped| dropped > 0) {
        prune_later(store, &live.checkpoints, &places);
    }
}

/// The worktree as it stands when session `id`'s turn ends, for the turn whose `before` this
/// process took. Called before the end is told, so that a message sent at once does not begin
/// its turn before this one's end is kept.
pub(crate) fn after_turn((store, live, paths): (&Mutex<Store>, &Live, &Paths), id: i64) {
    let Some(message) = lock(&live.checkpoints.under_way).remove(&id) else {
        return;
    };
    let Some(places) = place(store, paths, id) else {
        return;
    };
    let Ok(taken) = take_all(&places) else {
        return;
    };
    let side = (id, message, Side::After);
    let (checkpoint, took_ms, members) = kept(side, &places, taken, String::new());
    lock(store)
        .checkpoint_keep(&checkpoint, took_ms, &members)
        .ok();
}

/// What differs in the worktree from how it is now to tree `to`, a checkpoint of it: what
/// taking its files back to `to` would change. Untracked files too large to keep are left out,
/// as taking files back leaves them.
pub(crate) fn changed_since(worktree: &Path, store: &Path, to: &str) -> Result<Vec<FileChange>> {
    trees::not_mid_operation(worktree)?;
    let now = trees::take(worktree, store)?;
    let files = trees::changed(worktree, store, (&now.tree, to))?;
    let left_out: HashSet<&str> = now.skipped.iter().map(|file| file.path.as_str()).collect();
    Ok(files
        .into_iter()
        .filter(|file| !left_out.contains(file.path.as_str()))
        .collect())
}

/// `file` as a group's task's session lists it: its path after `folder`, its member's.
pub(crate) fn in_folder(folder: Option<&str>, file: FileChange) -> FileChange {
    match folder {
        Some(folder) => FileChange {
            path: format!("{folder}/{}", file.path),
            ..file
        },
        None => file,
    }
}

/// Deletes, on a thread of its own for each store of `places`, the objects no kept checkpoint
/// needs. One prune per store at a time; one asked for meanwhile is left to the next turn.
fn prune_later(store: &Mutex<Store>, checkpoints: &Checkpoints, places: &Places) {
    for place in &places.each {
        let keep = match places.group {
            Some(group) => lock(store).checkpoint_member_trees(group, place.task),
            None => lock(store).checkpoint_trees(place.task),
        };
        let Ok(keep) = keep else {
            continue;
        };
        let pruning = Arc::clone(&checkpoints.pruning);
        if !lock(&pruning).insert(place.store.clone()) {
            continue;
        }
        let place = place.clone();
        std::thread::spawn(move || {
            trees::prune(&place.worktree, &place.store, &keep).ok();
            lock(&pruning).remove(&place.store);
        });
    }
}

fn now_ms() -> i64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

/// Where one turn began and ended, as checkpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span<'a> {
    before: &'a Checkpoint,
    /// Its `after`, or else the next turn's `before`, or nothing: it has no end yet.
    end: Option<&'a Checkpoint>,
}

/// The turns of one session's `checkpoints`, sorted by message, each with its end.
fn spans(checkpoints: &[Checkpoint]) -> Vec<Span<'_>> {
    let starts: Vec<&Checkpoint> = checkpoints
        .iter()
        .filter(|checkpoint| checkpoint.side == Side::Before)
        .collect();
    let after = |message: usize| {
        checkpoints
            .iter()
            .find(|checkpoint| checkpoint.side == Side::After && checkpoint.message == message)
    };
    starts
        .iter()
        .enumerate()
        .map(|(at, before)| Span {
            before,
            end: after(before.message).or_else(|| starts.get(at + 1).copied()),
        })
        .collect()
}

/// When `span` began and ended, in milliseconds since 1970: a turn with no end lasts until
/// `now` if its session is still at work, and is over the moment it began if not.
fn interval(span: &Span<'_>, at_work: bool, now: i64) -> (i64, i64) {
    let start = span.before.at_ms;
    let end = span
        .end
        .map_or(if at_work { now } else { start }, |end| end.at_ms);
    (start, end.max(start))
}

/// Whether two stretches of time share a moment. Ones that only touch do not.
fn overlap(a: (i64, i64), b: (i64, i64)) -> bool {
    a.0 < b.1 && b.0 < a.1
}

/// The other sessions of the task, each with its title, whether it is at work now, and when
/// its turns were.
struct Others(Vec<(String, Vec<(i64, i64)>)>);

impl Others {
    /// The titles of those at work at some moment of `during`.
    fn beside(&self, during: (i64, i64)) -> Vec<String> {
        self.0
            .iter()
            .filter(|(_, turns)| turns.iter().any(|turn| overlap(*turn, during)))
            .map(|(title, _)| title.clone())
            .collect()
    }
}

impl Core {
    /// The turns of session `id` whose checkpoints are kept, oldest first: the latest
    /// [`KEPT_TURNS`]. A chat's session has none. What each names beside it are the sessions
    /// that could write into the same worktrees (`writers_of`): for a member's session, its own
    /// task's and its group's task's, never a sibling member's.
    pub fn session_turns(&self, id: i64) -> Result<Vec<Turn>> {
        let session = self.session(id)?;
        let Some(task) = self.store().task_by_id(session.task_id)? else {
            return Ok(vec![]);
        };
        let mut by_session = BTreeMap::new();
        for (writer, _) in self.writers_of(&task)? {
            by_session.extend(self.store().checkpoints_of_task(writer.id)?);
        }
        let own = by_session.remove(&id).unwrap_or_default();
        let now = now_ms();
        let others = self.others(by_session, now);
        Ok(spans(&own)
            .iter()
            .map(|span| Turn {
                message: span.before.message,
                words: span.before.words.clone(),
                at_ms: span.before.at_ms,
                ended: span.end.is_some(),
                beside: others.beside(interval(span, true, now)),
            })
            .collect())
    }

    /// The other sessions of a task, from their checkpoints. One deleted meanwhile is left out.
    fn others(&self, by_session: BTreeMap<i64, Vec<Checkpoint>>, now: i64) -> Others {
        let other = |(id, checkpoints): (i64, Vec<Checkpoint>)| {
            let session = self.store().session_by_id(id).ok()?;
            let at_work = is_busy_status(session.status);
            let turns = spans(&checkpoints)
                .iter()
                .map(|span| interval(span, at_work, now))
                .collect();
            Some((session.title, turns))
        };
        Others(by_session.into_iter().filter_map(other).collect())
    }

    /// What turn `message` of session `id` changed in the worktree, or in every member's for a
    /// group's task's session. A turn with no end yet is compared with the worktree as it is
    /// now.
    pub async fn session_turn_changes(&self, id: i64, message: usize) -> Result<TurnChanges> {
        let ends = self.turn_ends(id, message)?;
        blocking(move || all_changes(&ends)).await
    }

    /// How one file changed in turn `message` of session `id`, as a unified diff. For a group's
    /// task's session, `path` is after its member's folder, as its changes list it.
    pub async fn session_turn_diff(&self, id: i64, message: usize, path: &str) -> Result<FileDiff> {
        if !stays_inside(path) {
            return Err(Error::PathOutsideWorktree(path.to_string()));
        }
        let (ends, path) = in_member(self.turn_ends(id, message)?, path)?;
        // Whether git ignores the file is the worktree's to say: the member's, by its path there.
        let (worktree, inner) = (ends.worktree.clone(), path.clone());
        let text = blocking(move || {
            let (to, _) = ends.end()?;
            let named = (ends.folder.as_deref(), path.as_str());
            trees::diff(&ends.worktree, &ends.store, (&ends.from, &to), named)
        })
        .await?;
        Ok(FileDiff::of(&worktree, &inner, text).await)
    }

    /// Runs `read` off the runtime on the tree turn `message` of session `id` began at, for
    /// [`VersionSide::Old`], or ended at, with the worktree and the store to read it from and
    /// `path` in that worktree: for a group's task's session, `path` names its member by its
    /// folder, and `read` is given it without. A turn with no end is read from the worktree as
    /// it is now, as [`Core::session_turn_diff`] compares it.
    pub(crate) async fn turn_tree_read<T: Send + 'static>(
        &self,
        (id, message): (i64, usize),
        path: &str,
        side: VersionSide,
        read: impl FnOnce(&Path, &Path, &str, &str) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (ends, path) = in_member(self.turn_ends(id, message)?, path)?;
        blocking(move || {
            let tree = match side {
                VersionSide::Old => ends.from.clone(),
                VersionSide::New => ends.end()?.0,
            };
            read(&ends.worktree, &ends.store, &tree, &path)
        })
        .await
    }

    /// Where turn `message` of session `id` began and ended: in its task's worktree, or in each
    /// member's, in the group's order.
    fn turn_ends(&self, id: i64, message: usize) -> Result<Vec<Ends>> {
        let session = self.session(id)?;
        let not_kept = || Error::TurnNotKept {
            session: id,
            message,
        };
        let store = self.store();
        let task = store.task_by_id(session.task_id)?.ok_or_else(not_kept)?;
        let places = places_of(&store, &self.paths, &task)?.ok_or_else(not_kept)?;
        let checkpoints = store
            .checkpoints_of_task(task.id)?
            .remove(&id)
            .unwrap_or_default();
        let spans = spans(&checkpoints);
        let span = spans
            .iter()
            .find(|span| span.before.message == message)
            .ok_or_else(not_kept)?;
        let group = places.group.is_some();
        let tree = |checkpoint: &Checkpoint, place: &Place| {
            let found = tree_at(&store, group, checkpoint, place.task)?;
            found.ok_or_else(not_kept)
        };
        let mut ends = Vec::with_capacity(places.each.len());
        for place in places.each {
            let from = tree(span.before, &place)?;
            let to = span.end.map(|end| tree(end, &place)).transpose()?;
            let mut skipped = from.skipped;
            skipped.extend(to.iter().flat_map(|to| to.skipped.iter().cloned()));
            ends.push(Ends {
                worktree: place.worktree,
                store: place.store,
                folder: place.folder,
                from: from.tree,
                to: to.map(|to| to.tree),
                skipped,
            });
        }
        Ok(ends)
    }

    /// Where every worktree of session `id` was before its message `message` went to its agent,
    /// each place with its tree and commit: one for a task's session, every member's for a group's
    /// task's. `None` unless every one of them was kept.
    pub(crate) fn checkpoint_before(&self, id: i64, message: usize) -> Result<Option<Vec<Before>>> {
        let session = self.session(id)?;
        let store = self.store();
        let Some(task) = store.task_by_id(session.task_id)? else {
            return Ok(None);
        };
        let Some(places) = places_of(&store, &self.paths, &task)? else {
            return Ok(None);
        };
        let own = store
            .checkpoints_of_task(task.id)?
            .remove(&id)
            .unwrap_or_default();
        let before = own
            .into_iter()
            .find(|checkpoint| checkpoint.side == Side::Before && checkpoint.message == message);
        let Some(before) = before else {
            return Ok(None);
        };
        let group = places.group.is_some();
        let found = (places.each.into_iter())
            .map(|place| {
                let part = tree_at(&store, group, &before, place.task)?;
                Ok(part.map(|part| Before { place, part }))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(found.into_iter().collect())
    }

    /// The places of `task`'s sessions' checkpoints: none for a chat.
    pub(crate) fn checkpoint_places(&self, task: &Task) -> Result<Option<Places>> {
        places_of(&self.store(), &self.paths, task)
    }

    /// Deletes a task's checkpoints, its store and its rows: the task is going. A group's
    /// task's store holds one for each member's worktree, which go with it.
    pub(crate) fn forget_checkpoints(&self, task: i64) -> Result<()> {
        self.store().checkpoints_forget_task(task)?;
        match std::fs::remove_dir_all(self.paths.checkpoints(task)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }
}

/// One worktree as it was before a message, where its checkpoints are.
#[derive(Debug, Clone)]
pub(crate) struct Before {
    /// Where its checkpoints are.
    pub(crate) place: Place,
    /// What it held.
    pub(crate) part: Part,
}

/// `checkpoint`'s tree of the worktree of task `task`: its own for a task's session, the row of
/// that member for a group's task's session (`group`). `None` if it was not kept.
fn tree_at(store: &Store, group: bool, checkpoint: &Checkpoint, task: i64) -> Result<Option<Part>> {
    if group {
        return store.member_tree(checkpoint, task);
    }
    Ok(Some(Part {
        tree: checkpoint.tree.clone(),
        skipped: checkpoint.skipped.clone(),
        head: checkpoint.head.clone(),
    }))
}

/// What a turn changed in every worktree of `ends`, each path after its member's folder for a
/// group's task's session.
fn all_changes(ends: &[Ends]) -> Result<TurnChanges> {
    let (mut files, mut skipped) = (vec![], vec![]);
    for one in ends {
        let (changed, left_out) = one.changes()?;
        let folder = one.folder.as_deref();
        files.extend(changed.into_iter().map(|file| in_folder(folder, file)));
        skipped.extend(left_out.into_iter().map(|file| SkippedFile {
            path: in_folder_path(folder, &file.path),
            bytes: file.bytes,
        }));
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(TurnChanges {
        files,
        skipped: once_each(skipped),
        ended: ends.iter().all(|one| one.to.is_some()),
    })
}

/// `path` as a group's task's session lists it: after `folder`, its member's.
fn in_folder_path(folder: Option<&str>, path: &str) -> String {
    match folder {
        Some(folder) => format!("{folder}/{path}"),
        None => path.to_string(),
    }
}

/// The one of `ends` that `path` is in, with `path` in its worktree: the only one, for a task's
/// session; the member whose folder begins it, for a group's task's. A path under no member's
/// folder is refused as outside the worktree.
fn in_member(ends: Vec<Ends>, path: &str) -> Result<(Ends, String)> {
    let folders: Vec<Option<&str>> = ends.iter().map(|one| one.folder.as_deref()).collect();
    let outside = || Error::PathOutsideWorktree(path.to_string());
    let (at, inner) = split_member(&folders, path).ok_or_else(outside)?;
    let inner = inner.to_string();
    let one = ends.into_iter().nth(at).ok_or_else(outside)?;
    Ok((one, inner))
}

/// Which of `folders` `path` is in, by its place, with the path inside it: a lone `None` is a
/// task's own worktree, which holds every path; otherwise the folder that begins the path.
fn split_member<'a>(folders: &[Option<&str>], path: &'a str) -> Option<(usize, &'a str)> {
    if let [None] = folders {
        return Some((0, path));
    }
    let (folder, inner) = path.split_once('/')?;
    let at = folders.iter().position(|named| *named == Some(folder))?;
    (!inner.is_empty()).then_some((at, inner))
}

/// Where one turn began and ended in one worktree, with where to read them.
struct Ends {
    worktree: PathBuf,
    store: PathBuf,
    /// Its member's folder, for a group's task's session.
    folder: Option<String>,
    from: String,
    /// Where it ended; nothing if it has not, as far as is known.
    to: Option<String>,
    skipped: Vec<SkippedFile>,
}

impl Ends {
    /// The tree the turn ended at, with what was left out of it: the worktree as it is now
    /// for a turn with no end, which is not kept.
    fn end(&self) -> Result<(String, Vec<SkippedFile>)> {
        match &self.to {
            Some(tree) => Ok((tree.clone(), vec![])),
            None => trees::take(&self.worktree, &self.store).map(|now| (now.tree, now.skipped)),
        }
    }

    /// The files the turn changed in this worktree, by their paths in it, and those left out at
    /// either end, which are not among them.
    fn changes(&self) -> Result<(Vec<FileChange>, Vec<SkippedFile>)> {
        let (to, mut skipped) = self.end()?;
        let files = trees::changed(&self.worktree, &self.store, (&self.from, &to))?;
        skipped.extend(self.skipped.iter().cloned());
        let skipped = once_each(skipped);
        let left_out: HashSet<&str> = skipped.iter().map(|file| file.path.as_str()).collect();
        let files = files
            .into_iter()
            .filter(|file| !left_out.contains(file.path.as_str()))
            .collect();
        Ok((files, skipped))
    }
}

/// `files` with each path once, the largest size kept, sorted by path.
fn once_each(files: Vec<SkippedFile>) -> Vec<SkippedFile> {
    let mut by_path: BTreeMap<String, u64> = BTreeMap::new();
    for file in files {
        let bytes = by_path.entry(file.path).or_default();
        *bytes = (*bytes).max(file.bytes);
    }
    by_path
        .into_iter()
        .map(|(path, bytes)| SkippedFile { path, bytes })
        .collect()
}

/// Runs `work`, which waits on git, where it holds up no task of the runtime.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| Error::Io(std::io::Error::other(error)))?
}

impl Store {
    /// Keeps a checkpoint, in place of one of the same session, message and side, with
    /// `members`, each member's tree by its task for a group's task's session, all together.
    fn checkpoint_keep(
        &self,
        checkpoint: &Checkpoint,
        took_ms: u64,
        members: &[(i64, Part)],
    ) -> Result<()> {
        let held = self.conn.unchecked_transaction()?;
        let message = i64::try_from(checkpoint.message).unwrap_or(i64::MAX);
        let side = checkpoint.side.as_str();
        held.execute(
            "INSERT OR REPLACE INTO checkpoints \
             (session_id, message, side, tree, skipped, words, took_ms, at_ms, head) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                checkpoint.session,
                message,
                side,
                checkpoint.tree,
                serde_json::to_string(&checkpoint.skipped)?,
                checkpoint.words,
                i64::try_from(took_ms).unwrap_or(i64::MAX),
                checkpoint.at_ms,
                checkpoint.head,
            ],
        )?;
        for (task, tree) in members {
            held.execute(
                "INSERT OR REPLACE INTO checkpoint_members \
                 (session_id, message, side, task_id, tree, skipped, head) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    checkpoint.session,
                    message,
                    side,
                    task,
                    tree.tree,
                    serde_json::to_string(&tree.skipped)?,
                    tree.head,
                ],
            )?;
        }
        held.commit()?;
        Ok(())
    }

    /// The tree member task `task`'s worktree was at in `checkpoint`, a group's task's
    /// session's, if it was kept.
    fn member_tree(&self, checkpoint: &Checkpoint, task: i64) -> Result<Option<Part>> {
        let found = self
            .conn
            .query_row(
                "SELECT tree, skipped, head FROM checkpoint_members \
                 WHERE session_id = ?1 AND message = ?2 AND side = ?3 AND task_id = ?4",
                params![
                    checkpoint.session,
                    i64::try_from(checkpoint.message).unwrap_or(i64::MAX),
                    checkpoint.side.as_str(),
                    task
                ],
                |row| {
                    let skipped: String = row.get(1)?;
                    Ok(Part {
                        tree: row.get(0)?,
                        // Written by this code only, as `checkpoint_from_row` reads it.
                        skipped: serde_json::from_str(&skipped).unwrap_or_default(),
                        head: row.get(2)?,
                    })
                },
            )
            .optional()?;
        Ok(found)
    }

    /// The checkpoints of every session of a task, by session, each sorted by message.
    fn checkpoints_of_task(&self, task: i64) -> Result<BTreeMap<i64, Vec<Checkpoint>>> {
        let mut statement = self.conn.prepare(
            "SELECT c.session_id, c.message, c.side, c.tree, c.skipped, c.words, c.at_ms, c.head \
             FROM checkpoints c JOIN sessions s ON s.id = c.session_id \
             WHERE s.task_id = ?1 ORDER BY c.session_id, c.message, c.side DESC",
        )?;
        let rows = statement.query_map(params![task], checkpoint_from_row)?;
        by_session(rows)
    }

    /// The checkpoints group task `group`'s sessions took of member task `member`'s worktree,
    /// by session, each sorted by message: each the turn's, with that member's tree.
    fn member_checkpoints(
        &self,
        group: i64,
        member: i64,
    ) -> Result<BTreeMap<i64, Vec<Checkpoint>>> {
        let mut statement = self.conn.prepare(
            "SELECT c.session_id, c.message, c.side, m.tree, m.skipped, c.words, c.at_ms, m.head \
             FROM checkpoints c JOIN sessions s ON s.id = c.session_id \
             JOIN checkpoint_members m ON m.session_id = c.session_id \
             AND m.message = c.message AND m.side = c.side \
             WHERE s.task_id = ?1 AND m.task_id = ?2 \
             ORDER BY c.session_id, c.message, c.side DESC",
        )?;
        let rows = statement.query_map(params![group, member], checkpoint_from_row)?;
        by_session(rows)
    }

    /// The trees every kept checkpoint of a task's sessions names, and every rewind of their
    /// files that can still be put back.
    fn checkpoint_trees(&self, task: i64) -> Result<Vec<String>> {
        let mut statement = self.conn.prepare(
            "SELECT c.tree FROM checkpoints c JOIN sessions s ON s.id = c.session_id \
             WHERE s.task_id = ?1 \
             UNION SELECT r.was FROM rewinds r JOIN sessions s ON s.id = r.session_id \
             WHERE s.task_id = ?1 \
             UNION SELECT r.restored FROM rewinds r JOIN sessions s ON s.id = r.session_id \
             WHERE s.task_id = ?1",
        )?;
        let rows = statement.query_map(params![task], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The trees of member task `member`'s worktree that group task `group`'s sessions keep:
    /// in their checkpoints, and in their rewinds that can still put it back. What its store
    /// in the group's task's keeps (`Paths::group_checkpoints`).
    fn checkpoint_member_trees(&self, group: i64, member: i64) -> Result<Vec<String>> {
        let mut statement = self.conn.prepare(
            "SELECT m.tree FROM checkpoint_members m JOIN sessions s ON s.id = m.session_id \
             WHERE s.task_id = ?1 AND m.task_id = ?2 \
             UNION SELECT r.was FROM rewinds r JOIN sessions s ON s.id = r.session_id \
             WHERE s.task_id = ?1 AND r.task_id = ?2 \
             UNION SELECT r.restored FROM rewinds r JOIN sessions s ON s.id = r.session_id \
             WHERE s.task_id = ?1 AND r.task_id = ?2",
        )?;
        let rows = statement.query_map(params![group, member], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Forgets the checkpoints of session `id`'s turns but the latest `kept`, its members'
    /// trees with them; says how many were forgotten.
    fn checkpoints_drop_old(&self, id: i64, kept: usize) -> Result<usize> {
        let kept = i64::try_from(kept).unwrap_or(i64::MAX);
        let mut dropped = 0;
        for table in ["checkpoint_members", "checkpoints"] {
            dropped = self.conn.execute(
                &format!(
                    "DELETE FROM {table} WHERE session_id = ?1 AND message < (
                         SELECT MIN(message) FROM (
                             SELECT DISTINCT message FROM checkpoints WHERE session_id = ?1
                             ORDER BY message DESC LIMIT ?2))"
                ),
                params![id, kept],
            )?;
        }
        Ok(dropped)
    }

    /// Forgets every checkpoint of a task's sessions, their members' trees, and the files their
    /// rewinds could put back.
    pub(crate) fn checkpoints_forget_task(&self, task: i64) -> Result<()> {
        for table in ["checkpoint_members", "checkpoints", "rewinds"] {
            self.conn.execute(
                &format!(
                    "DELETE FROM {table} WHERE session_id IN \
                     (SELECT id FROM sessions WHERE task_id = ?1)"
                ),
                params![task],
            )?;
        }
        Ok(())
    }
}

/// `rows`, checkpoints in order, by session.
fn by_session(
    rows: impl Iterator<Item = rusqlite::Result<Checkpoint>>,
) -> Result<BTreeMap<i64, Vec<Checkpoint>>> {
    let mut by_session: BTreeMap<i64, Vec<Checkpoint>> = BTreeMap::new();
    for checkpoint in rows {
        let checkpoint = checkpoint?;
        by_session
            .entry(checkpoint.session)
            .or_default()
            .push(checkpoint);
    }
    Ok(by_session)
}

fn checkpoint_from_row(row: &Row<'_>) -> rusqlite::Result<Checkpoint> {
    let side: String = row.get(2)?;
    let skipped: String = row.get(4)?;
    Ok(Checkpoint {
        session: row.get(0)?,
        message: usize::try_from(row.get::<_, i64>(1)?).unwrap_or(0),
        side: if side == "after" {
            Side::After
        } else {
            Side::Before
        },
        tree: row.get(3)?,
        // Written by this code only; one that cannot be read leaves out nothing it can name.
        skipped: serde_json::from_str(&skipped).unwrap_or_default(),
        words: row.get(5)?,
        at_ms: row.get(6)?,
        head: row.get(7)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checkpoint(message: usize, side: Side, at_ms: i64) -> Checkpoint {
        Checkpoint {
            session: 1,
            message,
            side,
            tree: format!("{message}-{}", side.as_str()),
            skipped: vec![],
            head: None,
            words: format!("message {message}"),
            at_ms,
        }
    }

    #[test]
    fn only_the_latest_turns_of_a_session_keep_their_checkpoints() {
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
        let sides = (0..KEPT_TURNS + 3).flat_map(|message| {
            [Side::Before, Side::After].map(|side| checkpoint(message, side, 0))
        });
        for kept in sides {
            let kept = Checkpoint {
                session: session.id,
                ..kept
            };
            store.checkpoint_keep(&kept, 0, &[]).expect("keeps");
        }
        assert_eq!(
            store
                .checkpoints_drop_old(session.id, KEPT_TURNS)
                .expect("drops"),
            6
        );
        assert_eq!(
            store
                .checkpoints_drop_old(session.id, KEPT_TURNS)
                .expect("drops"),
            0
        );
        let kept = store.checkpoints_of_task(task.id).expect("reads");
        let kept = &kept[&session.id];
        assert_eq!(kept.len(), 2 * KEPT_TURNS);
        assert_eq!(kept[0].message, 3);
        assert_eq!(
            store.checkpoint_trees(task.id).expect("reads").len(),
            2 * KEPT_TURNS
        );
        store.checkpoints_forget_task(task.id).expect("forgets");
        assert!(
            store
                .checkpoints_of_task(task.id)
                .expect("reads")
                .is_empty()
        );
    }

    #[test]
    fn a_group_path_is_read_from_the_member_its_folder_names() {
        let members = [Some("web"), Some("api")];
        assert_eq!(
            split_member(&members, "api/src/x.rs"),
            Some((1, "src/x.rs"))
        );
        assert_eq!(split_member(&members, "web/a b.txt"), Some((0, "a b.txt")));
        // Under no member, or no file in one.
        for path in ["docs/x.md", "web", "web/", "x.rs", "webby/x.rs"] {
            assert_eq!(split_member(&members, path), None, "{path}");
        }
        // A task's own worktree holds every path as it is.
        assert_eq!(split_member(&[None], "web/x.rs"), Some((0, "web/x.rs")));
    }

    #[test]
    fn each_member_store_keeps_only_the_trees_of_its_own_member() {
        let dir = tempfile::tempdir().expect("temp dir");
        let store = Store::open(&dir.path().join("swarmed.db")).expect("opens");
        let task = |project: i64, (name, slot): (&str, u32), group_task: Option<i64>| {
            let new = crate::store::NewTask {
                project_id: project,
                name,
                branch: name,
                base_ref: "main",
                worktree_path: dir.path(),
                slot,
                environment: None,
                branch_made: true,
                issue: None,
                tracker_issue: None,
                fetched_head: None,
                account: None,
                group_task,
            };
            store.task_insert(&new).expect("inserts")
        };
        let project = store.project_insert("p", dir.path()).expect("inserts");
        let group = task(project.id, ("g", 1), None);
        let web = task(project.id, ("web", 2), Some(group.id));
        let api = task(project.id, ("api", 3), Some(group.id));
        let options = crate::SessionOptions::default();
        let session = store.session_insert(group.id, &options).expect("inserts");
        let part = |tree: &str| Part {
            tree: tree.to_string(),
            skipped: vec![],
            head: None,
        };
        for (message, side) in [(0, Side::Before), (0, Side::After), (1, Side::Before)] {
            let turn = Checkpoint {
                session: session.id,
                tree: String::new(),
                ..checkpoint(message, side, 0)
            };
            let name = format!("{message}{}", side.as_str());
            let members = [
                (web.id, part(&format!("web-{name}"))),
                (api.id, part(&format!("api-{name}"))),
            ];
            store.checkpoint_keep(&turn, 0, &members).expect("keeps");
        }
        store
            .conn
            .execute(
                "INSERT INTO rewinds (session_id, message, was, restored, task_id, at_ms) \
                 VALUES (?1, 0, 'web-was', 'web-back', ?2, 0)",
                params![session.id, web.id],
            )
            .expect("keeps");
        let trees = |member: i64| {
            let mut kept = store
                .checkpoint_member_trees(group.id, member)
                .expect("reads");
            kept.sort();
            kept
        };
        let web_kept = [
            "web-0after",
            "web-0before",
            "web-1before",
            "web-back",
            "web-was",
        ];
        assert_eq!(trees(web.id), web_kept);
        assert_eq!(trees(api.id), ["api-0after", "api-0before", "api-1before"]);
        // Read back as the member's checkpoints, with the turn's words and time.
        let of_web = store.member_checkpoints(group.id, web.id).expect("reads");
        let listed: Vec<&str> = of_web[&session.id]
            .iter()
            .map(|c| c.tree.as_str())
            .collect();
        assert_eq!(listed, ["web-0before", "web-0after", "web-1before"]);

        // Dropped with their turn, and forgotten with the task.
        assert_eq!(store.checkpoints_drop_old(session.id, 1).expect("drops"), 2);
        assert_eq!(trees(api.id), ["api-1before"]);
        store.checkpoints_forget_task(group.id).expect("forgets");
        assert_eq!(trees(web.id), Vec::<String>::new());
    }

    #[test]
    fn a_turn_ends_at_its_after_or_else_where_the_next_began() {
        let checkpoints = [
            checkpoint(0, Side::Before, 10),
            checkpoint(0, Side::After, 20),
            checkpoint(2, Side::Before, 30),
            checkpoint(3, Side::Before, 40),
        ];
        let spans = spans(&checkpoints);
        let ends: Vec<Option<&str>> = spans
            .iter()
            .map(|span| span.end.map(|end| end.tree.as_str()))
            .collect();
        // Message 1 was told mid-turn or came from elsewhere: it has no turn of its own.
        assert_eq!(ends, [Some("0-after"), Some("3-before"), None]);
    }

    #[test]
    fn a_turn_with_no_end_lasts_until_now_only_while_its_session_works() {
        let before = checkpoint(0, Side::Before, 10);
        let span = Span {
            before: &before,
            end: None,
        };
        assert_eq!(interval(&span, true, 50), (10, 50));
        assert_eq!(interval(&span, false, 50), (10, 10));
    }

    #[test]
    fn only_sessions_at_work_during_a_turn_are_beside_it() {
        let others = Others(vec![
            ("before it".to_string(), vec![(0, 10)]),
            ("during it".to_string(), vec![(0, 10), (15, 25)]),
            ("right after".to_string(), vec![(20, 30)]),
            ("began during it, end unknown".to_string(), vec![(12, 12)]),
            ("began after it, end unknown".to_string(), vec![(25, 25)]),
        ]);
        assert_eq!(
            others.beside((10, 20)),
            ["during it", "began during it, end unknown"]
        );
    }

    #[test]
    fn a_file_left_out_at_both_ends_is_said_once_at_its_largest() {
        let file = |path: &str, bytes| SkippedFile {
            path: path.to_string(),
            bytes,
        };
        let skipped = once_each(vec![file("b.bin", 20), file("a.bin", 5), file("b.bin", 30)]);
        assert_eq!(skipped, [file("a.bin", 5), file("b.bin", 30)]);
    }
}
