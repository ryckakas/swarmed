//! Who wrote each line a task's diff adds (#705): a turn of one of its sessions, several turns
//! when sessions were at work at once, the time between turns, or earlier than the checkpoints
//! kept.
//!
//! Nothing more is recorded for it: the walk reads the task's checkpoints, and for a member of
//! a group's task, the checkpoints that task's sessions took of the member's worktree too, which
//! wrote into it as well. Every checkpoint of every such session, and the worktree now after
//! them, are points in time order, an
//! `after` before a `before` taken in the same millisecond. The change from one point to the
//! next is a step, and it belongs to every turn at work across it: a turn covers the steps from
//! its `before` to its end ([`spans`]), a turn with no end the steps up to now while its session
//! is at work, and only the one its `before` begins while it is not (its agent went without
//! ending it). A step no turn covers is outside any turn: the user's editor or terminal, a hook,
//! a `git pull`. Turns are placed by their checkpoints' places among the points, which is what
//! [`interval`](super::interval) says of them by time, and exact where two were taken in the
//! same millisecond.
//!
//! Each added line is followed back from now, as a blame follows it. Where an earlier point
//! holds the identical file, the walk goes straight to the earliest such point: unchanged, or
//! put back by a rewind, the lines go back to whoever first wrote them. Otherwise the file is
//! compared with the one the point before holds, with no lines of context: a line inside a
//! change is the step's, and the others move up or down by the changes above them. A change of
//! whitespace alone is a change. What is still there at the first point the walk can trust is
//! earlier: there before the task's first checkpoint, or before the oldest checkpoint kept of a
//! session that may have let older turns go ([`KEPT_TURNS`]). A session deleted since takes its
//! checkpoints with it, so what it wrote is in the steps around them, outside any turn unless
//! another session was at work.
//!
//! The lines are read from [`Core::task_diff`]'s own text, so that they are the lines the diff
//! shows. Reading them opens the task's own checkpoint store, made then if it is not there yet
//! (a member task none of whose own sessions took a checkpoint has none), and hashes the file
//! as it is now into it, as a checkpoint taken now would hold it, without taking the rest of
//! the worktree ([`trees::Reading`]), which reads a group's task's store of the member as well:
//! Changes reads every open diff again as an agent works, and nothing else is written, least of
//! all into the repository. A session's
//! place, which picks its colour, counts the member's sessions and its group's task's together,
//! oldest first.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::{Checkpoint, KEPT_TURNS, Side, Span, blocking, spans, trees};
use crate::Core;
use crate::changes::stays_inside;
use crate::error::{Error, Result};
use crate::sessions::is_busy_status;

/// Who wrote each line a task's diff of one file adds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LineAuthors {
    /// The turns the runs name, each once, in the order they began.
    pub turns: Vec<AuthorTurn>,
    /// The lines the diff adds, in runs of one author, by their numbers in the file now.
    pub runs: Vec<AuthorRun>,
}

/// A turn that wrote lines of a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuthorTurn {
    /// The session it was in: one of the task's, or for a member of a group's task, perhaps
    /// one of that task's.
    pub session: i64,
    /// The session's place among all the task's sessions, and its group's task's for a
    /// member, oldest first, from 0: what a front end picks its colour by, so that one session
    /// has one colour in every file.
    pub place: usize,
    /// The session's title now.
    pub title: String,
    /// The message that began it, as [`Turn::message`](super::Turn::message) counts.
    pub message: usize,
    /// The start of that message, as [`Turn::words`](super::Turn::words).
    pub words: String,
}

/// Lines next to each other with one author.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuthorRun {
    /// The first line, by its number in the file now, from 1.
    pub from: u32,
    /// The last line, which is in the run too.
    pub to: u32,
    /// Who wrote them.
    pub by: LineAuthor,
}

/// Who wrote a line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LineAuthor {
    /// Written during these turns, in the order they began: more than one when several
    /// sessions were at work at once, which a checkpoint cannot tell apart.
    Turns {
        /// The turns.
        turns: Vec<TurnRef>,
    },
    /// Between turns: the user's editor or terminal, a hook, a `git pull`.
    Outside,
    /// Before the oldest checkpoint the walk can trust.
    Earlier,
}

/// A turn, by its session and the message that began it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct TurnRef {
    /// The session.
    pub session: i64,
    /// The message, as [`Turn::message`](super::Turn::message) counts.
    pub message: usize,
}

