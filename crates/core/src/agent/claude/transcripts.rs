//! Claude Code's own transcripts, read to take in a conversation started outside Swarmed (#710).
//!
//! Claude Code keeps each conversation as a file of JSON lines,
//! `projects/<folder>/<id>.jsonl` in its home, the folder named after the path the
//! conversation runs in ([`folder_name`]) and `<id>` being Claude Code's own id for it, the
//! one `--resume` takes. Across every folder, [`candidates`] finds the transcripts by their
//! names alone, [`peek`] passes over one whose folder is gone, [`listed_at`] reads one as it
//! is listed, [`earlier_at`] into the events a session shows, and [`find`] finds one by its
//! id. [`conversations`] and [`earlier`] do the same for the folders asked about. [`running`]
//! and [`held_elsewhere`] tell which a live Claude Code process holds, so that none is driven
//! twice.
//!
//! - **Read only.** Nothing is written into Claude Code's files, and Swarmed copies no
//!   transcript: a conversation taken in goes on in Claude Code's own file, or in the copy
//!   Claude Code makes of it under a new id (`--fork-session`), which leaves the file it came
//!   from as it was.
//! - **Only `~/.claude`**, beside Claude Code's config file (`Paths::claude_home`), never
//!   `$CLAUDE_CONFIG_DIR`: Swarmed removes `CLAUDE*` variables from the Claude Code it starts
//!   (`apply_auth`), so a conversation kept under another folder could not be resumed by it.
//! - **The folder a conversation ran in** is the `cwd` its lines record that names the folder
//!   its transcript is kept in, else the first `cwd` recorded. A conversation Claude Code
//!   moves, into a worktree it makes (`-w`) or to another folder (`/cd`), is kept under the
//!   folder it moved to, while its first lines record the one it left; later ones also follow
//!   the agent into subfolders, which name no folder of their own. Claude Code cuts a name
//!   longer than [`NAME_KEPT`] characters to that many, then adds a `-` and a hash of the path
//!   (Bun's, not worked out here): a `cwd` whose name begins the same names such a folder.
//!   Claude Code records the path with its links followed, which the core asks about beside
//!   the path as Swarmed writes it.
//! - **Asked about a folder** ([`conversations`], [`earlier`]), only the folder of its name is
//!   looked in, and a conversation of another folder there is not its: names collide
//!   (`/a/b-c` and `/a/b/c` are both `-a-b-c`). A path whose name Claude Code shortened is
//!   missed so, as in `memories.rs`; [`candidates`] looks in every folder and finds it.
//! - **Listed by name first** ([`candidates`]): every transcript of the folders whose names a
//!   filter passes is found by its file's name and when it changed alone, newest first, and
//!   the conversations to skip are passed over by name, unread. One whose first `cwd` is gone,
//!   such as a removed worktree's, is passed over once its first lines are read ([`peek`]), so
//!   that only what may be shown is read whole. An id kept in two folders is the newest's, as
//!   [`find`] finds it, so that what is listed is what a take-in reads and resumes.
//! - **A conversation is a prompt and a reply.** One the user typed nothing in, or that nothing
//!   answered, is not listed: such as one Claude Code's own screens leave, opened from a
//!   session's terminal on `/vim` and the like, whose command counts as typed.
//! - **The main chain only.** Each line names the one it follows (`parentUuid`), and a rewind
//!   leaves the branch it abandoned in the file. The chain ends at the last line of the user's
//!   or the agent's that is not a sub-agent's (`isSidechain`), is followed back over lines of
//!   any type, across a compaction through `logicalParentUuid` where `parentUuid` is null, and
//!   is read in the file's order. A file with no such line is a sub-agent's, not a
//!   conversation; Claude Code 2.1.333 keeps those in a folder beside the transcript, which is
//!   not looked in, as it keeps its memory in a `memory` folder there.
//! - **What the user typed** is a `user` line whose content is a string or text blocks (an
//!   image's block is left out), with no tool result in it (`toolUseResult`, `tool_result`),
//!   not Claude Code's own (`isMeta`, `isSidechain`, `isCompactSummary`, a `promptSource` of
//!   `system`, an `origin` other than `human`, such as a task notification or a peer's
//!   message), and not in Claude Code's own wording ([`OWN_WORDING`]: an interruption marker,
//!   a local command's output). A slash command is shown as typed, `/name args`, and a shell
//!   command typed with `!` as `!command`. Each is an [`AgentEvent::UserMessage`] marked
//!   `outside`.
//! - **What the agent did** is read as a running session's lines are (`parse_message`): its
//!   text, thinking and tool calls, and the tools' results. Nothing else is kept. Images a tool
//!   returned are not carried, only the `[image]` in the result's text: they would not be
//!   stored anyway.
//! - **Turns** end with an [`AgentEvent::TurnDone`] before each prompt that follows anything of
//!   a reply, and once at the end after a reply. What they cost is not known: their cost is
//!   `None`, counted apart and never as free. Claude Code's running total of the
//!   conversation, its last `cost-state` line, is [`Earlier::cost_before`].
//! - **Lenient.** A line or block of a kind not named here is passed over, as is one that
//!   cannot be read: never an error.
//! - **Large files.** A transcript can be hundreds of megabytes, mostly tools' results. It is
//!   read line by line, only the fields used are kept, and [`earlier`] reads it twice, once
//!   for its chain and once for the lines on it, rather than hold it.
//! - **A copy looks like any conversation.** Claude Code 2.1.333 writes a fork's lines,
//!   those it copied too, with the fork's folder, id and branch, so that its transcript is of
//!   the folder it was forked in and names nothing of the one it came from but, on copied
//!   replies, `requestSessionId`, which is not read. Its running total goes on from the
//!   conversation it came from, as a resumed one's does.
//!
//! **Running conversations.** Claude Code writes a record of each of its processes,
//! `sessions/<pid>.json` in its home, with the conversation it holds (`sessionId`) and when
//! the process started (`procStart`, from `LC_ALL=C TZ=UTC ps -o lstart= -p <pid>` on macOS).
//! A record counts while its process lives and started then: one left behind by a process
//! that ended without removing it names a pid that may be another's since. A `procStart` in
//! another form (on Linux Claude Code reads `/proc` instead) cannot be compared, so there the
//! process living is enough. Where `ps` cannot be asked, or cannot tell (`BusyBox` knows
//! neither option), `/proc` says whether the process lives; with neither, the record counts,
//! unchecked ([`Holder::checked`]): better refused than driven twice. Only the `.json` records
//! are opened, never the `*.key` files beside them, which hold secrets, and nothing of a record
//! is logged. The Claude Code that Swarmed runs writes records too, which the core passes over
//! by its process ([`held_elsewhere`]).
//!
//! Plain `std` I/O and `ps` through `std::process`: this works without a Tokio runtime.

use std::cmp::{Ordering, Reverse};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fmt;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use serde::Deserialize;
use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

use super::{Pending, parse_message};
use crate::agent::{AgentEvent, Earlier, Listed};
use crate::error::Result;

/// How Claude Code's own wording starts where it stands in a `user` line: an interruption
/// marker, the output of a local command or of a shell command typed with `!`, a task's
/// notification, a reminder. None of it was typed.
const OWN_WORDING: [&str; 8] = [
    "[Request interrupted by user",
    "<local-command-stdout>",
    "<local-command-stderr>",
    "<local-command-caveat>",
    "<bash-stdout>",
    "<bash-stderr>",
    "<task-notification>",
    "<system-reminder>",
];

/// How many characters of a folder's name Claude Code keeps as they are ([`folder_name`]): it
/// cuts a longer one to these, then adds a `-` and a hash of the path.
pub(crate) const NAME_KEPT: usize = 200;

/// The name of Claude Code's folder for what it keeps of `path`, under `projects/` in its
/// home: the path with every character but an ASCII letter or digit made a `-`. One longer
/// than [`NAME_KEPT`] Claude Code shortens further, which this does not ([`kept_under`]).
pub(crate) fn folder_name(path: &Path) -> String {
    let named = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    path.to_string_lossy().chars().map(named).collect()
}

/// Whether Claude Code keeps what it keeps of the folder `cwd` in its folder named `stored`:
/// the one of `cwd`'s name, or for a name it shortens, one that begins with the
/// [`NAME_KEPT`] characters it keeps of it and a `-`.
fn kept_under(cwd: &Path, stored: &str) -> bool {
    let name = folder_name(cwd);
    if name == stored {
        return true;
    }
    let kept = name.get(..NAME_KEPT).filter(|_| name.len() > NAME_KEPT);
    let rest = kept.and_then(|kept| stored.strip_prefix(kept));
    rest.is_some_and(|rest| rest.starts_with('-'))
}

