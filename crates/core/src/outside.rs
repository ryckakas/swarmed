//! Taking in a conversation started outside Swarmed (#710, #745): one the user began with Claude
//! Code or an ACP agent in a terminal, carried on here as a session.
//!
//! [`Core::outside_sessions`] lists them, [`Core::session_take_in`] makes a session of one. The
//! session shows the earlier conversation and says where it came from ([`AgentEvent::TakenIn`]).
//! Claude Code's are those of the main account, its own sign-in in `~/.claude`, whose files
//! hold them: an account's (`accounts.rs`) are not listed, and a session taken in runs on the
//! main account, where its transcript is.
//! Where it goes is decided by the folder it ran in ([`Goes`], `outside/folders.rs`):
//!
//! - **Moved, from a task's worktree.** The session holds the agent's own id for it
//!   (`agent_session_id`), so that its next start resumes it as any session's does: `--resume`
//!   for Claude Code, `session/resume` or `session/load` for an ACP agent. It goes on in the
//!   agent's own record of the conversation, and is driven from here alone (below).
//! - **Copied, from any other folder: Claude Code alone.** Claude Code carries a conversation of
//!   another folder on under a new id (`--fork-session`, since Claude Code 2.1.223), and leaves
//!   the one it came from as it was, open in a terminal or not. A copy goes into a new task of
//!   the folder's repository, which is added first if Swarmed lacks it, branched where the folder
//!   is, with its uncommitted changes copied in unless the user leaves them out ([`Changes`],
//!   `outside/changes.rs`); into the task itself for a folder inside a task's worktree, whose
//!   work is there already; or into a new chat for a folder in no repository. The take-in of a
//!   copy, and how it takes back what it made if it fails, is `outside/copied.rs`. ACP agents
//!   stay as #744 left them: only their conversations of a task's worktree are offered, moved.
//! - **A copy forks on its first start.** It holds no id of the agent's when taken in: its
//!   `TakenIn` names the folder it came from (`from`). A start with nothing to resume, while no
//!   `init` or `rewound` follows that event, resumes the conversation's transcript by its path
//!   as a copy ([`SessionSpec::fork`], `taken_in_start`). Its `init` brings the new id, which
//!   every later start resumes as any session's; a run that ends before its `init` forks again.
//!   A rewind before the first start carries the earlier conversation as text, as after a fork,
//!   and forks nothing. So does a first start that finds no transcript of the original any
//!   more, which Claude Code could not resume, ending before its `init` on every start: the
//!   session records that it starts anew ([`AgentEvent::CopyStartedAnew`]), its agent starts a
//!   new conversation, told what was said with the next message, and no later start forks.
//!   Until its first start forks, a copy's agent cannot be changed: only Claude Code can fork
//!   it ([`Error::SessionBegun`]). An older Swarmed, which cannot read `from`, starts such a
//!   session afresh and never touches the original: what it cannot read costs only itself.
//! - **The agent alone is told** where a copy came from, on every start ([`copy_guidance`],
//!   `Core::guidance`): that it now works in the task's worktree or the chat's folder, and that
//!   the paths the earlier tool calls name are the old folder's, to be neither read nor changed.
//! - **Listed in pages, newest first** ([`OutsideSessions::older`], `outside/listing.rs`).
//!   Claude Code's transcripts are found by their names and when they changed alone, and read
//!   one by one until a page holds [`listing::PAGE`] conversations: a machine may keep
//!   thousands. Those a session holds are passed over by name, unread, and those whose folder is
//!   gone by their first lines. Each folder is asked of git once a page. Listed for a
//!   repository, only the transcripts kept under the names of its worktrees' folders are read,
//!   and only those that go into it are offered; listed for the whole machine, every one that
//!   goes anywhere is, Claude Code's alone. An agent that fails or does not answer in time is a
//!   line in [`OutsideSessions::problems`], never an error of the listing: an ACP agent gives up
//!   after 45 seconds of its own (`agent_models::ANSWER_TIMEOUT`), a page of Claude Code's
//!   transcripts after [`LISTING_TIMEOUT`], with what it read by then. ACP agents are asked as
//!   #744 asks them, about the repository's tasks' worktrees, on a repository's first page:
//!   every other agent that is installed at once ([`AgentBackend::listed`]), with the stored API
//!   keys as a session's start has them; one that cannot list its conversations lists none.
//! - **Only `~/.claude`.** Claude Code's transcripts are read from beside its config file only
//!   and never from `$CLAUDE_CONFIG_DIR` (`agent/claude/transcripts.rs`): Swarmed removes
//!   `CLAUDE*` variables from the Claude Code it starts (`apply_auth`), which could not resume a
//!   conversation kept elsewhere.
//! - **Held ones are not offered.** A conversation a stored session holds or held, closed ones
//!   included, is not listed and is refused ([`Error::ConversationHeld`]): its id, one its agent
//!   said it ran on (`init`), such as one a rewind or `/clear` left behind, and one it took in
//!   (`taken_in`), moved or copied, which a rewind to before its first turn here makes it let go
//!   of. A copy's original stays held so: the list holds what is not in Swarmed yet, and a
//!   second copy would only repeat it. A second take-in of one at the same moment, in this
//!   Swarmed or another, waits for the first's write and gives way: the check, the id and the
//!   copy of the events are one transaction that writes at once.
//! - **Swarmed's own Claude Code is not outside.** An interactive helper's runs in the task's
//!   worktree with its own screen and keeps a transcript there; it is started on an id Swarmed
//!   chooses, which its session holds (`helpers.rs`). One a `/clear` in it starts is new, and
//!   is listed once something answered in it. Claude Code opened on `/vim` and the like from a
//!   session's terminal starts a conversation of its own too, which holds the command as typed
//!   and nothing that answered it: Claude Code's are listed only once something has
//!   (`transcripts.rs`). Its one-off sessions run in the system's temporary folder, which is
//!   left out (`folders.rs`).
//! - **A move is driven once.** Two agents on one conversation would each go on from where they
//!   think it stands. Claude Code keeps a record of each process it runs and the conversation it
//!   holds: moving one in is refused while another Claude Code holds it
//!   ([`Error::OpenElsewhere`]), and so is every start of a session that moved one in (`launch`
//!   in `sessions.rs`), so that restarts are covered too. The Claude Code this Swarmed runs
//!   writes those records as well: a start passes over the session's own last run, which may
//!   still be on its way out, and a take-in nothing, since no session holds what it takes in.
//!   Where whether a record's process lives cannot be checked, it counts, and the refusal says so
//!   ([`Error::OpenUnchecked`]): better refused than driven twice. A copy is never refused so:
//!   it goes on under an id of its own. ACP agents keep no such record: nothing is checked, and
//!   the user is told to close the conversation first.
//! - **The whole earlier conversation shows**: what was typed, marked as typed outside Swarmed,
//!   the replies, thinking, tool calls and their results, each turn ended without a cost. For
//!   Claude Code it is read from the transcript; an ACP agent replays it as it loads it
//!   ([`AgentBackend::replayed`]), started in the folder it ran in with the stored keys, in plan
//!   mode and with no MCP servers, and stopped once it has. The copy is stored as a fork's is
//!   (`Store::copy_events_into`), closed by the `TakenIn`, and the session is left read.
//! - **Earlier costs are counted apart.** The earlier turns' cost is unknown, and counts as
//!   unpriced, never as free. Claude Code and an agent that says the protocol's running total go
//!   on with the conversation's total across a resume, and Claude Code's copy does too: the
//!   total said before the take-in, [`AgentEvent::TakenIn`]'s `cost_before`, is where the
//!   session's costs start from, not something it spent (`costs.rs`, `analytics.rs`,
//!   `Store::latest_cost`).
//! - **Nothing is written into the agent's files**, and nothing of them is copied: the agent goes
//!   on with its own record of the conversation, or makes its copy itself. The folder a copy
//!   came from is only read.
//! - **Nothing half made.** A session that could not be filled is deleted again, as a fork is,
//!   and a copy's take-in takes back whatever else it made.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use tokio::task::JoinHandle;