impl Core {
    /// Who wrote each line the diff of `path` in `task` of `project` adds, as
    /// [`Core::task_diff`] shows it: a turn of one of the task's sessions, several when
    /// sessions were at work at once, outside any turn, or earlier than the checkpoints kept.
    /// Read from the task's checkpoints, and the worktree as it is now.
    pub async fn task_line_authors(
        &self,
        project: &str,
        task: &str,
        path: &str,
    ) -> Result<LineAuthors> {
        if !stays_inside(path) {
            return Err(Error::PathOutsideWorktree(path.to_string()));
        }
        let (_, found) = self.repo_task(project, task)?;
        let diff = self.task_diff(project, task, path).await?;
        let lines = added_lines(&diff.text);
        let mut by_session = self.store().checkpoints_of_task(found.id)?;
        // A member's worktree is written by its group's task's sessions too.
        if let Some(group) = found.group_task {
            by_session.extend(self.store().member_checkpoints(group, found.id)?);
        }
        let walk = Walk::of(&by_session, |id| self.at_work(id));
        let authors = if lines.is_empty() || walk.points.is_empty() {
            vec![LineAuthor::Earlier; lines.len()]
        } else {
            let (worktree, store) = (found.worktree_path, self.paths.checkpoints(found.id));
            let group = found.group_task;
            let also = group.map(|group| self.paths.group_checkpoints(group, found.id));
            let (path, lines) = (path.to_string(), lines.clone());
            let stores = (store, also);
            blocking(move || walk.authors(&worktree, &stores, &path, &lines)).await?
        };
        let runs = runs(&lines, authors);
        let writers = [Some(found.id), found.group_task];
        let turns = self.turns_named(&writers, &runs, &by_session)?;
        Ok(LineAuthors { turns, runs })
    }

    /// Whether session `id` is at work now. One deleted meanwhile is not.
    fn at_work(&self, id: i64) -> bool {
        let session = self.store().session_by_id(id);
        session.is_ok_and(|session| is_busy_status(session.status))
    }

    /// The turns `runs` name, described from the sessions of `tasks`, which wrote into the
    /// worktree (its own task's and a member's group's task's), and `by_session`, their
    /// checkpoints.
    fn turns_named(
        &self,
        tasks: &[Option<i64>],
        runs: &[AuthorRun],
        by_session: &BTreeMap<i64, Vec<Checkpoint>>,
    ) -> Result<Vec<AuthorTurn>> {
        let named = named(runs);
        if named.is_empty() {
            return Ok(vec![]);
        }
        let store = self.store();
        let mut places = vec![];
        for task in tasks.iter().flatten() {
            places.extend(store.session_ids(*task)?);
        }
        // Oldest first, whichever task each is of.
        places.sort_unstable();
        let title = |id| store.session_by_id(id).map(|session| session.title);
        Ok(described(&named, by_session, &places, |id| {
            title(id).unwrap_or_default()
        }))
    }
}

/// The points a walk goes through and who was at work across each step between them.
struct Walk {
    /// Every kept checkpoint of the task, in time order.
    points: Vec<Checkpoint>,
    /// The place among `points` of the first one the walk can trust.
    first: usize,
    /// Who was at work across each step: `steps[i]` from point `i - 1` to point `i`, the
    /// worktree now being the point after the last checkpoint. No one, outside any turn.
    steps: Vec<Vec<TurnRef>>,
}

impl Walk {
    /// The walk through `by_session`, a task's checkpoints by session. `at_work` says of a
    /// session whether it is at work now.
    fn of(by_session: &BTreeMap<i64, Vec<Checkpoint>>, at_work: impl Fn(i64) -> bool) -> Self {
        let points = in_time_order(by_session);
        let first = first_trusted(&points, by_session);
        let steps = step_authors(&points, by_session, at_work);
        Self {
            points,
            first,
            steps,
        }
    }

    /// Who wrote each of `lines`, numbers of lines in the worktree's file at `path` now, read
    /// from `stores`: the task's checkpoints, into which that file as it is now is hashed, and,
    /// for a member of a group's task, the store of that task's checkpoints of it.
    fn authors(
        &self,
        worktree: &Path,
        (store, also): &(PathBuf, Option<PathBuf>),
        path: &str,
        lines: &[u32],
    ) -> Result<Vec<LineAuthor>> {
        let reading = trees::Reading::begin(worktree, store, also.as_deref())?;
        let trusted = self.points.get(self.first..).unwrap_or_default();
        let trees: Vec<&str> = trusted.iter().map(|point| point.tree.as_str()).collect();
        let mut files = reading.files_at(&trees, path)?;
        files.push(reading.file_now(path)?);
        let steps = self.steps.get(self.first..).unwrap_or_default();
        walk_back(&files, steps, lines, |from, to| {
            reading.file_diff(from, to).map(|diff| hunks_of(&diff))
        })
    }
}

/// Every checkpoint of `by_session`, in time order: by when it was taken, an `after` before a
/// `before` in the same millisecond, then by session and message.
fn in_time_order(by_session: &BTreeMap<i64, Vec<Checkpoint>>) -> Vec<Checkpoint> {
    let mut points: Vec<Checkpoint> = by_session.values().flatten().cloned().collect();
    points.sort_by_key(|point| {
        // A turn's own `after` never shares its `before`'s millisecond: taking a checkpoint
        // runs git, which takes longer than that. So the rule only orders two sessions.
        let began = point.side == Side::Before;
        (point.at_ms, began, point.session, point.message)
    });
    points
}