/// The name of the folder the transcript at `path` is kept in; nothing where it has none.
fn stored_name(path: &Path) -> &str {
    let folder = path.parent().and_then(Path::file_name);
    folder.and_then(OsStr::to_str).unwrap_or_default()
}

/// A transcript as it is found, before anything of it is read ([`candidates`]).
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    dead_code,
    reason = "read by the listing across every folder, which comes next (outside.rs)"
)]
pub(crate) struct Candidate {
    /// Claude Code's id for its conversation, from the file's name.
    pub(crate) id: String,
    /// The transcript.
    pub(crate) path: PathBuf,
    /// When it last changed, in seconds since 1970; 0 where the system cannot tell.
    pub(crate) changed_at: i64,
}

/// Every transcript of Claude Code's folders whose names `name_filter` passes, but for those
/// of the conversations in `skip`, passed over by name: found by their files' names and when
/// they changed alone, nothing of them read. Newest first, then by id; an id in two folders is
/// the newest's, as [`find`] finds it. Sub-agents' transcripts, in folders beside these, are
/// not looked in. None where Claude Code keeps nothing.
#[allow(
    dead_code,
    reason = "called by the listing across every folder, which comes next (outside.rs)"
)]
pub(crate) fn candidates(
    claude_home: &Path,
    name_filter: impl Fn(&str) -> bool,
    skip: &HashSet<String>,
) -> Vec<Candidate> {
    let folders = project_folders(claude_home).filter(|(name, _)| name_filter(name));
    let found = folders.flat_map(|(_, folder)| transcripts_in(&folder));
    let unskipped = found.filter(|(id, _)| !skip.contains(id));
    let mut found: Vec<Candidate> = unskipped
        .map(|(id, path)| {
            let changed_at = changed_at(&path).unwrap_or_default();
            Candidate {
                id,
                path,
                changed_at,
            }
        })
        .collect();
    found.sort_by(newest_first);
    let mut seen = HashSet::new();
    found.retain(|candidate| seen.insert(candidate.id.clone()));
    found
}

/// The one changed last first, then by id, then by path, so that the order holds from one
/// reading to the next.
fn newest_first(a: &Candidate, b: &Candidate) -> Ordering {
    let changed = b.changed_at.cmp(&a.changed_at);
    changed.then_with(|| (&a.id, &a.path).cmp(&(&b.id, &b.path)))
}

/// Claude Code's folders under `projects/` in its home, each with its name. One whose name is
/// not text is not one Claude Code named.
fn project_folders(claude_home: &Path) -> impl Iterator<Item = (String, PathBuf)> {
    let projects = claude_home.join("projects");
    let entries = std::fs::read_dir(projects).into_iter().flatten().flatten();
    let folders = entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
    folders.filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.path())))
}

/// When the file at `path` last changed, in seconds since 1970, if the system tells.
fn changed_at(path: &Path) -> Option<i64> {
    let modified = std::fs::metadata(path)
        .and_then(|file| file.modified())
        .ok()?;
    let since = modified.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_secs()).ok()
}

/// The transcript of Claude Code's conversation `id`: the newest file of its name in any of
/// its folders. `None` where there is none, or for an id Claude Code could not have given.
#[allow(
    dead_code,
    reason = "called by the take-in of a copy, which comes next (outside.rs)"
)]
pub(crate) fn find(claude_home: &Path, id: &str) -> Option<PathBuf> {
    if !plain(id) {
        return None;
    }
    let name = format!("{id}.jsonl");
    let named = project_folders(claude_home).map(|(_, folder)| folder.join(&name));
    let files = named.filter(|path| std::fs::symlink_metadata(path).is_ok_and(|f| f.is_file()));
    files.max_by_key(|path| (changed_at(path).unwrap_or_default(), Reverse(path.clone())))
}

/// The folder the transcript at `path` records first, if it is still there. It is read only
/// as far as the first line that records one, so that a transcript whose folder is gone, such
/// as a removed worktree's, is passed over without reading the rest. `None` too for one that
/// records none, or cannot be read.
#[allow(
    dead_code,
    reason = "called by the listing across every folder, which comes next (outside.rs)"
)]
pub(crate) fn peek(path: &Path) -> Option<PathBuf> {
    let reader = BufReader::new(File::open(path).ok()?);
    let mut lines = reader.split(b'\n').map_while(io::Result::ok);
    let first = lines.find_map(|line| serde_json::from_slice::<Recorded>(&line).ok()?.cwd)?;
    first.is_dir().then_some(first)
}

/// What [`peek`] reads of a line: only the folder it records.
#[derive(Deserialize)]
struct Recorded {
    #[serde(default)]
    cwd: Option<PathBuf>,
}

/// The conversation in the transcript at `path`, as it is listed, in the folder it ran in:
/// if the transcript is one by its name, the user typed anything in it and something
/// answered. Whether a live process holds it is not read: `open_elsewhere` is `None`.
#[allow(
    dead_code,
    reason = "called by the listing across every folder, which comes next (outside.rs)"
)]
pub(crate) fn listed_at(path: &Path) -> Option<Listed> {
    listed(transcript_id(path)?, path)
}

/// The conversation in the transcript at `path`, read into the events a session shows of it,
/// with Claude Code's running total of its cost. A transcript that cannot be read is an error.
#[allow(
    dead_code,
    reason = "called by the take-in of a copy, which comes next (outside.rs)"
)]
pub(crate) fn earlier_at(path: &Path) -> Result<Earlier> {
    let scan = scan(path)?;
    Ok(replayed(path, &scan)?)
}

/// Claude Code's conversations of the folders `cwds`, newest first: one per transcript of one
/// of them ([`Scan::folder`]) that holds a prompt the user typed and a reply. Those whose ids
/// are in `skip` are passed over unread: the core passes the ids its own sessions hold. Which
/// a live process holds is read once for all of them. None of a folder Claude Code keeps
/// nothing of.
pub(crate) fn conversations(
    claude_home: &Path,
    cwds: &[PathBuf],
    skip: &HashSet<String>,
) -> Vec<Listed> {
    let mut listed: Vec<Listed> = cwds
        .iter()
        .flat_map(|cwd| of_folder(claude_home, cwd, skip))
        .collect();
    if listed.is_empty() {
        return listed;
    }
    let running = running(claude_home);
    for conversation in &mut listed {
        conversation.open_elsewhere = Some(running.contains_key(&conversation.id));
    }
    listed.sort_by(|a, b| b.changed_at.cmp(&a.changed_at).then(a.id.cmp(&b.id)));
    listed
}

/// The conversations of the folder `cwd`, but for those in `skip`, as they are listed.
fn of_folder(claude_home: &Path, cwd: &Path, skip: &HashSet<String>) -> Vec<Listed> {
    let folder = claude_home.join("projects").join(folder_name(cwd));
    let found = transcripts_in(&folder).filter(|(id, _)| !skip.contains(id));
    let listed = found.filter_map(|(id, path)| listed(id, &path));
    listed.filter(|listed| listed.cwd == cwd).collect()
}

/// The conversation `id` of `cwd`, read into the events a session shows of it, with Claude
/// Code's running total of its cost. A transcript that is not there, or that ran in another
/// folder ([`Scan::folder`]), is an error.
pub(crate) fn earlier(claude_home: &Path, cwd: &Path, id: &str) -> Result<Earlier> {
    let missing = || {
        let said = format!("Claude Code has no conversation {id} in {}", cwd.display());
        io::Error::new(io::ErrorKind::NotFound, said)
    };
    if !plain(id) {
        return Err(missing().into());
    }
    let folder = claude_home.join("projects").join(folder_name(cwd));
    let path = folder.join(format!("{id}.jsonl"));
    let scan = scan(&path)?;
    if scan.folder(stored_name(&path)) != Some(cwd) {
        return Err(missing().into());
    }
    Ok(replayed(&path, &scan)?)
}

/// The earlier conversation in the transcript at `path`, of which `scan` is what it holds.
fn replayed(path: &Path, scan: &Scan) -> io::Result<Earlier> {
    let events = replay(path, &scan.chain())?;
    Ok(Earlier {
        events,
        cost_before: scan.cost,
    })
}

/// The conversations live Claude Code processes hold, by Claude Code's id, each with the id of
/// its process; one whose process could not be checked among them. A record that cannot be
/// read is passed over.
pub(crate) fn running(claude_home: &Path) -> HashMap<String, u32> {
    let live = records(claude_home).filter_map(|record| {
        let holder = standing(&record, started(OsStr::new(PS), record.pid))?;
        Some((record.session_id, holder.pid))
    });
    live.collect()
}