use crate::accounts::AccountChoice;
use crate::agent::transcripts::{self, Holder};
use crate::agent::{AgentBackend, AgentEvent, Earlier, Listed, Listing, SessionSpec, Supervision};
use crate::agents::{AgentInfo, CLAUDE};
use crate::error::{Error, Result};
use crate::fork::supervision_on;
use crate::paths::Paths;
use crate::secrets::SecretEnv;
use crate::sessions::{Live, Session, SessionOptions, title_from};
use crate::starting::SetupGoing;
use crate::store::{Store, Task};
use crate::{Core, lock};

mod changes;
mod copied;
mod folders;
mod listing;

pub use folders::Goes;
use folders::{Folders, Found, KnownRepository, KnownWorktree};

/// How long any agent's listing may take, beyond which it is said not to have answered. An ACP
/// agent gives up sooner by itself (`agent_models::ANSWER_TIMEOUT`, 45 seconds), so this is
/// what limits reading a page of Claude Code's transcripts, which have no limit of their own,
/// such as on a disk that hangs, and a backend that sets none.
const LISTING_TIMEOUT: Duration = Duration::from_secs(60);

/// What an agent that does not list its conversations in time is said to have done.
const NOT_IN_TIME: &str = "it did not answer in time";

/// The conversations started outside Swarmed that no session holds, a page of them, as
/// [`Core::outside_sessions`] lists them.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct OutsideSessions {
    /// The conversations, the one changed last first; those that do not say when they changed
    /// last.
    pub sessions: Vec<OutsideSession>,
    /// The agents whose conversations could not be listed, one line each, by name and why:
    /// `Codex: it did not answer in time`.
    pub problems: Vec<String>,
    /// Where the next page goes on from, which [`Core::outside_sessions`] takes as `before`: the
    /// last of Claude Code's conversations this page read, while older ones are left to read.
    /// `None` once there are none.
    pub older: Option<Older>,
}

/// A conversation started outside Swarmed, and where it goes if it is taken in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutsideSession {
    /// The agent that holds it, by its id.
    pub agent: String,
    /// The agent's own id for it, which [`Core::session_take_in`] takes.
    pub id: String,
    /// Its title, if the agent gave it one.
    pub title: Option<String>,
    /// The first message the user typed in it, if the agent tells.
    pub first_message: Option<String>,
    /// When it last changed, in seconds since 1970, if the agent tells.
    pub changed_at: Option<i64>,
    /// How many messages it shows, if the agent tells.
    pub messages: Option<u32>,
    /// Whether another process has it open now, such as Claude Code in a terminal; `None` where
    /// the agent cannot tell. A copy goes on all the same; a move is refused while it is.
    pub open_elsewhere: Option<bool>,
    /// The folder it ran in, as the agent says it.
    pub folder: PathBuf,
    /// Where it goes when it is taken in: moved into a task, or carried on as a copy.
    pub goes: Goes,
}

/// Where a listing of conversations goes on from.
///
/// It is the last conversation of Claude Code's that a page read, by when its transcript
/// changed and its id. The next page lists those older than it, in the same order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Older {
    /// When its transcript last changed, in seconds since 1970.
    pub changed_at: i64,
    /// Claude Code's id for it.
    pub id: String,
}

/// What a conversation taken in as a copy into a new task takes of the folder it ran in, beside
/// the commit the folder is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Changes {
    /// Its uncommitted changes, tracked and untracked, copied into the new worktree, unstaged.
    #[default]
    Copied,
    /// Nothing of them: the new worktree is as the commit has it.
    LeftOut,
}

/// A task's worktree, as it is written and as the system resolves it.
struct Worktree {
    task: Task,
    /// The path with its links followed, if it can be: what an agent may name instead.
    real: Option<PathBuf>,
}

impl Worktree {
    fn of(task: Task) -> Self {
        let real = task.worktree_path.canonicalize().ok();
        Self { task, real }
    }
}

/// The worktree of `worktrees` that `cwd` names, as it is written or once resolved.
fn worktree_of<'a>(worktrees: &'a [Worktree], cwd: &Path) -> Option<&'a Worktree> {
    let written = worktrees
        .iter()
        .find(|worktree| worktree.task.worktree_path == cwd);
    written.or_else(|| {
        let real = cwd.canonicalize().ok()?;
        let resolved = |worktree: &&Worktree| worktree.real.as_deref() == Some(real.as_path());
        worktrees.iter().find(resolved)
    })
}

/// `listed`, on `agent`, as it is offered: moved into the task of repository `project` whose
/// worktree it ran in, if it ran in one of `worktrees`.
fn offered(
    agent: &str,
    project: &str,
    listed: Listed,
    worktrees: &[Worktree],
) -> Option<OutsideSession> {
    let worktree = worktree_of(worktrees, &listed.cwd)?;
    let goes = Goes::Task {
        project: project.to_string(),
        task: worktree.task.name.clone(),
    };
    Some(outside_session(agent, listed, goes))
}

/// `listed`, on `agent`, as it is offered, going where `goes` says.
fn outside_session(agent: &str, listed: Listed, goes: Goes) -> OutsideSession {
    OutsideSession {
        agent: agent.to_string(),
        id: listed.id,
        title: listed.title,
        first_message: listed.first_message,
        changed_at: listed.changed_at,
        messages: listed.messages,
        open_elsewhere: listed.open_elsewhere,
        folder: listed.cwd,
        goes,
    }
}

/// The one changed last first, those that do not say when after the rest; then by agent and id,
/// so that the order holds from one listing to the next.
fn newest_first(a: &OutsideSession, b: &OutsideSession) -> std::cmp::Ordering {
    let changed = b.changed_at.cmp(&a.changed_at);
    changed.then_with(|| (&a.agent, &a.id).cmp(&(&b.agent, &b.id)))
}

/// The conversations of `agent` in `held`, by the agent's own ids.
fn held_by(held: &HashSet<(String, String)>, agent: &str) -> HashSet<String> {
    let of_agent = held.iter().filter(|(holder, _)| holder == agent);
    of_agent.map(|(_, id)| id.clone()).collect()
}