/// The place among `points` of the first the walk can trust: past what a session that kept
/// [`KEPT_TURNS`] turns, and may have let older ones go, held before its oldest checkpoint.
fn first_trusted(points: &[Checkpoint], by_session: &BTreeMap<i64, Vec<Checkpoint>>) -> usize {
    let messages = |kept: &[Checkpoint]| {
        let distinct: HashSet<usize> = kept.iter().map(|checkpoint| checkpoint.message).collect();
        distinct.len()
    };
    let start = by_session
        .values()
        .filter(|kept| messages(kept) >= KEPT_TURNS)
        .filter_map(|kept| kept.iter().map(|checkpoint| checkpoint.at_ms).min())
        .max();
    start.map_or(0, |start| {
        let place = points.iter().position(|point| point.at_ms >= start);
        place.unwrap_or(0)
    })
}

/// Who was at work across each step between `points`, a task's checkpoints in time order, and
/// the worktree now, the point after them: `steps[i]` from point `i - 1` to point `i`, with
/// `steps[0]` empty. `at_work` says of a session whether it is at work now.
fn step_authors(
    points: &[Checkpoint],
    by_session: &BTreeMap<i64, Vec<Checkpoint>>,
    at_work: impl Fn(i64) -> bool,
) -> Vec<Vec<TurnRef>> {
    let places: HashMap<(i64, usize, Side), usize> = points
        .iter()
        .enumerate()
        .map(|(at, point)| ((point.session, point.message, point.side), at))
        .collect();
    let place = |checkpoint: &Checkpoint| {
        let key = (checkpoint.session, checkpoint.message, checkpoint.side);
        places.get(&key).copied()
    };
    let now = points.len();
    let mut turns: Vec<(usize, usize, TurnRef)> = by_session
        .iter()
        .flat_map(|(session, kept)| {
            let at_work = at_work(*session);
            spans(kept)
                .into_iter()
                .filter_map(move |span| covered(&span, place, at_work, now))
                .collect::<Vec<_>>()
        })
        .collect();
    // In the order they began, so that every step names its turns in that order.
    turns.sort_unstable();
    let mut steps = vec![vec![]; now + 1];
    for (first, last, turn) in turns {
        for step in steps.iter_mut().take(last + 1).skip(first) {
            step.push(turn);
        }
    }
    steps
}

/// The first and last step `span` covers, given `place`, where each checkpoint is among the
/// points, with `now` the worktree's: up to its end; with none, up to now while its session is
/// at work, and only the step its `before` begins while it is not.
fn covered(
    span: &Span<'_>,
    place: impl Fn(&Checkpoint) -> Option<usize>,
    at_work: bool,
    now: usize,
) -> Option<(usize, usize, TurnRef)> {
    let began = place(span.before)?;
    let last = match span.end {
        Some(end) => place(end)?,
        None if at_work => now,
        None => began + 1,
    };
    let turn = TurnRef {
        session: span.before.session,
        message: span.before.message,
    };
    Some((began + 1, last, turn))
}

/// How one file changed from one point to the next.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Hunks {
    /// Git took one of them for binary, and says only that they differ.
    Binary,
    /// The stretches that differ, in order.
    Text(Vec<Hunk>),
}

/// One stretch that differs between two files: `old.1` lines from line `old.0` became `new.1`
/// lines from line `new.0`. A stretch of no lines starts at the line before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Hunk {
    old: (u32, u32),
    new: (u32, u32),
}

/// The stretch a hunk's header, `@@ -1,2 +1,3 @@`, names; a count left out is 1.
fn hunk_header(line: &str) -> Option<Hunk> {
    let rest = line.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(" +")?;
    let new = rest.split(' ').next()?;
    let stretch = |text: &str| -> Option<(u32, u32)> {
        match text.split_once(',') {
            Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
            None => Some((text.parse().ok()?, 1)),
        }
    };
    Some(Hunk {
        old: stretch(old)?,
        new: stretch(new)?,
    })
}

/// The stretches a diff of two files names.
fn hunks_of(diff: &str) -> Hunks {
    if diff.lines().any(|line| line.starts_with("Binary files ")) {
        return Hunks::Binary;
    }
    Hunks::Text(diff.lines().filter_map(hunk_header).collect())
}

/// Reads a unified diff line by line, for the number in the new file of each line it adds.
#[derive(Debug, Default)]
struct NewNumbers {
    /// The number of the next line of the new file, inside a hunk.
    next: Option<u32>,
}