/// A Claude Code process that holds a conversation, as its record says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Holder {
    /// The process.
    pub(crate) pid: u32,
    /// Whether it was found to live. `false` where neither `ps` nor `/proc` could tell: it is
    /// taken to hold the conversation all the same.
    pub(crate) checked: bool,
}

/// The live Claude Code process that holds conversation `id`, if one does, or one that could
/// not be checked; but for process `passed_over`, if any: the core's own, which writes records
/// too.
pub(crate) fn held_elsewhere(
    claude_home: &Path,
    id: &str,
    passed_over: Option<u32>,
) -> Option<Holder> {
    held_asking(claude_home, id, passed_over, OsStr::new(PS))
}

/// [`held_elsewhere`], asking the program `ps` when each process started.
fn held_asking(
    claude_home: &Path,
    id: &str,
    passed_over: Option<u32>,
    ps: &OsStr,
) -> Option<Holder> {
    let holds = |record: &Record| record.session_id == id && Some(record.pid) != passed_over;
    let mut holding = records(claude_home).filter(holds);
    holding.find_map(|record| standing(&record, started(ps, record.pid)))
}

/// The transcripts directly in `folder`, each with its id. Sub-agents' are in folders beside
/// them, which are not looked in. What it gives borrows nothing of `folder`.
fn transcripts_in(folder: &Path) -> impl Iterator<Item = (String, PathBuf)> + use<> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let files = entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()));
    files.filter_map(|entry| {
        let path = entry.path();
        let id = transcript_id(&path)?;
        Some((id, path))
    })
}

/// The id of the conversation in the transcript at `path`, if it is one by its name.
fn transcript_id(path: &Path) -> Option<String> {
    if path.extension() != Some(OsStr::new("jsonl")) {
        return None;
    }
    let id = path.file_stem()?.to_str()?;
    plain(id).then(|| id.to_string())
}

/// Whether `id` is one Claude Code could have given, of letters, digits, `-` and `_`: one that
/// names a file in the folder and nothing beyond it.
fn plain(id: &str) -> bool {
    let named = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    !id.is_empty() && id.chars().all(named)
}

/// The conversation `id` in the transcript at `path`, as it is listed, in the folder it ran in
/// ([`Scan::folder`]), if the user typed anything in it and something answered.
fn listed(id: String, path: &Path) -> Option<Listed> {
    let scan = scan(path).ok()?;
    let cwd = scan.folder(stored_name(path))?.to_path_buf();
    let chain = scan.chain();
    if !chain.iter().any(|node| node.replies()) {
        return None;
    }
    let first_message = chain.iter().find_map(|node| node.prompt())?.to_string();
    let messages = chain
        .iter()
        .map(|node| node.said())
        .fold(0, u32::saturating_add);
    Some(Listed {
        id,
        cwd,
        title: scan.title,
        first_message: Some(first_message),
        changed_at: changed_at(path),
        messages: Some(messages),
        open_elsewhere: None,
    })
}

/// What a transcript holds of its conversation, as far as listing it and finding its main
/// chain need.
#[derive(Default)]
struct Scan {
    /// The lines that can be part of a chain, by their `uuid`.
    nodes: HashMap<String, Node>,
    /// The last line of the user's or the agent's that is not a sub-agent's: where the main
    /// chain ends.
    leaf: Option<String>,
    /// Every folder its lines record, each once, in the order first recorded.
    cwds: Vec<PathBuf>,
    /// The title Claude Code gave it last.
    title: Option<String>,
    /// Claude Code's running total of its cost, last said.
    cost: Option<f64>,
}

/// A line of a transcript that can be part of its chain.
struct Node {
    /// Where it is in the file, counted in lines from 0.
    at: usize,
    /// The line it follows: `parentUuid`, or across a compaction `logicalParentUuid`.
    follows: Option<String>,
    /// What it gives.
    kind: Kind,
}

/// What a line of a transcript gives to the conversation shown.
enum Kind {
    /// A prompt the user typed, as shown.
    Prompt(String),
    /// What the agent said, holding this many texts, or tools' results: read again in full to
    /// be shown.
    Reply { texts: u32 },
    /// Nothing, such as an attachment or a line of Claude Code's own: passed over.
    Other,
}

impl Node {
    /// The prompt the user typed that this is, as shown.
    fn prompt(&self) -> Option<&str> {
        match &self.kind {
            Kind::Prompt(text) => Some(text),
            Kind::Reply { .. } | Kind::Other => None,
        }
    }

    /// Whether it is something of a reply: what the agent said or did, or a tool's result.
    fn replies(&self) -> bool {
        matches!(self.kind, Kind::Reply { .. })
    }

    /// How many [`AgentEvent::UserMessage`]s and [`AgentEvent::Text`]s it gives.
    fn said(&self) -> u32 {
        match self.kind {
            Kind::Prompt(_) => 1,
            Kind::Reply { texts } => texts,
            Kind::Other => 0,
        }
    }
}

/// Reads the transcript at `path` for its chain, its start and what is said of it.
fn scan(path: &Path) -> io::Result<Scan> {
    let mut scan = Scan::default();
    let reader = BufReader::new(File::open(path)?);
    for (at, line) in reader.split(b'\n').enumerate() {
        // A line that is not one of those read here is passed over.
        if let Ok(line) = serde_json::from_slice::<Line>(&line?) {
            scan.add(at, line);
        }
    }
    Ok(scan)
}

impl Scan {
    /// Takes in `line`, the line `at` of the transcript.
    fn add(&mut self, at: usize, mut line: Line) {
        if let Some(cwd) = line.cwd.take().filter(|cwd| !self.cwds.contains(cwd)) {
            self.cwds.push(cwd);
        }
        if line.kind == "ai-title" && line.ai_title.is_some() {
            self.title = line.ai_title.take();
        }
        if line.kind == "cost-state" && line.total_cost_usd.is_some() {
            self.cost = line.total_cost_usd;
        }
        let Some(uuid) = line.uuid.take() else {
            return;
        };
        let spoken = matches!(line.kind.as_str(), "user" | "assistant");
        if spoken && !marked(line.is_sidechain) {
            self.leaf = Some(uuid.clone());
        }
        let follows = line
            .parent_uuid
            .take()
            .or_else(|| line.logical_parent_uuid.take());
        let kind = line.gives();
        self.nodes.insert(uuid, Node { at, follows, kind });
    }

    /// The folder the conversation ran in, its transcript being kept in Claude Code's folder
    /// named `stored`: the one recorded that is kept there ([`kept_under`]), else the first
    /// recorded. `None` where no line records one.
    fn folder(&self, stored: &str) -> Option<&Path> {
        let kept = self.cwds.iter().find(|cwd| kept_under(cwd, stored));
        kept.or_else(|| self.cwds.first()).map(PathBuf::as_path)
    }

    /// The lines of the main chain, in the file's order.
    fn chain(&self) -> Vec<&Node> {
        let back = |uuid: &&str| self.nodes.get(*uuid)?.follows.as_deref();
        let mut seen = HashSet::new();
        let walked = std::iter::successors(self.leaf.as_deref(), back);
        let unseen = walked.take_while(|uuid| seen.insert(*uuid));
        let mut chain: Vec<&Node> = unseen.map_while(|uuid| self.nodes.get(uuid)).collect();
        chain.sort_unstable_by_key(|node| node.at);
        chain
    }
}

/// The events of the lines of `chain`, read again in full from the transcript at `path`.
fn replay(path: &Path, chain: &[&Node]) -> io::Result<Vec<AgentEvent>> {
    let mut turns = Turns::default();
    if chain.is_empty() {
        return Ok(turns.end());
    }
    let pending = Pending::default();
    let mut steps = chain.iter().peekable();
    let reader = BufReader::new(File::open(path)?);
    for (at, line) in reader.split(b'\n').enumerate() {
        let line = line?;
        let Some(node) = steps.next_if(|node| node.at == at) else {
            continue;
        };
        match &node.kind {
            Kind::Prompt(text) => turns.prompt(text.clone()),
            Kind::Reply { .. } => turns.reply(replied(&line, &pending)),
            Kind::Other => {}
        }
        if steps.peek().is_none() {
            break;
        }
    }
    Ok(turns.end())
}

/// What the agent said or did in `line`, or a tool's result in it, as a running session's
/// events of the kinds an earlier conversation shows.
fn replied(line: &[u8], pending: &Pending) -> Vec<AgentEvent> {
    let Ok(message) = serde_json::from_slice::<Value>(line) else {
        return Vec::new();
    };
    let events = parse_message(&message, pending).into_iter();
    events.filter_map(shown_earlier).collect()
}