/// The folders of `worktrees` an ACP agent is asked about: each as it is written, the folder it
/// is started in.
fn folders(worktrees: &[Worktree]) -> Vec<PathBuf> {
    let written = worktrees
        .iter()
        .map(|worktree| &worktree.task.worktree_path);
    written.cloned().collect()
}

/// `listing`, or that it did not answer if it takes longer than [`LISTING_TIMEOUT`].
fn in_time(listing: Listing) -> Listing {
    Box::pin(async move {
        let said = tokio::time::timeout(LISTING_TIMEOUT, listing).await;
        said.unwrap_or_else(|_| Err(NOT_IN_TIME.to_string()))
    })
}

impl OutsideSessions {
    /// Adds what agent `info` said of its conversations: those of `worktrees`, the tasks of
    /// repository `project`, that nobody holds, or why it could not list them.
    fn add(
        &mut self,
        info: &AgentInfo,
        said: std::result::Result<Vec<Listed>, String>,
        (project, worktrees): (&str, &[Worktree]),
        held: &HashSet<(String, String)>,
    ) {
        let listed = match said {
            Ok(listed) => listed,
            Err(why) => return self.problems.push(format!("{}: {why}", info.name)),
        };
        let free = listed
            .into_iter()
            .filter(|listed| !held.contains(&(info.id.clone(), listed.id.clone())));
        let offered = free.filter_map(|listed| offered(&info.id, project, listed, worktrees));
        self.sessions.extend(offered);
    }
}

/// The ACP agents asked for a repository's conversations, answering meanwhile.
#[derive(Default)]
struct Asked {
    /// The repository, by name.
    project: String,
    /// Its tasks' worktrees, which they were asked about.
    worktrees: Vec<Worktree>,
    /// The conversations the stored sessions hold.
    held: HashSet<(String, String)>,
    /// Each agent, and its listing on its way.
    listings: Vec<(AgentInfo, AgentListing)>,
}

/// An agent's listing, spawned.
type AgentListing = JoinHandle<std::result::Result<Vec<Listed>, String>>;

impl Asked {
    /// Adds what each agent said to `outside`, once it has.
    async fn heard(self, outside: &mut OutsideSessions) {
        let worktrees = (self.project.as_str(), self.worktrees.as_slice());
        for (info, listing) in self.listings {
            let stopped = |_| Err("it stopped before answering".to_string());
            let said = listing.await.unwrap_or_else(stopped);
            outside.add(&info, said, worktrees, &self.held);
        }
    }
}

/// Refuses while a Claude Code process holds conversation `id`, or one whose record says so
/// and that could not be checked; but for process `passed_over`, if any, which is Swarmed's
/// own.
fn refuse_if_open(paths: &Paths, id: &str, passed_over: Option<u32>) -> Result<()> {
    let holder = transcripts::held_elsewhere(&paths.claude_home(), id, passed_over);
    holder.map_or(Ok(()), |holder| Err(refusal(id, holder)))
}

/// Why conversation `id` is not driven while `holder` has it.
fn refusal(id: &str, holder: Holder) -> Error {
    let conversation = id.to_string();
    let pid = holder.pid;
    if holder.checked {
        Error::OpenElsewhere { conversation, pid }
    } else {
        Error::OpenUnchecked { conversation, pid }
    }
}

/// Readies the start of session `id`'s agent on `spec` for a conversation the session took in
/// (`launch` in `sessions.rs`, a restart too). A copy of Claude Code's that is still to be
/// forked ([`Store::awaits_fork`]) and has nothing to resume forks the conversation it came
/// from, by its transcript's path; where Claude Code keeps none any more, it starts anew
/// instead ([`fork_or_start_anew`]). One moved in is refused while another Claude Code holds
/// it, but for the session's own last run, which may still be on its way out. The store is let
/// go of before anything else is asked.
pub(crate) fn taken_in_start(
    store: &Mutex<Store>,
    live: &Live,
    paths: &Paths,
    id: i64,
    spec: &mut SessionSpec,
) -> Result<()> {
    // Asked for here alone, so that a restart of a copy that ran since asks for nothing.
    spec.fork = false;
    let (taken_in, to_fork) = {
        let store = lock(store);
        (store.latest_event(id, "taken_in")?, store.awaits_fork(id)?)
    };
    let Some(AgentEvent::TakenIn {
        agent,
        conversation,
        from,
        ..
    }) = taken_in
    else {
        return Ok(());
    };
    if agent != CLAUDE {
        return Ok(());
    }
    if from.is_some() {
        if to_fork && spec.resume.is_none() {
            fork_or_start_anew((store, live), paths, id, conversation, spec)?;
        }
        return Ok(());
    }
    let Some(resume) = spec.resume.as_deref() else {
        return Ok(());
    };
    let own = lock(&live.pids).get(&id).copied();
    refuse_if_open(paths, resume, own)
}

/// Readies `spec` for the first start of session `id`, a copy of Claude Code's conversation
/// `conversation`: to fork its transcript, by its path, which Claude Code finds from any
/// folder, or by the id where the path is not text. Where Claude Code keeps no transcript of it
/// any more, resuming it by its id would end before its `init`, on every start: the session
/// records that it starts anew ([`AgentEvent::CopyStartedAnew`]), its agent starts a new
/// conversation and is told what was said with the next message (`fork::carried`), and no
/// later start forks.
fn fork_or_start_anew(
    (store, live): (&Mutex<Store>, &Live),
    paths: &Paths,
    id: i64,
    conversation: String,
    spec: &mut SessionSpec,
) -> Result<()> {
    let Some(transcript) = transcripts::find(&paths.claude_home(), &conversation) else {
        return live.note(store, id, AgentEvent::CopyStartedAnew { conversation });
    };
    let path = transcript.into_os_string().into_string();
    spec.resume = Some(path.unwrap_or(conversation));
    spec.fork = true;
    Ok(())
}

/// The heading of what the agent of a copy is told of where its conversation began.
const COPY_HEADING: &str = "# Where this conversation began";

/// What the agent of a session is told of the conversation it took in as a copy, on every
/// start, if `taken_in`, its latest, says it did: where it began, that it goes on here, and
/// where it works now, `cwd`, a `chat`'s folder or a task's worktree. Paths of the folder it
/// came from are named by the earlier tool calls: it is told to leave them alone, but where
/// that folder is in this worktree.
pub(crate) fn copy_guidance(
    taken_in: Option<&AgentEvent>,
    cwd: &Path,
    chat: bool,
) -> Option<String> {
    let Some(AgentEvent::TakenIn {
        from: Some(from),
        left_changes,
        ..
    }) = taken_in
    else {
        return None;
    };
    let began = format!(
        "{COPY_HEADING}\n\nThis conversation began outside Swarmed, in `{}`,",
        from.display()
    );
    let here = cwd.display();
    if !chat && inside(from, cwd) {
        return Some(format!(
            "{began} a folder of this worktree, and goes on here as a copy. You now work from the \
             worktree's top, `{here}`."
        ));
    }
    let (now, only_here) = if chat {
        ("a chat's folder, with no repository", String::new())
    } else if *left_changes {
        (
            "a new worktree started from the commit that folder was on, without its uncommitted \
             changes, which were left out",
            format!(", and work only in `{here}`"),
        )
    } else {
        (
            "a new worktree started from the commit that folder was on, with its uncommitted \
             changes copied in",
            format!(", and work only in `{here}`"),
        )
    };
    Some(format!(
        "{began} and goes on here as a copy; the one there stays as it was. You now work in \
         `{here}`, {now}. The earlier tool calls name paths in `{}`: read and change nothing \
         there{only_here}.",
        from.display()
    ))
}