impl NewNumbers {
    /// The number in the new file of `line`, if it adds one.
    fn read(&mut self, line: &str) -> Option<u32> {
        if let Some(hunk) = hunk_header(line) {
            self.next = Some(hunk.new.0);
            return None;
        }
        let at = self.next?;
        match line.as_bytes().first() {
            Some(b'+') => {
                self.next = Some(at.saturating_add(1));
                Some(at)
            }
            // Git writes an empty line of context as a space, which a copy may have lost.
            Some(b' ') | None => {
                self.next = Some(at.saturating_add(1));
                None
            }
            Some(b'-' | b'\\') => None,
            Some(_) => {
                self.next = None;
                None
            }
        }
    }
}

/// For each line of `diff`, a unified diff, the number in the new file of the line it adds, if
/// it adds one.
fn added_numbers(diff: &str) -> Vec<Option<u32>> {
    let mut numbers = NewNumbers::default();
    diff.lines().map(|line| numbers.read(line)).collect()
}

/// The numbers in the new file of the lines `diff`, a unified diff, adds, in order.
fn added_lines(diff: &str) -> Vec<u32> {
    added_numbers(diff).into_iter().flatten().collect()
}

/// Who wrote each of `lines`, numbers of lines in the file the last of `files` is, followed back
/// through `files`, the file each point holds by its object's id. `steps[i]` names who was at
/// work from point `i - 1` to point `i`, and `hunks` compares two of the files, the older first.
/// What is still there at the first point is earlier.
fn walk_back(
    files: &[Option<String>],
    steps: &[Vec<TurnRef>],
    lines: &[u32],
    mut hunks: impl FnMut(&str, &str) -> Result<Hunks>,
) -> Result<Vec<LineAuthor>> {
    let mut found = vec![LineAuthor::Earlier; lines.len()];
    let mut tracked: Vec<(usize, u32)> = lines.iter().copied().enumerate().collect();
    let Some(Some(mut file)) = files.last().map(Option::as_deref) else {
        return Ok(found);
    };
    let mut at = files.len() - 1;
    while at > 0 && !tracked.is_empty() {
        let earlier = files.get(..at).unwrap_or_default();
        if let Some(same) = earlier.iter().position(|it| it.as_deref() == Some(file)) {
            at = same;
            continue;
        }
        let by = author(steps.get(at).map_or_default(Vec::as_slice));
        let before = earlier.last().and_then(Option::as_deref);
        let written = match before {
            Some(before) => match hunks(before, file)? {
                Hunks::Text(changed) => carry(&mut tracked, &changed),
                Hunks::Binary => all(&mut tracked),
            },
            None => all(&mut tracked),
        };
        for line in written {
            found[line] = by.clone();
        }
        at -= 1;
        file = before.unwrap_or_default();
    }
    Ok(found)
}

/// Who wrote a step that `turns` were at work across.
fn author(turns: &[TurnRef]) -> LineAuthor {
    if turns.is_empty() {
        LineAuthor::Outside
    } else {
        LineAuthor::Turns {
            turns: turns.to_vec(),
        }
    }
}

/// Takes every line out of `tracked`, and returns them: the step wrote them all.
fn all(tracked: &mut Vec<(usize, u32)>) -> Vec<usize> {
    tracked.drain(..).map(|(line, _)| line).collect()
}

/// Moves each of `tracked`, a line by its number in the newer of two files, to its number in the
/// older one, through `changed`, the stretches that differ; takes out and returns those inside
/// a stretch, which the step wrote.
fn carry(tracked: &mut Vec<(usize, u32)>, changed: &[Hunk]) -> Vec<usize> {
    let mut written = vec![];
    tracked.retain_mut(|(line, number)| {
        if let Some(older) = older_number(*number, changed) {
            *number = older;
            return true;
        }
        written.push(*line);
        false
    });
    written
}

/// The number line `number` of the newer of two files had in the older one, or `None` if a
/// stretch of `changed`, those that differ, holds it.
fn older_number(number: u32, changed: &[Hunk]) -> Option<u32> {
    let mut shift = 0_i64;
    for hunk in changed {
        let (start, count) = hunk.new;
        if count > 0 && (start..start.saturating_add(count)).contains(&number) {
            return None;
        }
        if number >= start.saturating_add(count.max(1)) {
            shift += i64::from(hunk.old.1) - i64::from(count);
        }
    }
    u32::try_from(i64::from(number) + shift)
        .ok()
        .filter(|older| *older > 0)
}

/// `lines`, the numbers of the lines a diff adds in order, each with its author from `authors`,
/// as runs of lines next to each other with one author.
fn runs(lines: &[u32], authors: Vec<LineAuthor>) -> Vec<AuthorRun> {
    let mut runs: Vec<AuthorRun> = vec![];
    for (&line, by) in lines.iter().zip(authors) {
        match runs.last_mut() {
            Some(run) if run.by == by && run.to.checked_add(1) == Some(line) => run.to = line,
            _ => runs.push(AuthorRun {
                from: line,
                to: line,
                by,
            }),
        }
    }
    runs
}