/// `event`, if it is of a kind an earlier conversation shows. A tool's result keeps no images:
/// they are not carried.
fn shown_earlier(mut event: AgentEvent) -> Option<AgentEvent> {
    match &mut event {
        AgentEvent::ToolResult { returned, .. } => returned.clear(),
        AgentEvent::Text { .. } | AgentEvent::Thinking { .. } | AgentEvent::ToolUse { .. } => {}
        _ => return None,
    }
    Some(event)
}

/// The events of an earlier conversation as they are read, with each turn ended.
#[derive(Default)]
struct Turns {
    events: Vec<AgentEvent>,
    /// Whether anything of a reply came since the last prompt.
    replied: bool,
}

impl Turns {
    fn prompt(&mut self, text: String) {
        self.end_turn();
        self.events.push(typed_outside(text));
    }

    fn reply(&mut self, events: Vec<AgentEvent>) {
        self.replied |= !events.is_empty();
        self.events.extend(events);
    }

    fn end_turn(&mut self) {
        if std::mem::take(&mut self.replied) {
            self.events.push(AgentEvent::TurnDone {
                is_error: false,
                result: None,
                cost_usd: None,
                duration_ms: None,
                tokens: None,
            });
        }
    }

    fn end(mut self) -> Vec<AgentEvent> {
        self.end_turn();
        self.events
    }
}

/// A prompt the user typed outside Swarmed, before the conversation was taken in.
fn typed_outside(text: String) -> AgentEvent {
    AgentEvent::UserMessage {
        text,
        remote: false,
        outside: true,
        at_reset: false,
        after_error: false,
        from_session: None,
        scheduled: None,
        watched: None,
        pull_fix: None,
    }
}

/// What is read of a line of a transcript: only the fields used. The rest, which can be large,
/// is passed over without being kept.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Line {
    #[serde(rename = "type")]
    kind: String,
    uuid: Option<String>,
    parent_uuid: Option<String>,
    logical_parent_uuid: Option<String>,
    cwd: Option<PathBuf>,
    is_sidechain: Option<bool>,
    is_meta: Option<bool>,
    is_compact_summary: Option<bool>,
    tool_use_result: Option<IgnoredAny>,
    origin: Option<Origin>,
    prompt_source: Option<String>,
    message: Option<Message>,
    ai_title: Option<String>,
    #[serde(rename = "totalCostUSD")]
    total_cost_usd: Option<f64>,
}

/// Where a prompt came from, as Claude Code says it: `human`, or its own, such as
/// `task-notification` or `peer`.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Origin {
    kind: Option<String>,
}

/// A line's message, of which only the content is read.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Message {
    content: Content,
}

impl Line {
    /// What this line gives to the conversation shown.
    fn gives(&self) -> Kind {
        if let Some(text) = self.prompt() {
            return Kind::Prompt(text);
        }
        if marked(self.is_sidechain) {
            return Kind::Other;
        }
        match self.kind.as_str() {
            "assistant" => Kind::Reply {
                texts: self.blocks("text"),
            },
            "user" if self.blocks("tool_result") > 0 => Kind::Reply { texts: 0 },
            _ => Kind::Other,
        }
    }

    /// The prompt the user typed that this line is, as shown.
    fn prompt(&self) -> Option<String> {
        let origin = self
            .origin
            .as_ref()
            .and_then(|origin| origin.kind.as_deref());
        let own = [self.is_meta, self.is_sidechain, self.is_compact_summary]
            .into_iter()
            .any(marked);
        let typed = self.kind == "user"
            && !own
            && origin.is_none_or(|origin| origin == "human")
            && self.prompt_source.as_deref() != Some("system")
            && self.tool_use_result.is_none()
            && self.blocks("tool_result") == 0;
        if !typed {
            return None;
        }
        let text = match &self.message.as_ref()?.content {
            Content::Text(text) => text.clone(),
            Content::Blocks(blocks) => texts(blocks),
            Content::Block(_) | Content::Nothing => return None,
        };
        as_typed(&text)
    }

    /// How many blocks of kind `kind` the message holds.
    fn blocks(&self, kind: &str) -> u32 {
        let Some(Content::Blocks(blocks)) = self.message.as_ref().map(|message| &message.content)
        else {
            return 0;
        };
        let of_kind = blocks.iter().filter(|block| block.is(kind));
        of_kind.fold(0, |count, _| count.saturating_add(1))
    }
}

/// Whether a flag Claude Code sets on a line is set.
fn marked(flag: Option<bool>) -> bool {
    flag == Some(true)
}

/// The text of a prompt's blocks, one block a line. An image's block is left out.
fn texts(blocks: &[Block]) -> String {
    let texts = blocks.iter().filter(|block| block.is("text"));
    let said: Vec<&str> = texts.filter_map(|block| block.text.as_deref()).collect();
    said.join("\n")
}

/// What the user typed, as shown, from the text of a `user` line: a slash command as
/// `/name args`, a shell command typed with `!` as `!command`. `None` for Claude Code's own
/// wording, and for nothing.
fn as_typed(text: &str) -> Option<String> {
    let start = text.trim_start();
    if OWN_WORDING.iter().any(|own| start.starts_with(own)) {
        return None;
    }
    if start.starts_with("<command-name>") || start.starts_with("<command-message>") {
        let name = between(start, "<command-name>", "</command-name>")?;
        let args = between(start, "<command-args>", "</command-args>").unwrap_or_default();
        return Some(slash_command(name, args));
    }
    if start.starts_with("<bash-input>") {
        let command = between(start, "<bash-input>", "</bash-input>")?;
        return Some(format!("!{command}"));
    }
    (!start.trim_end().is_empty()).then(|| text.to_string())
}

/// A slash command as the user typed it.
fn slash_command(name: &str, args: &str) -> String {
    let name = name.trim();
    let slash = if name.starts_with('/') { "" } else { "/" };
    match args.trim() {
        "" => format!("{slash}{name}"),
        args => format!("{slash}{name} {args}"),
    }
}

/// What stands between the first `open` in `text` and the `close` after it.
fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(open)?;
    let (inside, _) = rest.split_once(close)?;
    Some(inside)
}

/// A value read leniently: a string as it is, a list as the blocks in it, an object as a block,
/// and anything else as nothing, passed over unread.
#[derive(Default)]
enum Content {
    /// A string.
    Text(String),
    /// A list, of which only the objects are kept, as blocks.
    Blocks(Vec<Block>),
    /// An object.
    Block(Block),
    /// Anything else.
    #[default]
    Nothing,
}

/// One block of a message's content, of which only its kind and any text are kept.
#[derive(Default)]
struct Block {
    kind: Option<String>,
    text: Option<String>,
}

impl Block {
    fn is(&self, kind: &str) -> bool {
        self.kind.as_deref() == Some(kind)
    }
}

impl Content {
    fn into_block(self) -> Option<Block> {
        match self {
            Self::Block(block) => Some(block),
            Self::Text(_) | Self::Blocks(_) | Self::Nothing => None,
        }
    }

    fn into_text(self) -> Option<String> {
        match self {
            Self::Text(text) => Some(text),
            Self::Blocks(_) | Self::Block(_) | Self::Nothing => None,
        }
    }
}

impl<'de> Deserialize<'de> for Content {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        deserializer.deserialize_any(Lenient)
    }
}

/// Reads a [`Content`].
struct Lenient;

impl<'de> Visitor<'de> for Lenient {
    type Value = Content;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("any value")
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> std::result::Result<Content, E> {
        Ok(Content::Nothing)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> std::result::Result<Content, E> {
        Ok(Content::Nothing)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> std::result::Result<Content, E> {
        Ok(Content::Nothing)
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> std::result::Result<Content, E> {
        Ok(Content::Nothing)
    }

    fn visit_unit<E: de::Error>(self) -> std::result::Result<Content, E> {
        Ok(Content::Nothing)
    }

    fn visit_str<E: de::Error>(self, text: &str) -> std::result::Result<Content, E> {
        Ok(Content::Text(text.to_string()))
    }

    fn visit_string<E: de::Error>(self, text: String) -> std::result::Result<Content, E> {
        Ok(Content::Text(text))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Content, A::Error> {
        let mut blocks = Vec::new();
        while let Some(element) = seq.next_element::<Content>()? {
            blocks.extend(element.into_block());
        }
        Ok(Content::Blocks(blocks))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Content, A::Error> {
        let mut block = Block::default();
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "type" => block.kind = map.next_value::<Content>()?.into_text(),
                "text" => block.text = map.next_value::<Content>()?.into_text(),
                // A tool's result in its block, which can be large, is not kept.
                _ => map.next_value::<IgnoredAny>().map(|_| ())?,
            }
        }
        Ok(Content::Block(block))
    }
}

/// What is read of Claude Code's record of one of its processes; nothing else of it is.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    pid: u32,
    session_id: String,
    #[serde(default)]
    proc_start: Option<String>,
}

/// Claude Code's records of its processes that can be read. Only files named `*.json` are
/// opened, never the `*.key` files beside them.
fn records(claude_home: &Path) -> impl Iterator<Item = Record> {
    let folder = claude_home.join("sessions");
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let named = entries
        .filter(|entry| Path::new(&entry.file_name()).extension() == Some(OsStr::new("json")));
    let files = named.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()));
    files.filter_map(|entry| {
        let text = std::fs::read_to_string(entry.path()).ok()?;
        serde_json::from_str(&text).ok()
    })
}