/// Whether the folder `from` is in the worktree `cwd`, as written or with its links followed:
/// Claude Code records a folder so.
fn inside(from: &Path, cwd: &Path) -> bool {
    from.starts_with(cwd) || cwd.canonicalize().is_ok_and(|real| from.starts_with(real))
}

/// A conversation of Claude Code's found by its id to be taken in.
struct Conversation {
    /// Its transcript.
    path: PathBuf,
    /// It as it is listed, in the folder it ran in.
    listed: Listed,
    /// Where it goes.
    goes: Goes,
}

/// Where a conversation taken in as a copy came from, as its `TakenIn` says it.
struct CopiedFrom {
    /// The folder it ran in.
    folder: PathBuf,
    /// Whether that folder's uncommitted changes were left out, as the user asked.
    left_changes: bool,
}

impl Core {
    /// The conversations started outside Swarmed that no session holds and that can be taken
    /// in, a page of them, the one changed last first, with the agents that could not list
    /// theirs (`outside.rs`). With `project`, those that go into that repository: Claude Code's
    /// of any of its folders, moved or copied, and every other installed agent's of its tasks'
    /// worktrees, asked all at once, on the first page. Without, Claude Code's of every folder
    /// on this machine, wherever they go. `before` is where an earlier page ended
    /// ([`OutsideSessions::older`]): only Claude Code's older than that are listed. A chat has
    /// no repository, and is refused as a `project` ([`Error::NoRepository`]).
    pub async fn outside_sessions(
        &self,
        project: Option<&str>,
        before: Option<&Older>,
    ) -> Result<OutsideSessions> {
        let scope = match project {
            Some(project) => Some(self.scope_of(project).await?),
            None => None,
        };
        let asked = match (&scope, before) {
            (Some(scope), None) => self.acp_asked(&scope.project)?,
            _ => Asked::default(),
        };
        let mut outside = self.claude_page(scope.as_ref(), before).await?;
        asked.heard(&mut outside).await;
        outside.sessions.sort_by(newest_first);
        Ok(outside)
    }

    /// Takes in conversation `id` of `agent`, started outside Swarmed, as a new session showing
    /// the earlier conversation (`outside.rs`). Where it goes follows the folder it ran in
    /// ([`Goes`]): one of a task's worktree is moved into that task, and its next start resumes
    /// it; Claude Code's of any other folder is carried on as a copy, in a new task with the
    /// folder's uncommitted changes unless `changes` leaves them out, in the task whose worktree
    /// holds the folder, or in a new chat, forked on its first start. Nothing runs until it is
    /// started; a new task's setup goes on by itself meanwhile.
    ///
    /// `project` and `task`, where given, are where it is to go, and refused in words where it
    /// goes elsewhere. An agent other than Claude Code needs `project`: its conversations are
    /// asked of the worktrees of that repository's tasks, `task`'s alone if given.
    ///
    /// Refused if a session holds the conversation already ([`Error::ConversationHeld`]); for a
    /// move of Claude Code's while another Claude Code has it open ([`Error::OpenElsewhere`]),
    /// or whether it does cannot be checked ([`Error::OpenUnchecked`]). One that is not found,
    /// that ran in a folder that is gone or left out, that its agent could not list or replay,
    /// or whose changes could not be copied, is refused in words, and nothing of it is left.
    /// Must be called from within a tokio runtime.
    pub async fn session_take_in(
        self: &Arc<Self>,
        project: Option<&str>,
        agent: &str,
        id: &str,
        task: Option<&str>,
        changes: Changes,
    ) -> Result<Session> {
        let taken = self.session_take_in_setting_up(project, agent, id, task, changes);
        let (session, _going) = taken.await?;
        Ok(session)
    }

    /// Takes in a conversation as [`Core::session_take_in`] does, and returns with the session
    /// the setup of the task made for it, which goes on by itself: for a front end that waits
    /// for it, as the command line does, which would end it by ending. A task that was there
    /// already, and a chat, have none to wait for.
    pub async fn session_take_in_setting_up(
        self: &Arc<Self>,
        project: Option<&str>,
        agent: &str,
        id: &str,
        task: Option<&str>,
        changes: Changes,
    ) -> Result<(Session, SetupGoing)> {
        if let Some(project) = project {
            self.project(project)?.repo()?;
        }
        self.agents_now().backend(agent)?;
        if agent != CLAUDE {
            let project = project.ok_or_else(|| self.repository_needed(agent))?;
            return self.acp_take_in(project, agent, id, task).await;
        }
        if let Some(holder) = self.store().conversation_holder(CLAUDE, id)? {
            return Err(held(id, holder));
        }
        let conversation = self.claude_found(id).await?;
        refuse_elsewhere(id, project, task, &conversation.goes)?;
        if let Goes::Task { project, task } = &conversation.goes {
            return self.claude_moved(&conversation, project, task).await;
        }
        self.take_in_copy(conversation, changes).await
    }

    /// Why a conversation of `agent`, not Claude Code, is not taken in without a repository.
    fn repository_needed(&self, agent: &str) -> Error {
        let name = self
            .agents_now()
            .name(agent)
            .unwrap_or_else(|| agent.to_string());
        Error::TakeIn(format!(
            "{name}'s conversations are taken in from the worktrees of a repository's tasks: name \
             the repository"
        ))
    }

    /// The ACP agents, every installed agent but Claude Code, asked for their conversations of
    /// the worktrees of repository `project`'s tasks that are not removed, all at once.
    fn acp_asked(&self, project: &str) -> Result<Asked> {
        let worktrees = self.task_worktrees(project, None)?;
        let agents = self.agents().into_iter().filter(|info| info.id != CLAUDE);
        let agents: Vec<AgentInfo> = agents.collect();
        if worktrees.is_empty() || agents.is_empty() {
            return Ok(Asked::default());
        }
        let held = self.store().conversations_held()?;
        let env = self.key_env()?;
        let mut listings = Vec::with_capacity(agents.len());
        for info in agents {
            let listing = self.listing_of(&info.id, &worktrees, &env)?;
            listings.push((info, tokio::spawn(listing)));
        }
        Ok(Asked {
            project: project.to_string(),
            worktrees,
            held,
            listings,
        })
    }