/// The turns `runs` name, each once.
fn named(runs: &[AuthorRun]) -> BTreeSet<TurnRef> {
    let turns = |run: &AuthorRun| match &run.by {
        LineAuthor::Turns { turns } => turns.clone(),
        LineAuthor::Outside | LineAuthor::Earlier => vec![],
    };
    runs.iter().flat_map(turns).collect()
}

/// `named`, the turns lines name, in the order they began, each with its words from its
/// `before` among `by_session`, its session's place among `places`, the task's sessions oldest
/// first, and its session's title.
fn described(
    named: &BTreeSet<TurnRef>,
    by_session: &BTreeMap<i64, Vec<Checkpoint>>,
    places: &[i64],
    title: impl Fn(i64) -> String,
) -> Vec<AuthorTurn> {
    let before = |turn: &TurnRef| {
        let kept = by_session.get(&turn.session)?;
        kept.iter().find(|checkpoint| {
            checkpoint.side == Side::Before && checkpoint.message == turn.message
        })
    };
    let mut turns: Vec<(i64, AuthorTurn)> = named
        .iter()
        .map(|turn| {
            let before = before(turn);
            let place = places.iter().position(|id| *id == turn.session);
            let described = AuthorTurn {
                session: turn.session,
                place: place.unwrap_or(places.len()),
                title: title(turn.session),
                message: turn.message,
                words: before.map_or_default(|before| before.words.clone()),
            };
            (before.map_or(0, |before| before.at_ms), described)
        })
        .collect();
    turns.sort_by_key(|(began, turn)| (*began, turn.session, turn.message));
    turns.into_iter().map(|(_, turn)| turn).collect()
}

/// `diff`, a task's diff of one file, with who wrote each line it adds beside it.
///
/// The column before each line says `#12 t3` for the turn of session 12 that message 3 began,
/// several joined by `+`, `outside` for outside any turn, and nothing for a line from earlier or
/// one the diff does not add. What the labels mean is listed after it, so that a diff whose
/// lines are all from earlier still says so: it has no column, only that line. A diff that adds
/// nothing is as it was. For the command line.
#[must_use]
pub fn annotated(diff: &str, authors: &LineAuthors) -> String {
    let by_line: HashMap<u32, String> = authors
        .runs
        .iter()
        .flat_map(|run| (run.from..=run.to).map(|line| (line, label(&run.by))))
        .collect();
    let labels: Vec<&str> = added_numbers(diff)
        .into_iter()
        .map(|number| number.and_then(|number| by_line.get(&number)))
        .map(|label| label.map_or("", String::as_str))
        .collect();
    let legend = legend(authors);
    if legend.is_empty() {
        return diff.to_string();
    }
    let width = labels.iter().map(|label| label.chars().count()).max();
    let mut out: Vec<String> = match width.filter(|width| *width > 0) {
        Some(width) => diff
            .lines()
            .zip(labels)
            .map(|(line, label)| format!("{label:<width$}  {line}"))
            .collect(),
        None => diff.lines().map(str::to_string).collect(),
    };
    out.push(String::new());
    out.extend(legend.into_iter().map(|line| format!("  {line}")));
    out.join("\n")
}

/// What a line's column says of who wrote it.
fn label(by: &LineAuthor) -> String {
    match by {
        LineAuthor::Turns { turns } => turns
            .iter()
            .map(|turn| format!("#{} t{}", turn.session, turn.message))
            .collect::<Vec<_>>()
            .join("+"),
        LineAuthor::Outside => "outside".to_string(),
        LineAuthor::Earlier => String::new(),
    }
}