/// The process `record` names, if it holds the record's conversation, given how it stands by
/// `start`: it lives and is the one that wrote it, or it could not be checked. `None` if it is
/// gone, or is another that has its id since.
fn standing(record: &Record, start: Start) -> Option<Holder> {
    let checked = match start {
        Start::Gone => return None,
        Start::Unknown => false,
        Start::Lives => true,
        Start::At(started) => {
            let recorded = record.proc_start.as_deref().map(collapsed);
            // A start in another form than `ps`'s, which has spaces, cannot be compared.
            let same = |recorded: String| recorded == started || !recorded.contains(' ');
            recorded.is_none_or(same).then_some(true)?
        }
    };
    let pid = record.pid;
    Some(Holder { pid, checked })
}

/// The program asked when a process started.
const PS: &str = "ps";

/// How a process stands, as far as can be told.
enum Start {
    /// It lives, and started then, as `ps` says it.
    At(String),
    /// It lives, as `/proc` says, which tells nothing of when it started.
    Lives,
    /// There is no such process.
    Gone,
    /// Nothing could tell.
    Unknown,
}

/// When process `pid` started, as the program `ps` says it and Claude Code records it on
/// macOS: `lstart` in the C locale and in UTC, with each run of whitespace made one space
/// (`ps` pads a day before the 10th). `ps` says nothing at all of a process there is not, and
/// anything it says on its error output means it could not be asked so, as with `BusyBox`,
/// which knows neither option: then, as when it cannot be run, `/proc` is asked instead.
fn started(ps: &OsStr, pid: u32) -> Start {
    let asked = Command::new(ps)
        .args(["-o", "lstart=", "-p"])
        .arg(pid.to_string())
        .env("LC_ALL", "C")
        .env("TZ", "UTC")
        .stdin(Stdio::null())
        .output();
    let Ok(output) = asked else {
        return by_proc(pid);
    };
    let said = collapsed(&String::from_utf8_lossy(&output.stdout));
    if output.status.success() && !said.is_empty() {
        return Start::At(said);
    }
    let quiet = output.stderr.iter().all(u8::is_ascii_whitespace);
    if said.is_empty() && quiet {
        return Start::Gone;
    }
    by_proc(pid)
}

/// How process `pid` stands as `/proc` says it, where there is one (Linux); else nothing tells.
fn by_proc(pid: u32) -> Start {
    let proc = Path::new("/proc");
    if !proc.join("self").exists() {
        return Start::Unknown;
    }
    if proc.join(pid.to_string()).exists() {
        Start::Lives
    } else {
        Start::Gone
    }
}