    /// Moves conversation `id` of ACP agent `agent` in from the worktree of task `task` of
    /// repository `project`, or with `None` of whichever of its tasks it ran in, as #744 does.
    async fn acp_take_in(
        &self,
        project: &str,
        agent: &str,
        id: &str,
        task: Option<&str>,
    ) -> Result<(Session, SetupGoing)> {
        let worktrees = self.task_worktrees(project, task)?;
        let backend = self.agents_now().backend(agent)?;
        if let Some(session) = self.store().conversation_holder(agent, id)? {
            return Err(held(id, session));
        }
        let (listed, task) = self.outside_found(agent, id, &worktrees).await?;
        let earlier = self
            .replayed(id, &listed.cwd, backend.as_ref(), self.key_env()?)
            .await?;
        let title = title_of(&listed, &earlier);
        let session = self.taken_into(&task, (agent, id), title, &earlier, None)?;
        // Front ends learn of a session this process made only when told.
        self.live.publish_apart(AgentEvent::TreeChanged);
        Ok((self.session(session.id)?, SetupGoing::done(task)))
    }

    /// Moves Claude Code's `conversation` in from the worktree of task `task` of repository
    /// `project`, refused while another Claude Code has it open.
    async fn claude_moved(
        &self,
        conversation: &Conversation,
        project: &str,
        task: &str,
    ) -> Result<(Session, SetupGoing)> {
        let (_, task) = self.task(project, task)?;
        let id = conversation.listed.id.as_str();
        // No process of Swarmed's holds a conversation no session holds.
        refuse_if_open(&self.paths, id, None)?;
        let earlier = read_earlier(conversation.path.clone()).await?;
        let title = title_of(&conversation.listed, &earlier);
        let session = self.taken_into(&task, (CLAUDE, id), title, &earlier, None)?;
        self.live.publish_apart(AgentEvent::TreeChanged);
        Ok((self.session(session.id)?, SetupGoing::done(task)))
    }

    /// Claude Code's conversation `id`, read from its newest transcript, with where it goes by
    /// the folder it ran in; else why not, in words.
    async fn claude_found(&self, id: &str) -> Result<Conversation> {
        let (home, wanted) = (self.paths.claude_home(), id.to_string());
        let reading = tokio::task::spawn_blocking(move || {
            let path = transcripts::find(&home, &wanted)?;
            let listed = transcripts::listed_at(&path);
            Some((path, listed))
        });
        let read = reading.await.map_err(std::io::Error::other)?;
        let Some((path, listed)) = read else {
            let said = format!("Claude Code has no conversation {id} on this machine");
            return Err(Error::TakeIn(said));
        };
        let Some(listed) = listed else {
            let said = format!("Claude Code's conversation {id} holds no prompt with a reply");
            return Err(Error::TakeIn(said));
        };
        let goes = match self.known_folders()?.found(&listed.cwd).await {
            Found::Goes(goes) => goes,
            Found::LeftOut => return Err(left_out(id, &listed.cwd)),
            Found::Unread(why) => {
                let folder = listed.cwd.display();
                let said = format!(
                    "git could not read {folder}, where Claude Code's conversation {id} ran: {why}"
                );
                return Err(Error::TakeIn(said));
            }
        };
        Ok(Conversation { path, listed, goes })
    }

    /// Every folder Swarmed knows, to match the folder a conversation ran in to: its
    /// repositories and the worktrees of their tasks that are not removed. The chats' folders
    /// and groups' are not among them: a conversation run in one outside Swarmed is a new
    /// chat's.
    fn known_folders(&self) -> Result<Folders> {
        let store = self.store();
        let projects = store.projects()?;
        let mut worktrees = Vec::new();
        for project in projects.iter().filter(|project| project.has_repository()) {
            let tasks = store.tasks(project.id, false)?;
            worktrees.extend(tasks.into_iter().map(|task| KnownWorktree {
                project: project.name.clone(),
                task: task.name,
                path: task.worktree_path,
            }));
        }
        drop(store);
        let repositories = projects.into_iter().map(|project| KnownRepository {
            chats: !project.has_repository(),
            name: project.name,
            path: project.repo_path,
        });
        Ok(Folders::new(repositories.collect(), worktrees))
    }

    /// The worktrees of repository `project`'s tasks that are not removed, or of its task
    /// `task` alone.
    fn task_worktrees(&self, project: &str, task: Option<&str>) -> Result<Vec<Worktree>> {
        let project = self.project(project)?;
        project.repo()?;
        let tasks = match task {
            Some(task) => vec![self.task(&project.name, task)?.1],
            None => self.store().tasks(project.id, false)?,
        };
        Ok(tasks.into_iter().map(Worktree::of).collect())
    }

    /// How ACP agent `agent`'s conversations of `worktrees` are listed, asked with `env`: a
    /// listing that ends by itself, and in time. Those a session holds are left out after.
    fn listing_of(&self, agent: &str, worktrees: &[Worktree], env: &SecretEnv) -> Result<Listing> {
        let cwds = folders(worktrees);
        let listing = self.agents_now().backend(agent)?.listed(cwds, env.clone());
        Ok(in_time(listing))
    }

    /// Conversation `id` of ACP agent `agent` as it lists it, in one of `worktrees`, with the
    /// task whose worktree it ran in; else why not, in words.
    async fn outside_found(
        &self,
        agent: &str,
        id: &str,
        worktrees: &[Worktree],
    ) -> Result<(Listed, Task)> {
        let env = self.key_env()?;
        let listing = self.listing_of(agent, worktrees, &env)?;
        let name = self
            .agents_now()
            .name(agent)
            .unwrap_or_else(|| agent.to_string());
        let listed = listing
            .await
            .map_err(|why| Error::TakeIn(format!("{name}: {why}")))?;
        let found = listed.into_iter().filter(|listed| listed.id == id);
        let mut in_a_task = found.filter_map(|listed| {
            let task = worktree_of(worktrees, &listed.cwd)?.task.clone();
            Some((listed, task))
        });
        in_a_task.next().ok_or_else(|| {
            Error::TakeIn(format!(
                "{name} has no conversation {id} in the worktrees of this repository's tasks"
            ))
        })
    }

    /// What was said in ACP conversation `id` before it was taken in, replayed by `backend`
    /// started in the folder `cwd` the agent says it ran in, with `env`.
    async fn replayed(
        &self,
        id: &str,
        cwd: &Path,
        backend: &dyn AgentBackend,
        env: SecretEnv,
    ) -> Result<Earlier> {
        // Only to replay it: in plan mode, and with no MCP servers or instructions of Swarmed's.
        let spec = SessionSpec {
            cwd: cwd.to_path_buf(),
            resume: Some(id.to_string()),
            env,
            supervision: Supervision::Plan,
            ..SessionSpec::default()
        };
        backend.replayed(spec).await
    }

    /// A new session in `task` holding the conversation `id` of `agent`, under `title`, filled
    /// with `earlier`, as moved in, or as a copy `copied` says; deleted again if it could not
    /// be filled.
    fn taken_into(
        &self,
        task: &Task,
        (agent, id): (&str, &str),
        title: String,
        earlier: &Earlier,
        copied: Option<&CopiedFrom>,
    ) -> Result<Session> {
        let options = SessionOptions {
            agent: Some(agent.to_string()),
            title: Some(title),
            // As a new session starts, where its agent plans first (`fork::supervision_on`).
            supervision: supervision_on(agent, self.settings()?.default_supervision),
            // Its conversation is kept with Claude Code's own sign-in, in `~/.claude`, where
            // only a session on the main account resumes it (`accounts.rs`).
            account: AccountChoice::Main,
            ..SessionOptions::default()
        };
        let session = self.session_insert(task.id, &options)?;
        if let Err(error) = self.fill_taken_in(session.id, (agent, id), earlier, copied) {
            // Half a take-in is none: nothing of it is left.
            self.store().session_delete(session.id).ok();
            return Err(error);
        }
        Ok(session)
    }