/// What the labels of [`annotated`] mean, a line each.
fn legend(authors: &LineAuthors) -> Vec<String> {
    let mut legend: Vec<String> = authors
        .turns
        .iter()
        .map(|turn| {
            let named = label(&LineAuthor::Turns {
                turns: vec![TurnRef {
                    session: turn.session,
                    message: turn.message,
                }],
            });
            format!("{named}: {}, the turn of \"{}\"", turn.title, turn.words)
        })
        .collect();
    let by = |kind: &LineAuthor| authors.runs.iter().any(|run| run.by == *kind);
    if by(&LineAuthor::Outside) {
        legend.push("outside: between turns, by hand, a hook or a git pull".to_string());
    }
    if by(&LineAuthor::Earlier) {
        legend.push("none: from before the oldest checkpoint kept".to_string());
    }
    legend
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checkpoint(session: i64, message: usize, side: Side, at_ms: i64) -> Checkpoint {
        Checkpoint {
            session,
            message,
            side,
            tree: format!("{session}-{message}-{}", side.as_str()),
            skipped: vec![],
            head: None,
            words: format!("message {message}"),
            at_ms,
        }
    }

    fn turn(session: i64, message: usize) -> TurnRef {
        TurnRef { session, message }
    }

    fn turns(named: &[TurnRef]) -> LineAuthor {
        LineAuthor::Turns {
            turns: named.to_vec(),
        }
    }

    fn by_session(checkpoints: &[Checkpoint]) -> BTreeMap<i64, Vec<Checkpoint>> {
        let mut by_session: BTreeMap<i64, Vec<Checkpoint>> = BTreeMap::new();
        for checkpoint in checkpoints {
            let kept = by_session.entry(checkpoint.session).or_default();
            kept.push(checkpoint.clone());
            kept.sort_by_key(|checkpoint| (checkpoint.message, checkpoint.side == Side::After));
        }
        by_session
    }

    fn steps_of(checkpoints: &[Checkpoint], at_work: &[i64]) -> Vec<Vec<TurnRef>> {
        let by_session = by_session(checkpoints);
        let points = in_time_order(&by_session);
        step_authors(&points, &by_session, |id| at_work.contains(&id))
    }

    #[test]
    fn a_hunk_header_says_where_its_stretches_start_and_how_long_they_are() {
        let hunk = |old, new| Some(Hunk { old, new });
        assert_eq!(hunk_header("@@ -1,2 +1,3 @@"), hunk((1, 2), (1, 3)));
        assert_eq!(
            hunk_header("@@ -7 +8,0 @@ fn main() {"),
            hunk((7, 1), (8, 0))
        );
        assert_eq!(hunk_header("@@ -0,0 +1 @@"), hunk((0, 0), (1, 1)));
        assert_eq!(hunk_header("+@@ -1 +1 @@"), None);
        assert_eq!(hunk_header("@@ -x +1 @@"), None);
    }

    #[test]
    fn the_lines_a_diff_adds_are_numbered_as_in_the_new_file() {
        let diff = "diff --git a/n.txt b/n.txt\nindex 1..2 100644\n--- a/n.txt\n+++ b/n.txt\n\
                    @@ -1,3 +1,4 @@\n a\n-b\n+B\n+++ c\n c\n@@ -10,2 +11,2 @@\n x\n-y\n\
                    \\ No newline at end of file\n+y\n";
        assert_eq!(added_lines(diff), [2, 3, 12]);
        let new = "diff --git a/n b/n\nnew file\n--- /dev/null\n+++ b/n\n@@ -0,0 +1,2 @@\n+a\n+b";
        assert_eq!(added_lines(new), [1, 2]);
        assert_eq!(
            added_lines("Binary files a/x and b/x differ"),
            Vec::<u32>::new()
        );
    }

    #[test]
    fn a_line_is_carried_back_through_the_changes_above_it() {
        // Old: a b c d e. New: a X b d e Y (X added after a, c deleted, Y added at the end).
        let changed = [
            Hunk {
                old: (1, 0),
                new: (2, 1),
            },
            Hunk {
                old: (3, 1),
                new: (3, 0),
            },
            Hunk {
                old: (5, 0),
                new: (6, 1),
            },
        ];
        let older: Vec<Option<u32>> = (1..=6)
            .map(|number| older_number(number, &changed))
            .collect();
        assert_eq!(older, [Some(1), None, Some(2), Some(4), Some(5), None]);
        assert_eq!(hunks_of("Binary files a/1 and b/2 differ\n"), Hunks::Binary);
    }

    #[test]
    fn a_step_belongs_to_the_turns_at_work_across_it() {
        // Session 1 turns 0 and 1; session 2's turn 0 inside session 1's turn 1.
        let checkpoints = [
            checkpoint(1, 0, Side::Before, 10),
            checkpoint(1, 0, Side::After, 20),
            checkpoint(1, 1, Side::Before, 30),
            checkpoint(2, 0, Side::Before, 40),
            checkpoint(2, 0, Side::After, 50),
            checkpoint(1, 1, Side::After, 60),
        ];
        let steps = steps_of(&checkpoints, &[]);
        assert_eq!(
            steps,
            [
                vec![],
                vec![turn(1, 0)],
                // From the end of one turn to the start of the next: outside.
                vec![],
                vec![turn(1, 1)],
                vec![turn(1, 1), turn(2, 0)],
                vec![turn(1, 1)],
                // To now, with no one at work.
                vec![],
            ]
        );
    }

    #[test]
    fn a_turn_with_no_end_covers_up_to_now_only_while_its_session_works() {
        let checkpoints = [
            checkpoint(1, 0, Side::Before, 10),
            checkpoint(2, 0, Side::Before, 20),
            checkpoint(2, 0, Side::After, 30),
        ];
        assert_eq!(
            steps_of(&checkpoints, &[1]),
            [
                vec![],
                vec![turn(1, 0)],
                vec![turn(1, 0), turn(2, 0)],
                vec![turn(1, 0)]
            ]
        );
        // Its agent went without ending it: only the step its `before` begins.
        assert_eq!(
            steps_of(&checkpoints, &[]),
            [vec![], vec![turn(1, 0)], vec![turn(2, 0)], vec![]]
        );
    }

    #[test]
    fn an_end_and_a_start_in_the_same_millisecond_leave_the_step_between_outside() {
        let checkpoints = [
            checkpoint(2, 0, Side::Before, 20),
            checkpoint(1, 0, Side::Before, 10),
            checkpoint(1, 0, Side::After, 20),
            checkpoint(2, 0, Side::After, 30),
        ];
        let by_session = by_session(&checkpoints);
        let order: Vec<(i64, Side)> = in_time_order(&by_session)
            .iter()
            .map(|point| (point.session, point.side))
            .collect();
        assert_eq!(
            order,
            [
                (1, Side::Before),
                (1, Side::After),
                (2, Side::Before),
                (2, Side::After)
            ]
        );
        assert_eq!(
            steps_of(&checkpoints, &[]),
            [vec![], vec![turn(1, 0)], vec![], vec![turn(2, 0)], vec![]]
        );
    }

    #[test]
    fn the_walk_trusts_nothing_before_the_oldest_turn_of_a_session_that_kept_all_it_may() {
        let few = [checkpoint(1, 0, Side::Before, 5)];
        let many: Vec<Checkpoint> = (0..KEPT_TURNS)
            .map(|message| {
                let at_ms = 10 + i64::try_from(message).expect("small");
                checkpoint(2, message + 3, Side::Before, at_ms)
            })
            .collect();
        let all: Vec<Checkpoint> = few.iter().chain(&many).cloned().collect();
        let kept = by_session(&all);
        assert_eq!(first_trusted(&in_time_order(&kept), &kept), 1);
        let fewer = by_session(&all[..KEPT_TURNS]);
        assert_eq!(first_trusted(&in_time_order(&fewer), &fewer), 0);
    }

    /// [`Hunks`] for files named by their lines joined with commas, compared as `diff -U0` would.
    fn compared(older: &str, newer: &str) -> Hunks {
        let (older, newer): (Vec<&str>, Vec<&str>) =
            (older.split(',').collect(), newer.split(',').collect());
        // Enough for the tests: lines only added, or a binary file.
        if older.contains(&"binary") || newer.contains(&"binary") {
            return Hunks::Binary;
        }
        let as_number = |at: usize| u32::try_from(at).expect("small");
        let mut changed = vec![];
        let mut old_at = 0_usize;
        for (new_at, line) in newer.iter().enumerate() {
            let kept = older.get(old_at) == Some(line);
            old_at += usize::from(kept);
            let added = Hunk {
                old: (as_number(old_at), 0),
                new: (as_number(new_at + 1), 1),
            };
            changed.extend((!kept).then_some(added));
        }
        Hunks::Text(changed)
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "a stand-in for git, which may fail"
    )]
    fn ok(older: &str, newer: &str) -> Result<Hunks> {
        Ok(compared(older, newer))
    }

    #[test]
    fn each_line_goes_to_the_step_that_first_wrote_it() {
        let file = |lines: &str| Some(lines.to_string());
        // Point 0: a. 1: a,b (turn 1/0). 2: a,b,c (outside). 3: a,x,b,c (turn 2/0).
        let files = [file("a"), file("a,b"), file("a,b,c"), file("a,x,b,c")];
        let steps = [vec![], vec![turn(1, 0)], vec![], vec![turn(2, 0)]];
        let authors = walk_back(&files, &steps, &[1, 2, 3, 4], ok).expect("walks");
        assert_eq!(
            authors,
            [
                LineAuthor::Earlier,
                turns(&[turn(2, 0)]),
                turns(&[turn(1, 0)]),
                LineAuthor::Outside
            ]
        );
    }

    #[test]
    fn a_file_put_back_as_it_was_gives_its_lines_back_to_who_first_wrote_them() {
        let file = |lines: &str| Some(lines.to_string());
        // Turn 1/0 wrote b; turn 1/1 wrote c; a rewind put the file back to a,b.
        let files = [file("a"), file("a,b"), file("a,b,c"), file("a,b")];
        let steps = [vec![], vec![turn(1, 0)], vec![turn(1, 1)], vec![]];
        let authors = walk_back(&files, &steps, &[2], |older, newer| {
            assert_ne!((older, newer), ("a,b,c", "a,b"), "never compared: it jumps");
            ok(older, newer)
        });
        assert_eq!(authors.expect("walks"), [turns(&[turn(1, 0)])]);
    }

    #[test]
    fn a_file_not_there_before_or_binary_is_all_the_steps() {
        let file = |lines: &str| Some(lines.to_string());
        let steps = [vec![], vec![turn(1, 0)], vec![turn(2, 0)]];
        let absent = [file("z"), None, file("a,b")];
        let authors = walk_back(&absent, &steps, &[1, 2], ok).expect("walks");
        assert_eq!(authors, [turns(&[turn(2, 0)]), turns(&[turn(2, 0)])]);
        let binary = [file("a"), file("binary"), file("binary,a")];
        let authors = walk_back(&binary, &steps, &[2], ok).expect("walks");
        assert_eq!(authors, [turns(&[turn(2, 0)])]);
        // Not in the file now, as a file too large to keep: nothing can be said.
        let gone = [file("a"), None];
        let authors = walk_back(&gone, &steps, &[1], ok).expect("walks");
        assert_eq!(authors, [LineAuthor::Earlier]);
    }

    #[test]
    fn lines_next_to_each_other_by_one_author_make_one_run() {
        let one = turns(&[turn(1, 0)]);
        let authors = vec![
            one.clone(),
            one.clone(),
            LineAuthor::Outside,
            one.clone(),
            one.clone(),
        ];
        let run = |from, to, by: &LineAuthor| AuthorRun {
            from,
            to,
            by: by.clone(),
        };
        assert_eq!(
            runs(&[1, 2, 3, 4, 7], authors),
            [
                run(1, 2, &one),
                run(3, 3, &LineAuthor::Outside),
                run(4, 4, &one),
                run(7, 7, &one)
            ]
        );
    }

    #[test]
    fn the_turns_named_are_described_in_the_order_they_began() {
        let checkpoints = [
            checkpoint(4, 0, Side::Before, 30),
            checkpoint(2, 5, Side::Before, 10),
        ];
        let named = BTreeSet::from([turn(4, 0), turn(2, 5)]);
        let described = described(&named, &by_session(&checkpoints), &[2, 3, 4], |id| {
            format!("session {id}")
        });
        let said: Vec<(i64, usize, &str, usize, &str)> = described
            .iter()
            .map(|turn| {
                let (title, words) = (turn.title.as_str(), turn.words.as_str());
                (turn.session, turn.place, title, turn.message, words)
            })
            .collect();
        assert_eq!(
            said,
            [
                (2, 0, "session 2", 5, "message 5"),
                (4, 2, "session 4", 0, "message 0")
            ]
        );
    }

    #[test]
    fn the_command_line_shows_who_wrote_each_added_line_beside_it() {
        let diff = "diff --git a/n b/n\n@@ -1,2 +1,4 @@\n a\n+b\n+c\n-d\n+e";
        let authors = LineAuthors {
            turns: vec![AuthorTurn {
                session: 12,
                place: 0,
                title: "Fix it".to_string(),
                message: 3,
                words: "fix the bug".to_string(),
            }],
            runs: vec![
                AuthorRun {
                    from: 2,
                    to: 2,
                    by: turns(&[turn(12, 3), turn(14, 0)]),
                },
                AuthorRun {
                    from: 3,
                    to: 3,
                    by: LineAuthor::Outside,
                },
                AuthorRun {
                    from: 4,
                    to: 4,
                    by: LineAuthor::Earlier,
                },
            ],
        };
        let shown = annotated(diff, &authors);
        let expected = [
            "               diff --git a/n b/n",
            "               @@ -1,2 +1,4 @@",
            "                a",
            "#12 t3+#14 t0  +b",
            "outside        +c",
            "               -d",
            "               +e",
            "",
            "  #12 t3: Fix it, the turn of \"fix the bug\"",
            "  outside: between turns, by hand, a hook or a git pull",
            "  none: from before the oldest checkpoint kept",
        ];
        assert_eq!(shown, expected.join("\n"));
        // Every added line from earlier: no column, but said, so the flag is seen to be read.
        let earlier = LineAuthors {
            turns: vec![],
            runs: vec![AuthorRun {
                from: 2,
                to: 4,
                by: LineAuthor::Earlier,
            }],
        };
        let said = "\n\n  none: from before the oldest checkpoint kept";
        assert_eq!(annotated(diff, &earlier), format!("{diff}{said}"));
        // A diff that adds nothing names no one.
        let nothing = LineAuthors {
            turns: vec![],
            runs: vec![],
        };
        let removed = "diff --git a/n b/n\n@@ -1 +0,0 @@\n-a";
        assert_eq!(annotated(removed, &nothing), removed);
    }

    #[test]
    fn who_wrote_a_line_is_said_by_its_kind() {
        let said = serde_json::to_value(LineAuthors {
            turns: vec![],
            runs: vec![AuthorRun {
                from: 1,
                to: 2,
                by: turns(&[turn(3, 1)]),
            }],
        })
        .expect("serialises");
        let expected = serde_json::json!({
            "turns": [],
            "runs": [{ "from": 1, "to": 2, "by": {
                "kind": "turns", "turns": [{ "session": 3, "message": 1 }] } }],
        });
        assert_eq!(said, expected);
        let outside = serde_json::to_value(LineAuthor::Outside).expect("serialises");
        assert_eq!(outside, serde_json::json!({ "kind": "outside" }));
        let earlier = serde_json::to_value(LineAuthor::Earlier).expect("serialises");
        assert_eq!(earlier, serde_json::json!({ "kind": "earlier" }));
    }
}