/// `text` with each run of whitespace made one space, and none at its ends.
fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use serde_json::json;

    use super::*;

    /// Where the fixtures' conversations ran: a made-up path, which needs not be there.
    const CWD: &str = "/Users/someone/swarmed/demo/task-a";

    /// A conversation with a rewind, a slash command, a skill, an interruption, a task's
    /// notification, a peer's message, an image, a shell command, a sub-agent's lines and lines
    /// that are not read.
    const REWIND: (&str, &str) = (
        "7a3c51e0-0d1b-4c8e-9f2a-1b2c3d4e5f60",
        include_str!("../../../tests/fixtures/claude/rewind.jsonl"),
    );
    /// A conversation compacted halfway.
    const COMPACTED: (&str, &str) = (
        "8b4d62f1-1e2c-4d9f-8a3b-2c3d4e5f6071",
        include_str!("../../../tests/fixtures/claude/compacted.jsonl"),
    );
    /// A sub-agent's transcript.
    const SIDECHAIN: (&str, &str) = (
        "9c5e7302-2f3d-4eaf-9b4c-3d4e5f607182",
        include_str!("../../../tests/fixtures/claude/sidechain.jsonl"),
    );
    /// A conversation of `/Users/someone/swarmed/demo/task/a`, whose folder's name is the same.
    const ELSEWHERE: (&str, &str) = (
        "0d6f8413-3a4e-4fb0-8c5d-4e5f60718293",
        include_str!("../../../tests/fixtures/claude/elsewhere.jsonl"),
    );
    /// A conversation in which nothing was typed.
    const UNPROMPTED: (&str, &str) = (
        "1e70952a-4b5f-4ac1-9d6e-5f6071829304",
        include_str!("../../../tests/fixtures/claude/unprompted.jsonl"),
    );
    /// What Claude Code opened on `/vim` from a session's terminal leaves: a command that counts
    /// as typed, and its output, with no reply.
    const SCREEN: (&str, &str) = (
        "2f8a1b3c-4d5e-4f60-8a7b-9c0d1e2f3a4b",
        include_str!("../../../tests/fixtures/claude/screen.jsonl"),
    );

    /// The fixtures' folder, as the core asks about it.
    fn cwds() -> [PathBuf; 1] {
        [PathBuf::from(CWD)]
    }

    /// A Claude Code home with `transcripts`, each an id and its text, in the folder of
    /// [`CWD`].
    fn home_with(transcripts: &[(&str, &str)]) -> tempfile::TempDir {
        let home = tempfile::tempdir().expect("makes a folder");
        let folder = home
            .path()
            .join("projects")
            .join(folder_name(Path::new(CWD)));
        std::fs::create_dir_all(&folder).expect("makes the project's folder");
        for (id, text) in transcripts {
            std::fs::write(folder.join(format!("{id}.jsonl")), text).expect("writes");
        }
        home
    }

    /// Sets when the transcript `id` in `home` last changed, to `secs` after 1970.
    fn changed(home: &Path, id: &str, secs: u64) {
        let folder = home.join("projects").join(folder_name(Path::new(CWD)));
        let file = File::options()
            .write(true)
            .open(folder.join(format!("{id}.jsonl")));
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(secs);
        file.expect("opens")
            .set_modified(at)
            .expect("sets the time");
    }

    fn earlier_of(home: &Path, id: &str) -> Earlier {
        earlier(home, Path::new(CWD), id).expect("reads the conversation")
    }

    fn shown(events: &[AgentEvent]) -> Vec<String> {
        events.iter().map(shown_one).collect()
    }

    fn shown_one(event: &AgentEvent) -> String {
        let failed = |is_error: bool| ["", " failed"][usize::from(is_error)];
        match event {
            AgentEvent::UserMessage {
                text,
                outside: true,
                ..
            } => format!("typed: {text}"),
            AgentEvent::Text { text } => format!("text: {text}"),
            AgentEvent::Thinking { text } => format!("thinking: {text}"),
            AgentEvent::ToolUse { id, name, .. } => format!("tool {name} {id}"),
            AgentEvent::ToolResult {
                tool_use_id,
                content,
                is_error,
                ..
            } => format!("result {tool_use_id}{}: {content}", failed(*is_error)),
            AgentEvent::TurnDone {
                cost_usd: None,
                is_error: false,
                result: None,
                duration_ms: None,
                tokens: None,
            } => "turn done".to_string(),
            other => format!("unexpected: {other:?}"),
        }
    }

    /// What a `user` line with these fields is taken for.
    fn prompt_of(line: &Value) -> Option<String> {
        let line: Line = serde_json::from_value(line.clone()).expect("reads the line");
        line.prompt()
    }

    fn user(content: &Value) -> Value {
        json!({"type": "user", "uuid": "u1", "message": {"role": "user", "content": content}})
    }

    fn with(mut line: Value, key: &str, value: &Value) -> Value {
        line[key] = value.clone();
        line
    }

    #[test]
    fn a_folder_is_named_with_every_character_but_an_ascii_letter_or_digit_made_a_dash() {
        let named = folder_name(Path::new("/Users/a.b/My Code/swarmed_2"));
        assert_eq!(named, "-Users-a-b-My-Code-swarmed-2");
        let others = [CWD, "/Users/someone/swarmed/demo/task/a"];
        let named: Vec<String> = others
            .iter()
            .map(|path| folder_name(Path::new(path)))
            .collect();
        assert_eq!(named[0], named[1], "names collide, so a line's cwd decides");
    }

    #[test]
    fn the_earlier_conversation_is_its_main_chain_with_each_turn_ended() {
        let home = home_with(&[REWIND]);
        let earlier = earlier_of(home.path(), REWIND.0);
        assert_eq!(
            shown(&earlier.events),
            [
                "typed: Add a greeting to the demo page",
                "thinking: The page is index.html.",
                "tool Read toolu_01",
                "result toolu_01: <h1>Demo</h1>",
                "text: The page has a heading and nothing else.",
                "tool Edit toolu_02",
                "result toolu_02: The file has been updated.",
                "text: Added a greeting under the heading.",
                "turn done",
                // "Make it red" and its answer were rewound away.
                "typed: Make it bold instead",
                "text: Made the greeting bold.",
                "turn done",
                "typed: !git status",
                "typed: /model haiku",
                "typed: /review the greeting",
                "text: The greeting reads well.",
                "turn done",
                "typed: Now translate it",
                "tool Bash toolu_03",
                "result toolu_03 failed: The user doesn't want to proceed with this tool use. \
                 The tool use was rejected.",
                // The task's notification is Claude Code's, not the user's: the turn goes on.
                "text: The background check passed.",
                "turn done",
                "typed: Like this one",
                "text: Matched the picture.",
                "turn done",
            ]
        );
    }

    #[test]
    fn a_compaction_is_followed_back_through_its_logical_parent() {
        let home = home_with(&[COMPACTED]);
        let earlier = earlier_of(home.path(), COMPACTED.0);
        assert_eq!(
            shown(&earlier.events),
            [
                "typed: Write the release notes",
                "text: Wrote the notes.",
                "turn done",
                "typed: Shorten them",
                "text: Shortened the notes.",
                "turn done",
            ]
        );
    }

    #[test]
    fn the_last_cost_state_is_the_cost_before_and_no_turn_is_priced() {
        let home = home_with(&[REWIND, COMPACTED]);
        let rewound = earlier_of(home.path(), REWIND.0);
        // The rewound branch's 0.4 came before the last, 0.9.
        assert_eq!(rewound.cost_before, Some(0.9));
        assert_eq!(earlier_of(home.path(), COMPACTED.0).cost_before, Some(1.5));
        let ends = rewound.events.iter().filter_map(|event| match event {
            AgentEvent::TurnDone { cost_usd, .. } => Some(*cost_usd),
            _ => None,
        });
        assert_eq!(ends.collect::<Vec<_>>(), [None; 5]);
        let last = rewound.events.last().expect("has events");
        assert!(matches!(last, AgentEvent::TurnDone { .. }));
    }

    #[test]
    fn a_sub_agents_transcript_holds_no_conversation() {
        let home = home_with(&[SIDECHAIN]);
        assert_eq!(earlier_of(home.path(), SIDECHAIN.0), Earlier::default());
    }

    #[test]
    fn a_conversation_that_is_not_there_or_started_elsewhere_is_refused() {
        let home = home_with(&[REWIND, ELSEWHERE]);
        let cwd = Path::new(CWD);
        assert!(earlier(home.path(), cwd, ELSEWHERE.0).is_err());
        assert!(earlier(home.path(), cwd, "5f0c4a77-0000-4000-8000-000000000000").is_err());
        let beyond = format!("../{}/{}", folder_name(cwd), REWIND.0);
        assert!(
            earlier(home.path(), cwd, &beyond).is_err(),
            "an id names no path"
        );
    }

    #[test]
    fn typed_prompts_are_told_apart_from_claude_codes_own_lines() {
        let typed = user(&json!("Fix the build"));
        let said = Some("Fix the build".to_string());
        assert_eq!(prompt_of(&typed), said);
        let human = with(typed.clone(), "origin", &json!({"kind": "human"}));
        assert_eq!(prompt_of(&human), said);
        let flagged = ["isMeta", "isSidechain", "isCompactSummary"];
        for flag in flagged {
            assert_eq!(
                prompt_of(&with(typed.clone(), flag, &json!(true))),
                None,
                "{flag}"
            );
        }
        let notified = with(
            typed.clone(),
            "origin",
            &json!({"kind": "task-notification"}),
        );
        assert_eq!(prompt_of(&notified), None);
        let system = with(typed.clone(), "promptSource", &json!("system"));
        assert_eq!(prompt_of(&system), None);
        let result = with(typed.clone(), "toolUseResult", &json!({"stdout": ""}));
        assert_eq!(prompt_of(&result), None);
        let block = json!([{"type": "tool_result", "tool_use_id": "t1", "content": "done"}]);
        assert_eq!(prompt_of(&user(&block)), None);
        let assistant = with(typed, "type", &json!("assistant"));
        assert_eq!(prompt_of(&assistant), None);
    }

    #[test]
    fn claude_codes_own_wording_is_no_prompt_and_commands_are_shown_as_typed() {
        let own = [
            "[Request interrupted by user]",
            "[Request interrupted by user for tool use]",
            "<local-command-stdout>Set model to haiku</local-command-stdout>",
            "<local-command-caveat>Caveat: local commands.</local-command-caveat>",
            "<bash-stdout>clean</bash-stdout><bash-stderr></bash-stderr>",
            "<task-notification>\n<task-id>b1</task-id>\n</task-notification>",
            "  \n ",
        ];
        for text in own {
            assert_eq!(as_typed(text), None, "{text}");
        }
        let commands = [
            (
                "<command-name>/clear</command-name>\n<command-args></command-args>",
                "/clear",
            ),
            (
                "<command-message>model</command-message>\n<command-name>/model</command-name>\n\
                 <command-args>opus</command-args>",
                "/model opus",
            ),
            (
                "<command-name>review</command-name><command-args> a b </command-args>",
                "/review a b",
            ),
            ("<bash-input>git status</bash-input>", "!git status"),
            (
                "Say <command-name> in a sentence",
                "Say <command-name> in a sentence",
            ),
        ];
        for (text, typed) in commands {
            assert_eq!(as_typed(text).as_deref(), Some(typed), "{text}");
        }
    }

    #[test]
    fn a_prompts_images_are_left_out_and_odd_blocks_passed_over() {
        let image = json!({"type": "image", "source": {"type": "base64", "data": "AAAA"}});
        let with_image = json!([{"type": "text", "text": "Like this"}, image]);
        assert_eq!(prompt_of(&user(&with_image)).as_deref(), Some("Like this"));
        assert_eq!(prompt_of(&user(&json!([image]))), None);
        let odd =
            json!(["loose", 5, {"type": "text", "text": 5}, {"type": "text", "text": "kept"}]);
        assert_eq!(prompt_of(&user(&odd)).as_deref(), Some("kept"));
    }

    #[test]
    fn claude_codes_conversations_of_a_folder_are_listed_newest_first() {
        let home = home_with(&[REWIND, COMPACTED, SIDECHAIN, ELSEWHERE, UNPROMPTED, SCREEN]);
        changed(home.path(), COMPACTED.0, 1_796_000_000);
        changed(home.path(), REWIND.0, 1_796_100_000);
        // Nothing answered in the screen's: it is no conversation to carry on.
        let listed = conversations(home.path(), &cwds(), &HashSet::new());
        let ids: Vec<&str> = listed.iter().map(|one| one.id.as_str()).collect();
        assert_eq!(ids, [REWIND.0, COMPACTED.0]);
        let rewound = Listed {
            id: REWIND.0.to_string(),
            cwd: PathBuf::from(CWD),
            title: Some("Greeting, made bold".to_string()),
            first_message: Some("Add a greeting to the demo page".to_string()),
            changed_at: Some(1_796_100_000),
            messages: Some(13),
            open_elsewhere: Some(false),
        };
        assert_eq!(listed[0], rewound);
        assert_eq!(listed[1].title, None);
        assert_eq!(
            listed[1].first_message.as_deref(),
            Some("Write the release notes")
        );
    }

    #[test]
    fn the_count_is_of_the_messages_the_earlier_conversation_shows() {
        let home = home_with(&[REWIND, COMPACTED]);
        let said = |event: &&AgentEvent| {
            matches!(
                event,
                AgentEvent::UserMessage { .. } | AgentEvent::Text { .. }
            )
        };
        for listed in conversations(home.path(), &cwds(), &HashSet::new()) {
            let events = earlier_of(home.path(), &listed.id).events;
            let count = u32::try_from(events.iter().filter(said).count()).expect("fits");
            assert_eq!(listed.messages, Some(count), "{}", listed.id);
        }
    }

    #[test]
    fn conversations_to_skip_are_not_listed() {
        let home = home_with(&[REWIND, COMPACTED]);
        let skip = HashSet::from([REWIND.0.to_string()]);
        let listed = conversations(home.path(), &cwds(), &skip);
        let ids: Vec<&str> = listed.iter().map(|one| one.id.as_str()).collect();
        assert_eq!(ids, [COMPACTED.0]);
    }

    #[test]
    fn a_folder_claude_code_keeps_nothing_of_has_no_conversations() {
        let home = tempfile::tempdir().expect("makes a folder");
        assert_eq!(conversations(home.path(), &cwds(), &HashSet::new()), []);
    }

    /// When this process started, as Claude Code records it: `ps`'s `lstart` in the C locale and
    /// in UTC, padded as `ps` pads it.
    fn own_start() -> String {
        let output = Command::new("ps")
            .args(["-o", "lstart=", "-p"])
            .arg(std::process::id().to_string())
            .env("LC_ALL", "C")
            .env("TZ", "UTC")
            .output()
            .expect("runs ps");
        let said = String::from_utf8(output.stdout).expect("ps says text");
        said.trim_end().to_string()
    }

    /// The id of a process that ran and is gone.
    fn gone() -> u32 {
        let mut child = Command::new("true").spawn().expect("starts true");
        let pid = child.id();
        child.wait().expect("waits for it");
        pid
    }

    /// Writes Claude Code's record of process `pid` holding conversation `id`, named `name`.
    fn record(home: &Path, name: &str, pid: u32, id: &str, start: Option<&str>) {
        let folder = home.join("sessions");
        std::fs::create_dir_all(&folder).expect("makes the folder");
        let mut record = json!({"pid": pid, "sessionId": id, "kind": "interactive"});
        if let Some(start) = start {
            record["procStart"] = json!(start);
        }
        std::fs::write(folder.join(name), record.to_string()).expect("writes the record");
    }

    #[test]
    fn a_conversation_runs_while_the_process_that_recorded_it_lives() {
        let home = tempfile::tempdir().expect("makes a folder");
        let home = home.path();
        let (own, start) = (std::process::id(), own_start());
        assert!(start.contains(':'), "ps said when it started: {start}");
        record(home, &format!("{own}.json"), own, "live", Some(&start));
        record(home, "plain.json", own, "unstamped", None);
        record(home, "linux.json", own, "other-form", Some("123456789"));
        record(
            home,
            "reused.json",
            own,
            "reused",
            Some("Mon Jan  1 00:00:00 2001"),
        );
        let dead = gone();
        record(home, &format!("{dead}.json"), dead, "dead", Some(&start));
        // A key beside the records holds a record's shape here: it is never opened, so it
        // never counts.
        record(
            home,
            &format!("{own}.not-a-real-key.key"),
            own,
            "from-a-key",
            None,
        );
        std::fs::create_dir_all(home.join("sessions/folder.json")).expect("makes a folder");
        std::fs::write(home.join("sessions/broken.json"), "{\"pid\":").expect("writes");
        let expected = ["live", "unstamped", "other-form"].map(|id| (id.to_string(), own));
        assert_eq!(running(home), HashMap::from(expected));
        let checked = Some(Holder {
            pid: own,
            checked: true,
        });
        assert_eq!(held_elsewhere(home, "live", None), checked);
        for id in ["reused", "dead", "from-a-key", "nowhere"] {
            assert_eq!(held_elsewhere(home, id, None), None, "{id}");
        }
        // The process passed over, such as the Claude Code the core runs, holds nothing.
        assert_eq!(held_elsewhere(home, "live", Some(own)), None);
        assert_eq!(held_elsewhere(home, "live", Some(own + 1)), checked);
    }

    #[test]
    fn a_record_whose_process_nothing_can_check_counts_unchecked() {
        let home = tempfile::tempdir().expect("makes a folder");
        let home = home.path();
        let own = std::process::id();
        record(home, "own.json", own, "live", Some(&own_start()));
        let dead = gone();
        record(home, "dead.json", dead, "dead", Some(&own_start()));
        // Where `/proc` tells, one lives and the other is gone. Where nothing tells, the one
        // gone counts all the same, unchecked, so that none is driven twice.
        let proc_tells = Path::new("/proc/self").exists();
        let unchecked = Holder {
            pid: dead,
            checked: false,
        };
        let dead_expected = (!proc_tells).then_some(unchecked);
        // No `ps` to ask, and one that does not take the options asked, as with BusyBox:
        // `ls` reads them as files that are not there, and says so on its error output.
        for ps in ["no-such-ps-anywhere", "ls"].map(OsStr::new) {
            let live = held_asking(home, "live", None, ps).map(|holder| holder.pid);
            assert_eq!(live, Some(own), "{ps:?}");
            let dead_held = held_asking(home, "dead", None, ps);
            assert_eq!(dead_held, dead_expected, "{ps:?}");
        }
    }

    #[test]
    fn a_listed_conversation_says_whether_a_live_process_holds_it() {
        let home = home_with(&[REWIND, COMPACTED]);
        let own = std::process::id();
        record(home.path(), "1.json", own, REWIND.0, Some(&own_start()));
        let listed = conversations(home.path(), &cwds(), &HashSet::new());
        let open: HashMap<&str, Option<bool>> = listed
            .iter()
            .map(|one| (one.id.as_str(), one.open_elsewhere))
            .collect();
        let expected = HashMap::from([(REWIND.0, Some(true)), (COMPACTED.0, Some(false))]);
        assert_eq!(open, expected);
    }

    /// A transcript as Claude Code 2.1.333 records one of conversation `id`: lines of its own
    /// that record no folder, then each of `turns`, a prompt typed in a folder and its reply in
    /// the same, and its running total.
    fn recorded(id: &str, turns: &[(&str, &str)]) -> String {
        let mut lines = vec![
            json!({"type": "mode", "mode": "normal", "sessionId": id}),
            json!({"type": "queue-operation", "operation": "enqueue", "sessionId": id}),
        ];
        let mut parent: Option<String> = None;
        for (n, (cwd, prompt)) in turns.iter().enumerate() {
            let (asked, answered) = (format!("{id}-u{n}"), format!("{id}-a{n}"));
            lines.push(json!({
                "parentUuid": parent, "isSidechain": false, "type": "user",
                "message": {"role": "user", "content": prompt}, "promptSource": "typed",
                "origin": {"kind": "human"}, "uuid": asked, "cwd": cwd, "sessionId": id,
                "version": "2.1.333",
            }));
            lines.push(json!({
                "parentUuid": asked, "isSidechain": false, "type": "assistant",
                "message": {"role": "assistant", "content": [
                    {"type": "text", "text": format!("Done: {prompt}")},
                ]},
                "uuid": answered, "cwd": cwd, "sessionId": id, "version": "2.1.333",
            }));
            lines.push(json!({"type": "last-prompt", "lastPrompt": prompt, "sessionId": id}));
            parent = Some(answered);
        }
        lines.push(json!({"type": "cost-state", "sessionId": id, "totalCostUSD": 0.5}));
        let mut text = String::new();
        for line in lines {
            text.push_str(&line.to_string());
            text.push('\n');
        }
        text
    }

    /// Writes `text` as the transcript of conversation `id` in Claude Code's folder named
    /// `stored` in `home`, and gives its path.
    fn kept(home: &Path, stored: &str, id: &str, text: &str) -> PathBuf {
        let folder = home.join("projects").join(stored);
        std::fs::create_dir_all(&folder).expect("makes the project's folder");
        let path = folder.join(format!("{id}.jsonl"));
        std::fs::write(&path, text).expect("writes the transcript");
        path
    }

    /// Sets when the file at `path` last changed, to `secs` after 1970.
    fn changed_file(path: &Path, secs: u64) {
        let file = File::options().write(true).open(path).expect("opens");
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(secs);
        file.set_modified(at).expect("sets the time");
    }

    fn named(path: &str) -> String {
        folder_name(Path::new(path))
    }

    fn folder_of(path: &Path) -> PathBuf {
        listed_at(path).expect("lists the conversation").cwd
    }

    fn ids_of(candidates: &[Candidate]) -> Vec<&str> {
        candidates.iter().map(|one| one.id.as_str()).collect()
    }

    const ID_A: &str = "3a90c1d2-0000-4000-8000-00000000000a";
    const ID_B: &str = "3a90c1d2-0000-4000-8000-00000000000b";
    const ID_C: &str = "3a90c1d2-0000-4000-8000-00000000000c";
    const ID_D: &str = "3a90c1d2-0000-4000-8000-00000000000d";

    #[test]
    fn a_conversation_claude_code_moved_into_a_worktree_is_the_worktrees() {
        // `claude -w`: its first lines record the checkout, the rest the worktree Claude Code
        // made, and the transcript is kept under the worktree's name.
        let checkout = "/Users/someone/code/demo";
        let worktree = "/Users/someone/code/demo/.claude/worktrees/fix-login";
        let home = tempfile::tempdir().expect("makes a folder");
        let turns = [(checkout, "Fix the login"), (worktree, "Now test it")];
        let path = kept(home.path(), &named(worktree), ID_A, &recorded(ID_A, &turns));
        let listed = listed_at(&path).expect("lists the conversation");
        assert_eq!(listed.cwd, PathBuf::from(worktree));
        assert_eq!(listed.first_message.as_deref(), Some("Fix the login"));
        assert_eq!((listed.messages, listed.open_elsewhere), (Some(4), None));
        // Asked about by folder, it is the worktree's and not the checkout's.
        let asked = |cwd: &str| {
            let listed = conversations(home.path(), &[PathBuf::from(cwd)], &HashSet::new());
            listed.into_iter().map(|one| one.id).collect::<Vec<_>>()
        };
        assert_eq!(asked(worktree), [ID_A]);
        assert_eq!(asked(checkout), Vec::<String>::new());
        let read = earlier(home.path(), Path::new(worktree), ID_A).expect("reads it");
        assert_eq!(earlier_at(&path).expect("reads it by its path"), read);
        assert_eq!(read.cost_before, Some(0.5));
        assert_eq!(
            shown(&read.events),
            [
                "typed: Fix the login",
                "text: Done: Fix the login",
                "turn done",
                "typed: Now test it",
                "text: Done: Now test it",
                "turn done",
            ]
        );
        assert!(earlier(home.path(), Path::new(checkout), ID_A).is_err());
    }

    #[test]
    fn a_conversation_moved_to_another_folder_is_of_the_folder_it_is_kept_under() {
        // `/cd`: the first lines record the folder it left, the rest the one it went to.
        let (api, web) = ("/Users/someone/code/api", "/Users/someone/code/web");
        let home = tempfile::tempdir().expect("makes a folder");
        let text = recorded(ID_A, &[(api, "Read the API"), (web, "Use it in the page")]);
        let moved = kept(home.path(), &named(web), ID_A, &text);
        assert_eq!(folder_of(&moved), PathBuf::from(web));
        // Kept where it started, it is of that folder.
        let stayed = kept(home.path(), &named(api), ID_B, &text);
        assert_eq!(folder_of(&stayed), PathBuf::from(api));
        // Lines that follow the agent into a subfolder name no folder of their own.
        let sub = format!("{api}/src");
        let text = recorded(ID_C, &[(api, "Read the API"), (&sub, "Look in src")]);
        let wandered = kept(home.path(), &named(api), ID_C, &text);
        assert_eq!(folder_of(&wandered), PathBuf::from(api));
    }

    #[test]
    fn a_name_claude_code_shortened_is_matched_by_what_it_keeps_else_the_first_folder_is() {
        let long = format!("/Users/someone/{}demo", "a-very-deep-folder/".repeat(12));
        let name = named(&long);
        assert!(name.len() > NAME_KEPT, "{}", name.len());
        let shortened = format!("{}-1x2y3z", &name[..NAME_KEPT]);
        let home = tempfile::tempdir().expect("makes a folder");
        let alone = kept(
            home.path(),
            &shortened,
            ID_A,
            &recorded(ID_A, &[(&long, "Fix it")]),
        );
        assert_eq!(folder_of(&alone), PathBuf::from(&long));
        // Moved into a worktree whose name Claude Code shortened, it is the worktree's.
        let checkout = "/Users/someone/code/demo";
        let text = recorded(ID_B, &[(checkout, "Start"), (&long, "Go on")]);
        let moved = kept(home.path(), &shortened, ID_B, &text);
        assert_eq!(folder_of(&moved), PathBuf::from(&long));
        // Kept under a name none of its folders gives, it is of the first.
        let elsewhere = kept(home.path(), "-somewhere-else-9z8y", ID_C, &text);
        assert_eq!(folder_of(&elsewhere), PathBuf::from(checkout));
        // A name that begins the same but goes on without the `-` names another folder.
        assert!(!kept_under(
            Path::new(&long),
            &format!("{}x1y2", &name[..NAME_KEPT])
        ));
        assert!(!kept_under(Path::new(checkout), &named(&long)));
    }

    #[test]
    fn candidates_are_found_by_name_newest_first_but_those_skipped() {
        let home = tempfile::tempdir().expect("makes a folder");
        let home = home.path();
        let text = recorded(ID_A, &[(CWD, "Fix it")]);
        let a = kept(home, "-repo-one", ID_A, &text);
        let b = kept(home, "-repo-one", ID_B, &text);
        let c = kept(home, "-repo-two", ID_C, &text);
        let d = kept(home, "-other", ID_D, &text);
        for (path, secs) in [(&a, 300), (&b, 100), (&c, 300), (&d, 200)] {
            changed_file(path, secs);
        }
        // What is not a transcript by its name, and a sub-agent's beside it, is not found.
        kept(home, "-repo-one", "not plain", &text);
        std::fs::write(home.join("projects/-repo-one/notes.txt"), "notes").expect("writes");
        kept(
            home,
            &format!("-repo-one/{ID_A}/subagents"),
            "agent-1",
            &text,
        );
        std::fs::create_dir_all(home.join("projects/-repo-one/memory")).expect("makes it");
        let everything = candidates(home, |_| true, &HashSet::new());
        assert_eq!(ids_of(&everything), [ID_A, ID_C, ID_D, ID_B]);
        let first = Candidate {
            id: ID_A.to_string(),
            path: a,
            changed_at: 300,
        };
        assert_eq!(everything[0], first);
        let skip = HashSet::from([ID_A.to_string()]);
        let repo = candidates(home, |name| name.starts_with("-repo-"), &skip);
        assert_eq!(ids_of(&repo), [ID_C, ID_B]);
        assert_eq!(repo[1].path, b);
        let nowhere = tempfile::tempdir().expect("makes a folder");
        assert_eq!(candidates(nowhere.path(), |_| true, &HashSet::new()), []);
    }

    #[test]
    fn a_conversation_is_found_by_its_id_in_whichever_folder_holds_it_the_newest() {
        let home = tempfile::tempdir().expect("makes a folder");
        let home = home.path();
        let text = recorded(ID_A, &[(CWD, "Fix it")]);
        let older = kept(home, "-repo-one", ID_A, &text);
        let newer = kept(home, "-repo-two", ID_A, &text);
        let other = kept(home, "-other", ID_B, &text);
        changed_file(&older, 100);
        changed_file(&newer, 200);
        changed_file(&other, 50);
        assert_eq!(find(home, ID_A), Some(newer.clone()));
        assert_eq!(find(home, ID_B), Some(other));
        assert_eq!(find(home, ID_C), None);
        assert_eq!(
            find(home, &format!("../-repo-one/{ID_A}")),
            None,
            "an id names no path"
        );
        // Listed, an id in two folders is the one found.
        let found = candidates(home, |_| true, &HashSet::new());
        assert_eq!(ids_of(&found), [ID_A, ID_B]);
        assert_eq!(found[0].path, newer);
        changed_file(&older, 200);
        let tied = find(home, ID_A).expect("finds it");
        assert_eq!(candidates(home, |_| true, &HashSet::new())[0].path, tied);
    }

    #[test]
    fn a_transcript_whose_first_folder_is_gone_is_passed_over_from_its_first_lines() {
        let place = tempfile::tempdir().expect("makes a folder");
        let (ran, then) = (place.path().join("ran"), place.path().join("then"));
        for folder in [&ran, &then] {
            std::fs::create_dir(folder).expect("makes the folder");
        }
        let (ran_at, then_at) = (ran.to_string_lossy(), then.to_string_lossy());
        let home = tempfile::tempdir().expect("makes a folder");
        let text = recorded(ID_A, &[(&ran_at, "Fix it"), (&then_at, "Go on")]);
        // Read only as far as the first folder recorded: what follows, here a line that is no
        // JSON, changes nothing.
        let path = kept(
            home.path(),
            &named(&ran_at),
            ID_A,
            &format!("{text}\u{0}{{"),
        );
        assert_eq!(peek(&path), Some(ran.clone()));
        std::fs::remove_dir(&ran).expect("removes the folder");
        assert_eq!(peek(&path), None, "the first folder decides");
        let nothing = kept(home.path(), "-none", ID_B, "{\"type\": \"mode\"}\n");
        assert_eq!(peek(&nothing), None);
        assert_eq!(peek(&home.path().join("missing.jsonl")), None);
    }
}