    /// Fills session `session`, just made, with `earlier` and the `TakenIn` that closes it, and
    /// makes it hold conversation `id` of `agent`, unless another session took it in meanwhile:
    /// moved in, as its own id, which its next start resumes; as a copy `copied` says, by its
    /// `TakenIn` alone, its own id coming with its first start. One transaction that writes at
    /// once, from the check to the copy: a take-in of the same conversation in another Swarmed
    /// waits for it, then finds it held.
    fn fill_taken_in(
        &self,
        session: i64,
        (agent, id): (&str, &str),
        earlier: &Earlier,
        copied: Option<&CopiedFrom>,
    ) -> Result<()> {
        let store = self.store();
        let filling = Transaction::new_unchecked(&store.conn, TransactionBehavior::Immediate)?;
        // Leaving early drops `filling`, which takes back what was written.
        if let Some(holder) = store.conversation_holder(agent, id)? {
            return Err(held(id, holder));
        }
        if copied.is_none() {
            store.session_set_agent_session_id(session, id)?;
        }
        let taken_in = AgentEvent::TakenIn {
            agent: agent.to_string(),
            conversation: id.to_string(),
            cost_before: earlier.cost_before,
            from: copied.map(|copied| copied.folder.clone()),
            left_changes: copied.is_some_and(|copied| copied.left_changes),
        };
        store.copy_events_into(session, &earlier.events, &taken_in)?;
        Ok(filling.commit()?)
    }
}

/// The earlier conversation in Claude Code's transcript at `path`, read on a thread of its own.
async fn read_earlier(path: PathBuf) -> Result<Earlier> {
    let reading = tokio::task::spawn_blocking(move || transcripts::earlier_at(&path));
    reading.await.map_err(std::io::Error::other)?
}

/// That session `session` holds conversation `id` already.
fn held(id: &str, session: i64) -> Error {
    Error::ConversationHeld {
        conversation: id.to_string(),
        session,
    }
}

/// Why Claude Code's conversation `id`, run in `cwd`, is not taken in: the folder is gone, or
/// is the system's temporary folder.
fn left_out(id: &str, cwd: &Path) -> Error {
    let folder = cwd.display();
    let said = if cwd.is_dir() {
        format!(
            "Claude Code's conversation {id} ran in {folder}, in the system's temporary folder, \
             where Swarmed runs its own one-off sessions: it is not taken in"
        )
    } else {
        format!(
            "Claude Code's conversation {id} ran in {folder}, which is not there any more: there \
             is nothing to carry it on in"
        )
    };
    Error::TakeIn(said)
}

/// The repository and the task `goes` names, where it names them.
fn destination(goes: &Goes) -> (Option<&str>, Option<&str>) {
    match goes {
        Goes::Task { project, task } | Goes::InTask { project, task } => {
            (Some(project.as_str()), Some(task.as_str()))
        }
        Goes::NewTask { project } => (Some(project.as_str()), None),
        Goes::NewRepository { .. } | Goes::Chat => (None, None),
    }
}

/// Where a conversation goes, as `goes` says it, in words.
fn where_it_goes(goes: &Goes) -> String {
    match goes {
        Goes::Task { project, task } => {
            format!("into the task {task} of {project}, in whose worktree it ran")
        }
        Goes::InTask { project, task } => {
            format!(
                "into the task {task} of {project}, as a copy: it ran in a folder of its worktree"
            )
        }
        Goes::NewTask { project } => format!("into a new task of {project}, as a copy"),
        Goes::NewRepository { repository } => format!(
            "into a new task of {}, as a copy, once Swarmed adds that repository",
            repository.display()
        ),
        Goes::Chat => "into a new chat, as a copy: it ran in no repository".to_string(),
    }
}

/// Refuses Claude Code's conversation `id`, which goes where `goes` says, if `project` or
/// `task`, where given, names somewhere else.
fn refuse_elsewhere(
    id: &str,
    project: Option<&str>,
    task: Option<&str>,
    goes: &Goes,
) -> Result<()> {
    let (to_project, to_task) = destination(goes);
    let asked = match (project, task) {
        (Some(asked), _) if Some(asked) != to_project => format!("the repository {asked}"),
        (_, Some(asked)) if Some(asked) != to_task => format!("the task {asked}"),
        _ => return Ok(()),
    };
    let goes = where_it_goes(goes);
    let said = format!("Claude Code's conversation {id} goes {goes}, not into {asked}");
    Err(Error::TakeIn(said))
}

/// The title a conversation taken in gets: the agent's, else the start of its first message.
fn title_of(listed: &Listed, earlier: &Earlier) -> String {
    let typed = earlier.events.iter().find_map(|event| match event {
        AgentEvent::UserMessage { text, .. } => Some(text.as_str()),
        _ => None,
    });
    let first = listed.first_message.as_deref().or(typed);
    let titled = listed.title.as_deref().or(first);
    titled.map_or_default(title_from)
}

impl Store {
    /// Every conversation a stored session holds or held, closed ones included, by its agent's
    /// id and the agent's own id for it: the one it resumes, any its agent said it ran on, and
    /// any it took in, moved or copied, by the agent its `taken_in` names.
    fn conversations_held(&self) -> Result<HashSet<(String, String)>> {
        // The event's type is the first thing in its JSON, which keeps these prefix matches.
        let mut statement = self.conn.prepare(
            "SELECT agent, agent_session_id FROM sessions WHERE agent_session_id IS NOT NULL
             UNION
             SELECT s.agent, json_extract(e.event, '$.agent_session_id')
             FROM session_events e JOIN sessions s ON s.id = e.session_id
             WHERE e.event LIKE '{\"type\":\"init\"%'
               AND json_extract(e.event, '$.agent_session_id') IS NOT NULL
             UNION
             SELECT json_extract(event, '$.agent'), json_extract(event, '$.conversation')
             FROM session_events WHERE event LIKE '{\"type\":\"taken_in\"%'
               AND json_extract(event, '$.conversation') IS NOT NULL",
        )?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The session that holds or held conversation `id` of `agent`, if one does.
    fn conversation_holder(&self, agent: &str, id: &str) -> Result<Option<i64>> {
        let sql = "SELECT id FROM sessions WHERE agent = ?1 AND agent_session_id = ?2
                   UNION ALL
                   SELECT e.session_id FROM session_events e JOIN sessions s ON s.id = e.session_id
                   WHERE s.agent = ?1 AND e.event LIKE '{\"type\":\"init\"%'
                     AND json_extract(e.event, '$.agent_session_id') = ?2
                   UNION ALL
                   SELECT session_id FROM session_events
                   WHERE event LIKE '{\"type\":\"taken_in\"%'
                     AND json_extract(event, '$.agent') = ?1
                     AND json_extract(event, '$.conversation') = ?2
                   LIMIT 1";
        let holder = self
            .conn
            .query_row(sql, params![agent, id], |row| row.get(0));
        Ok(holder.optional()?)
    }

    /// Whether session `id` took in a conversation as a copy that its next start is still to
    /// fork: its latest `taken_in` has `from`, and its agent has not run, the session was not
    /// taken back and did not start anew since ([`Store::moved_on_since_taken_in`]).
    pub(crate) fn awaits_fork(&self, id: i64) -> Result<bool> {
        let taken_in = self.latest_event(id, "taken_in")?;
        let copy = matches!(taken_in, Some(AgentEvent::TakenIn { from: Some(_), .. }));
        Ok(copy && !self.moved_on_since_taken_in(id)?)
    }

    /// Whether session `id`'s agent ran, the session was taken back, or a copy in it started
    /// anew, since it took in a conversation last: an `init`, a `rewound` or a
    /// `copy_started_anew` after its latest `taken_in`.
    fn moved_on_since_taken_in(&self, id: i64) -> Result<bool> {
        // The event's type is the first thing in its JSON, which keeps these prefix matches.
        let sql = "SELECT EXISTS (SELECT 1 FROM session_events WHERE session_id = ?1
                     AND id > (SELECT MAX(id) FROM session_events WHERE session_id = ?1
                               AND event LIKE '{\"type\":\"taken_in\"%')
                     AND (event LIKE '{\"type\":\"init\"%'
                          OR event LIKE '{\"type\":\"rewound\"%'
                          OR event LIKE '{\"type\":\"copy_started_anew\"%'))";
        let moved_on = self.conn.query_row(sql, params![id], |row| row.get(0))?;
        Ok(moved_on)
    }

    /// Records `conversation` as the agent's own id for session `id`'s conversation, which its
    /// next start resumes: for a conversation moved in, which no `init` has said yet, and for an
    /// interactive helper's, on an id Swarmed chose (`helpers.rs`).
    pub(crate) fn session_set_agent_session_id(&self, id: i64, conversation: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET agent_session_id = ?2 WHERE id = ?1",
            params![id, conversation],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::NewTask;

    fn outside(agent: &str, id: &str, changed_at: Option<i64>) -> OutsideSession {
        OutsideSession {
            agent: agent.to_string(),
            id: id.to_string(),
            title: None,
            first_message: None,
            changed_at,
            messages: None,
            open_elsewhere: None,
            folder: PathBuf::from("/w/one"),
            goes: Goes::Chat,
        }
    }

    #[test]
    fn the_one_changed_last_comes_first_and_those_that_do_not_say_last() {
        let mut sessions = [
            outside("codex", "b", None),
            outside("claude", "old", Some(10)),
            outside("codex", "a", None),
            outside("claude", "new", Some(20)),
        ];
        sessions.sort_by(newest_first);
        let ids: Vec<&str> = sessions.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["new", "old", "a", "b"]);
    }

    fn task(dir: &Path, name: &str) -> Task {
        let worktree_path = dir.join(name);
        std::fs::create_dir_all(&worktree_path).expect("makes the worktree");
        Task {
            id: 1,
            project_id: 1,
            name: name.to_string(),
            branch: name.to_string(),
            base_ref: "main".to_string(),
            worktree_path,
            slot: 1,
            setup: crate::store::SetupStatus::Ok,
            setup_reason: None,
            archived: false,
            environment: None,
            pinned: false,
            done_at: None,
            done_why: None,
            issue: None,
            tracker_issue: None,
            highlight: None,
            fetched_head: None,
            account: None,
            group_task: None,
        }
    }

    #[test]
    fn a_folder_is_a_tasks_worktree_as_written_or_once_resolved() {
        let dir = tempfile::tempdir().expect("makes a folder");
        let worktrees = [Worktree::of(task(dir.path(), "one"))];
        let named = |cwd: &Path| worktree_of(&worktrees, cwd).map(|w| w.task.name.as_str());
        assert_eq!(named(&dir.path().join("one")), Some("one"));
        // On macOS the temporary folder is reached through a link.
        let real = dir.path().canonicalize().expect("resolves").join("one");
        assert_eq!(named(&real), Some("one"));
        // Through a `..` that comes back to it.
        assert_eq!(named(&dir.path().join("one/../one")), Some("one"));
        assert_eq!(named(dir.path()), None);
        assert_eq!(named(&dir.path().join("elsewhere")), None);
    }

    #[test]
    fn an_acp_agent_is_asked_about_the_folder_it_is_started_in() {
        let dir = tempfile::tempdir().expect("makes a folder");
        let worktrees = [Worktree::of(task(dir.path(), "one"))];
        assert_eq!(folders(&worktrees), [dir.path().join("one")]);
    }

    #[test]
    fn a_holder_that_could_not_be_checked_is_refused_in_words_that_say_so() {
        let open = refusal(
            "c",
            Holder {
                pid: 42,
                checked: true,
            },
        )
        .to_string();
        assert!(
            open.contains("open in another Claude Code (process 42)"),
            "{open}"
        );
        let unchecked = refusal(
            "c",
            Holder {
                pid: 42,
                checked: false,
            },
        );
        assert!(
            matches!(unchecked, Error::OpenUnchecked { pid: 42, .. }),
            "{unchecked:?}"
        );
        let said = unchecked.to_string();
        assert!(said.starts_with("Swarmed could not check"), "{said}");
    }

    #[test]
    fn a_title_is_the_agents_else_the_first_message_typed() {
        let typed = |text: &str| AgentEvent::UserMessage {
            text: text.to_string(),
            remote: false,
            outside: true,
            at_reset: false,
            after_error: false,
            from_session: None,
            scheduled: None,
            watched: None,
            pull_fix: None,
        };
        let earlier = Earlier {
            events: vec![typed("Fix the login\nand more"), typed("then this")],
            cost_before: None,
        };
        let listed = Listed {
            title: Some("Login fix".to_string()),
            first_message: Some("Fix the login form".to_string()),
            ..Listed::default()
        };
        assert_eq!(title_of(&listed, &earlier), "Login fix");
        let untitled = Listed {
            title: None,
            ..listed
        };
        assert_eq!(title_of(&untitled, &earlier), "Fix the login form");
        // An ACP agent tells no first message: the replay's is taken.
        assert_eq!(title_of(&Listed::default(), &earlier), "Fix the login");
        assert_eq!(title_of(&Listed::default(), &Earlier::default()), "");
    }

    #[test]
    fn a_conversation_a_session_holds_or_held_is_held() {
        let dir = tempfile::tempdir().expect("makes a folder");
        let store = Store::open(&dir.path().join("swarmed.db")).expect("opens");
        let project = store.project_insert("p", dir.path()).expect("inserts");
        let task = store
            .task_insert(&NewTask {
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
        let options = SessionOptions {
            agent: Some("codex".to_string()),
            ..SessionOptions::default()
        };
        let codex = store.session_insert(task.id, &options).expect("inserts").id;
        store
            .session_set_agent_session_id(codex, "now")
            .expect("sets");
        let claude = store
            .session_insert(task.id, &SessionOptions::default())
            .expect("inserts")
            .id;
        let init = |id: &str| AgentEvent::Init {
            agent_session_id: id.to_string(),
            model: "opus".to_string(),
            permission_mode: "default".to_string(),
            api_key_source: "none".to_string(),
            mcp_servers: vec![],
            skills: 0,
            slash_commands: vec![],
            capabilities: vec![],
            agent_version: None,
        };
        // A conversation `/clear` or a rewind left behind, then the one it runs on now.
        store
            .record(claude, &init("before"), None, None)
            .expect("records");
        store
            .record(claude, &init("after"), None, None)
            .expect("records");
        store.session_close(claude, None).expect("closes");
        // One taken in, which a rewind to before it ran here made the session let go of.
        let taken_in = AgentEvent::TakenIn {
            agent: "codex".to_string(),
            conversation: "from-a-terminal".to_string(),
            cost_before: None,
            from: None,
            left_changes: false,
        };
        store.record(codex, &taken_in, None, None).expect("records");
        // One copied in, by the folder it ran in alone, with no id of its own yet.
        let copied = store
            .session_insert(task.id, &SessionOptions::default())
            .expect("inserts")
            .id;
        let copy = AgentEvent::TakenIn {
            agent: CLAUDE.to_string(),
            conversation: "copied".to_string(),
            cost_before: None,
            from: Some(PathBuf::from("/code/demo")),
            left_changes: false,
        };
        store.record(copied, &copy, None, None).expect("records");
        let held = store.conversations_held().expect("reads");
        let pair = |agent: &str, id: &str| (agent.to_string(), id.to_string());
        let expected = [
            pair("codex", "now"),
            pair(CLAUDE, "before"),
            pair(CLAUDE, "after"),
            pair("codex", "from-a-terminal"),
            pair(CLAUDE, "copied"),
        ];
        assert_eq!(held, HashSet::from(expected));
        let holder = |agent, id| store.conversation_holder(agent, id).expect("reads");
        assert_eq!(holder("codex", "now"), Some(codex));
        assert_eq!(holder(CLAUDE, "before"), Some(claude));
        assert_eq!(holder("codex", "from-a-terminal"), Some(codex));
        assert_eq!(holder(CLAUDE, "copied"), Some(copied));
        assert_eq!(holder(CLAUDE, "from-a-terminal"), None);
        // Held by agent: another agent's conversation of the same id is not.
        assert_eq!(holder(CLAUDE, "now"), None);
        assert_eq!(holder("codex", "nowhere"), None);
    }

    fn taken_in(from: Option<&str>, left_changes: bool) -> AgentEvent {
        AgentEvent::TakenIn {
            agent: CLAUDE.to_string(),
            conversation: "c".to_string(),
            cost_before: None,
            from: from.map(PathBuf::from),
            left_changes,
        }
    }

    #[test]
    fn a_copy_is_told_where_it_began_and_where_it_works_now() {
        let cwd = Path::new("/home/me/swarmed/demo/fix");
        let told = |taken_in: &AgentEvent, chat: bool| copy_guidance(Some(taken_in), cwd, chat);
        let task = told(&taken_in(Some("/code/demo"), false), false).expect("told");
        assert!(task.starts_with(COPY_HEADING), "{task}");
        assert!(
            task.contains(
                "This conversation began outside Swarmed, in `/code/demo`, and goes on here as a \
                 copy; the one there stays as it was. You now work in \
                 `/home/me/swarmed/demo/fix`, a new worktree started from the commit that folder \
                 was on, with its uncommitted changes copied in. The earlier tool calls name \
                 paths in `/code/demo`: read and change nothing there, and work only in \
                 `/home/me/swarmed/demo/fix`."
            ),
            "{task}"
        );
        let left = told(&taken_in(Some("/code/demo"), true), false).expect("told");
        assert!(
            left.contains("without its uncommitted changes, which were left out"),
            "{left}"
        );
        let chat = told(&taken_in(Some("/home/me/notes"), false), true).expect("told");
        assert!(
            chat.ends_with(
                "You now work in `/home/me/swarmed/demo/fix`, a chat's folder, with no \
                 repository. The earlier tool calls name paths in `/home/me/notes`: read and \
                 change nothing there."
            ),
            "{chat}"
        );
        let inside = told(
            &taken_in(Some("/home/me/swarmed/demo/fix/src"), false),
            false,
        );
        let inside = inside.expect("told");
        assert!(
            inside.ends_with(
                "in `/home/me/swarmed/demo/fix/src`, a folder of this worktree, and goes on \
                 here as a copy. You now work from the worktree's top, \
                 `/home/me/swarmed/demo/fix`."
            ),
            "{inside}"
        );
        // A move, and a session that took nothing in, are told nothing of it.
        assert_eq!(told(&taken_in(None, false), false), None);
        assert_eq!(copy_guidance(None, cwd, false), None);
    }

    #[test]
    fn a_conversation_asked_into_somewhere_it_does_not_go_is_refused_in_words() {
        let goes = Goes::NewTask {
            project: "demo".to_string(),
        };
        assert!(refuse_elsewhere("c", Some("demo"), None, &goes).is_ok());
        assert!(refuse_elsewhere("c", None, None, &goes).is_ok());
        let other = refuse_elsewhere("c", Some("other"), None, &goes).expect_err("refused");
        assert_eq!(
            other.to_string(),
            "Claude Code's conversation c goes into a new task of demo, as a copy, not into the \
             repository other"
        );
        let task = refuse_elsewhere("c", Some("demo"), Some("one"), &goes).expect_err("refused");
        assert!(
            task.to_string().ends_with("not into the task one"),
            "{task}"
        );
        let moved = Goes::Task {
            project: "demo".to_string(),
            task: "one".to_string(),
        };
        assert!(refuse_elsewhere("c", Some("demo"), Some("one"), &moved).is_ok());
        let chat = refuse_elsewhere("c", Some("demo"), None, &Goes::Chat).expect_err("refused");
        assert!(chat.to_string().contains("into a new chat"), "{chat}");
    }

    #[test]
    fn a_copy_has_run_once_an_init_or_a_rewind_follows_its_taking_in() {
        let dir = tempfile::tempdir().expect("makes a folder");
        let store = Store::open(&dir.path().join("swarmed.db")).expect("opens");
        let project = store.project_insert("p", dir.path()).expect("inserts");
        let task = store
            .task_insert(&NewTask {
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
        let session = store
            .session_insert(task.id, &SessionOptions::default())
            .expect("inserts")
            .id;
        let ran = || store.moved_on_since_taken_in(session).expect("reads");
        assert!(!ran(), "nothing taken in");
        let init = AgentEvent::Init {
            agent_session_id: "before".to_string(),
            model: "opus".to_string(),
            permission_mode: "default".to_string(),
            api_key_source: "none".to_string(),
            mcp_servers: vec![],
            skills: 0,
            slash_commands: vec![],
            capabilities: vec![],
            agent_version: None,
        };
        store.record(session, &init, None, None).expect("records");
        store
            .record(session, &taken_in(Some("/code"), false), None, None)
            .expect("records");
        assert!(!ran(), "an init before it does not count");
        store.record(session, &init, None, None).expect("records");
        assert!(ran());
    }
}
