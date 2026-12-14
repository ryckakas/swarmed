//! Taking in a conversation started outside Swarmed (#710): one the user began with Claude Code
//! or an ACP agent in a terminal, in a task's worktree, carried on here as a session.
//!
//! [`Core::outside_sessions`] lists a repository's, [`Core::session_take_in`] makes a session of
//! one. The session shows the earlier conversation, says where it came from
//! ([`AgentEvent::TakenIn`]) and holds the agent's own id for it (`agent_session_id`), so that
//! its next start resumes it as any session's does: `--resume` for Claude Code, `session/resume`
//! or `session/load` for an ACP agent.
//!
//! - **Worktrees only.** The folders asked about are the worktrees of the repository's tasks
//!   that are not removed, never its own checkout: a conversation run there made its changes
//!   outside any task, and each one taken in goes into the task it ran in. A folder an agent
//!   names is matched to a task as it is written, else as the system resolves it. Claude Code
//!   records a folder with its links followed, so it is asked about both, where they differ:
//!   a home or `~/swarmed` that is a link loses nothing. A chat has no repository, and none.
//! - **Each agent as it can.** Claude Code's transcripts are read by its id
//!   (`agent/claude/transcripts.rs`), from `~/.claude` beside its config file only and never
//!   from `$CLAUDE_CONFIG_DIR`: Swarmed removes `CLAUDE*` variables from the Claude Code it
//!   starts (`apply_auth`), which could not resume a conversation kept elsewhere. Every other
//!   agent that is installed is asked at once ([`AgentBackend::listed`]), with the stored API
//!   keys as a session's start has them; one that cannot list its conversations lists none. An
//!   agent that fails or does not answer in time is a line in [`OutsideSessions::problems`],
//!   never an error of the listing: an ACP agent gives up after 45 seconds of its own
//!   (`agent_models::ANSWER_TIMEOUT`), Claude Code's transcripts after [`LISTING_TIMEOUT`].
//! - **Held ones are not offered.** A conversation a stored session holds or held, closed ones
//!   included, is not listed and is refused ([`Error::ConversationHeld`]): its id, one its agent
//!   said it ran on (`init`), such as one a rewind or `/clear` left behind, and one it took in
//!   (`taken_in`), which a rewind to before its first turn here makes it let go of. A second
//!   take-in of one at the same moment, in this Swarmed or another, waits for the first's write
//!   and gives way: the check, the id and the copy are one transaction that writes at once.
//! - **Swarmed's own Claude Code is not outside.** An interactive helper's runs in the task's
//!   worktree with its own screen and keeps a transcript there; it is started on an id Swarmed
//!   chooses, which its session holds (`helpers.rs`). One a `/clear` in it starts is new, and
//!   is listed once something answered in it. Claude Code opened on `/vim` and the like from a
//!   session's terminal starts a conversation of its own too, which holds the command as typed
//!   and nothing that answered it: Claude Code's are listed only once something has
//!   (`transcripts.rs`).
//! - **Driven once.** Two agents on one conversation would each go on from where they think it
//!   stands. Claude Code keeps a record of each process it runs and the conversation it holds:
//!   taking one in is refused while another Claude Code holds it ([`Error::OpenElsewhere`]),
//!   and so is every start of a session that took one in (`launch` in `sessions.rs`), so that
//!   restarts are covered too. The Claude Code this Swarmed runs writes those records as well:
//!   a start passes over the session's own last run, which may still be on its way out, and a
//!   take-in nothing, since no session holds what it takes in. Where whether a record's process
//!   lives cannot be checked, it counts, and the refusal says so ([`Error::OpenUnchecked`]):
//!   better refused than driven twice. ACP agents keep no such record: nothing is checked, and
//!   the user is told to close the conversation first.
//! - **The whole earlier conversation shows**: what was typed, marked as typed outside Swarmed,
//!   the replies, thinking, tool calls and their results, each turn ended without a cost. For
//!   Claude Code it is read from the transcript; an ACP agent replays it as it loads it
//!   ([`AgentBackend::replayed`]), started in the folder it ran in with the stored keys, in plan
//!   mode and with no MCP servers, and stopped once it has. The copy is stored as a fork's is
//!   (`Store::copy_events_into`), closed by the `TakenIn`, and the session is left read.
//! - **Earlier costs are counted apart.** The earlier turns' cost is unknown, and counts as
//!   unpriced, never as free. Claude Code and an agent that says the protocol's running total go
//!   on with the conversation's total across a resume: the total said before the take-in,
//!   [`AgentEvent::TakenIn`]'s `cost_before`, is where the session's costs start from, not
//!   something it spent (`costs.rs`, `analytics.rs`, `Store::latest_cost`).
//! - **Nothing is written into the agent's files**, and nothing of them is copied: the agent goes
//!   on with its own record of the conversation.
//! - **Nothing half made.** A session that could not be filled is deleted again, as a fork is.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Serialize;

use crate::agent::transcripts::{self, Holder};
use crate::agent::{AgentBackend, AgentEvent, Earlier, Listed, Listing, SessionSpec, Supervision};
use crate::agents::{AgentInfo, CLAUDE};
use crate::error::{Error, Result};
use crate::fork::supervision_on;
use crate::paths::Paths;
use crate::secrets::SecretEnv;
use crate::sessions::{Live, Session, SessionOptions, title_from};
use crate::store::{Store, Task};
use crate::{Core, lock};

#[allow(dead_code, reason = "the take-in of a copy is to call it")]
mod changes;
#[allow(dead_code, reason = "the listing and the take-in are to call it")]
mod folders;

pub use folders::Goes;

/// How long any agent's listing may take, beyond which it is said not to have answered. An ACP
/// agent gives up sooner by itself (`agent_models::ANSWER_TIMEOUT`, 45 seconds), so this is
/// what limits reading Claude Code's transcripts, which have no limit of their own, such as on
/// a disk that hangs, and a backend that sets none.
const LISTING_TIMEOUT: Duration = Duration::from_secs(60);

/// What an agent that does not list its conversations in time is said to have done.
const NOT_IN_TIME: &str = "it did not answer in time";

/// The conversations started outside Swarmed in a repository's tasks, as
/// [`Core::outside_sessions`] lists them.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct OutsideSessions {
    /// The conversations no session holds, the one changed last first; those that do not say
    /// when they changed last.
    pub sessions: Vec<OutsideSession>,
    /// The agents whose conversations could not be listed, one line each, by name and why:
    /// `Codex: it did not answer in time`.
    pub problems: Vec<String>,
}

/// A conversation started outside Swarmed, in one of a repository's tasks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutsideSession {
    /// The agent that holds it, by its id.
    pub agent: String,
    /// The agent's own id for it, which [`Core::session_take_in`] takes.
    pub id: String,
    /// The task whose worktree it ran in, by name.
    pub task: String,
    /// Its title, if the agent gave it one.
    pub title: Option<String>,
    /// The first message the user typed in it, if the agent tells.
    pub first_message: Option<String>,
    /// When it last changed, in seconds since 1970, if the agent tells.
    pub changed_at: Option<i64>,
    /// How many messages it shows, if the agent tells.
    pub messages: Option<u32>,
    /// Whether another process has it open now, such as Claude Code in a terminal; `None` where
    /// the agent cannot tell.
    pub open_elsewhere: Option<bool>,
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

/// `listed`, on `agent`, as it is offered: in the task whose worktree it ran in, if it ran in
/// one of `worktrees`.
fn offered(agent: &str, listed: Listed, worktrees: &[Worktree]) -> Option<OutsideSession> {
    let worktree = worktree_of(worktrees, &listed.cwd)?;
    Some(OutsideSession {
        agent: agent.to_string(),
        id: listed.id,
        task: worktree.task.name.clone(),
        title: listed.title,
        first_message: listed.first_message,
        changed_at: listed.changed_at,
        messages: listed.messages,
        open_elsewhere: listed.open_elsewhere,
    })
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

/// The folders of `worktrees` that `agent` is asked about: each as it is written, and for
/// Claude Code, which records a folder with its links followed, also so where that differs.
fn folders(worktrees: &[Worktree], agent: &str) -> Vec<PathBuf> {
    let mut folders = Vec::with_capacity(worktrees.len());
    for worktree in worktrees {
        let written = &worktree.task.worktree_path;
        let resolved = worktree.real.as_ref().filter(|real| *real != written);
        folders.push(written.clone());
        folders.extend(resolved.filter(|_| agent == CLAUDE).cloned());
    }
    folders
}

/// Claude Code's conversations of the folders `cwds`, from its home `home`, but for those in
/// `skip`: read on a thread of their own, as a listing.
fn claude_listing(home: PathBuf, cwds: Vec<PathBuf>, skip: HashSet<String>) -> Listing {
    let reading = move || transcripts::conversations(&home, &cwds, &skip);
    Box::pin(async move {
        let read = tokio::task::spawn_blocking(reading).await;
        read.map_err(|_| "its transcripts could not be read".to_string())
    })
}

/// `listing`, or that it did not answer if it takes longer than [`LISTING_TIMEOUT`].
fn in_time(listing: Listing) -> Listing {
    Box::pin(async move {
        let said = tokio::time::timeout(LISTING_TIMEOUT, listing).await;
        said.unwrap_or_else(|_| Err(NOT_IN_TIME.to_string()))
    })
}

impl OutsideSessions {
    /// Adds what agent `info` said of its conversations: those of `worktrees` that nobody holds,
    /// or why it could not list them.
    fn add(
        &mut self,
        info: &AgentInfo,
        said: std::result::Result<Vec<Listed>, String>,
        worktrees: &[Worktree],
        held: &HashSet<(String, String)>,
    ) {
        let listed = match said {
            Ok(listed) => listed,
            Err(why) => return self.problems.push(format!("{}: {why}", info.name)),
        };
        let free = listed
            .into_iter()
            .filter(|listed| !held.contains(&(info.id.clone(), listed.id.clone())));
        let offered = free.filter_map(|listed| offered(&info.id, listed, worktrees));
        self.sessions.extend(offered);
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

/// Refuses to start the agent of session `id`, which resumes conversation `resume`, while
/// another Claude Code holds it, if the session took in a conversation of Claude Code's
/// (`launch` in `sessions.rs`). The session's own last run, which may still be on its way out,
/// is passed over. The store is let go of before anything else is asked.
pub(crate) fn refuse_driven_twice(
    store: &Mutex<Store>,
    live: &Live,
    paths: &Paths,
    id: i64,
    resume: Option<&str>,
) -> Result<()> {
    let Some(resume) = resume else {
        return Ok(());
    };
    let taken_in = lock(store).latest_event(id, "taken_in")?;
    match taken_in {
        Some(AgentEvent::TakenIn { agent, .. }) if agent == CLAUDE => {
            let own = lock(&live.pids).get(&id).copied();
            refuse_if_open(paths, resume, own)
        }
        _ => Ok(()),
    }
}

impl Core {
    /// The conversations started outside Swarmed in the worktrees of repository `project`'s
    /// tasks that no session holds, the one changed last first, with the agents that could not
    /// list theirs (`outside.rs`). Claude Code's are read from its transcripts, and every other
    /// agent that is installed is asked for its own, all at once. A chat has no repository.
    pub async fn outside_sessions(&self, project: &str) -> Result<OutsideSessions> {
        let worktrees = self.task_worktrees(project, None)?;
        let mut outside = OutsideSessions::default();
        if worktrees.is_empty() {
            return Ok(outside);
        }
        let held = self.store().conversations_held()?;
        let agents = self.agents();
        let env = self.keys_for(agents.iter().map(|info| info.id.as_str()))?;
        let mut asked = Vec::with_capacity(agents.len());
        for info in agents {
            let skip = held_by(&held, &info.id);
            let listing = self.listing_of(&info.id, &worktrees, skip, &env)?;
            asked.push((info, tokio::spawn(listing)));
        }
        for (info, listing) in asked {
            let stopped = |_| Err("it stopped before answering".to_string());
            let said = listing.await.unwrap_or_else(stopped);
            outside.add(&info, said, &worktrees, &held);
        }
        outside.sessions.sort_by(newest_first);
        Ok(outside)
    }

    /// Takes in conversation `id` of `agent`, started outside Swarmed in the worktree of task
    /// `task` of repository `project`, or with `None` of whichever of its tasks it ran in: a new
    /// session in that task, showing the earlier conversation, whose next start resumes it
    /// (`outside.rs`). Nothing runs until it is started.
    ///
    /// Refused if a session holds the conversation already ([`Error::ConversationHeld`]), and
    /// for Claude Code while another Claude Code has it open ([`Error::OpenElsewhere`]), or
    /// whether it does cannot be checked ([`Error::OpenUnchecked`]). One that is not found, or
    /// that its agent could not list or replay, is refused in words.
    pub async fn session_take_in(
        &self,
        project: &str,
        agent: &str,
        id: &str,
        task: Option<&str>,
    ) -> Result<Session> {
        let worktrees = self.task_worktrees(project, task)?;
        let backend = self.agents_now().backend(agent)?;
        if let Some(session) = self.store().conversation_holder(agent, id)? {
            return Err(held(id, session));
        }
        let (listed, task) = self.outside_found(agent, id, &worktrees).await?;
        if agent == CLAUDE {
            // No process of Swarmed's holds a conversation no session holds.
            refuse_if_open(&self.paths, id, None)?;
        }
        let earlier = self
            .earlier_of(agent, id, &listed.cwd, backend.as_ref())
            .await?;
        let options = SessionOptions {
            agent: Some(agent.to_string()),
            title: Some(title_of(&listed, &earlier)),
            // As a new session starts, where its agent plans first (`fork::supervision_on`).
            supervision: supervision_on(agent, self.settings()?.default_supervision),
            ..SessionOptions::default()
        };
        let session = self.session_insert(task.id, &options)?;
        if let Err(error) = self.fill_taken_in(session.id, agent, id, &earlier) {
            // Half a take-in is none: nothing of it is left.
            self.store().session_delete(session.id).ok();
            return Err(error);
        }
        // Front ends learn of a session this process made only when told.
        self.live.publish_apart(AgentEvent::TreeChanged);
        self.session(session.id)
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

    /// The stored API keys, as a session's start hands them to an agent other than Claude
    /// Code, if any of `agents` is one; read from the keychain only then.
    fn keys_for<'a>(&self, mut agents: impl Iterator<Item = &'a str>) -> Result<SecretEnv> {
        if agents.any(|agent| agent != CLAUDE) {
            self.key_env()
        } else {
            Ok(SecretEnv::default())
        }
    }

    /// How `agent`'s conversations of `worktrees` are listed, but for those in `skip`, asked
    /// with `env`: a listing that ends by itself, and in time.
    fn listing_of(
        &self,
        agent: &str,
        worktrees: &[Worktree],
        skip: HashSet<String>,
        env: &SecretEnv,
    ) -> Result<Listing> {
        let cwds = folders(worktrees, agent);
        if agent == CLAUDE {
            let listing = claude_listing(self.paths.claude_home(), cwds, skip);
            return Ok(in_time(listing));
        }
        let listing = self.agents_now().backend(agent)?.listed(cwds, env.clone());
        Ok(in_time(listing))
    }

    /// Conversation `id` of `agent` as it lists it, in one of `worktrees`, with the task whose
    /// worktree it ran in; else why not, in words.
    async fn outside_found(
        &self,
        agent: &str,
        id: &str,
        worktrees: &[Worktree],
    ) -> Result<(Listed, Task)> {
        let env = self.keys_for(std::iter::once(agent))?;
        // Those a session holds are refused before this, and need not be read.
        let skip = held_by(&self.store().conversations_held()?, agent);
        let listing = self.listing_of(agent, worktrees, skip, &env)?;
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

    /// What was said in conversation `id` of `agent` before it was taken in, in the folder
    /// `cwd` the agent says it ran in, which may be a task's worktree with its links followed:
    /// read from Claude Code's transcript, or replayed by `backend`.
    async fn earlier_of(
        &self,
        agent: &str,
        id: &str,
        cwd: &Path,
        backend: &dyn AgentBackend,
    ) -> Result<Earlier> {
        let cwd = cwd.to_path_buf();
        if agent == CLAUDE {
            let (home, id) = (self.paths.claude_home(), id.to_string());
            let reading =
                tokio::task::spawn_blocking(move || transcripts::earlier(&home, &cwd, &id));
            let read = reading.await.map_err(std::io::Error::other)?;
            return read;
        }
        // Only to replay it: in plan mode, and with no MCP servers or instructions of Swarmed's.
        let spec = SessionSpec {
            cwd,
            resume: Some(id.to_string()),
            env: self.key_env()?,
            supervision: Supervision::Plan,
            ..SessionSpec::default()
        };
        backend.replayed(spec).await
    }

    /// Fills session `session`, just made, with `earlier` and the `TakenIn` that closes it, and
    /// makes it hold conversation `id` of `agent`, unless another session took it in meanwhile.
    /// One transaction that writes at once, from the check to the copy: a take-in of the same
    /// conversation in another Swarmed waits for it, then finds it held.
    fn fill_taken_in(&self, session: i64, agent: &str, id: &str, earlier: &Earlier) -> Result<()> {
        let store = self.store();
        let filling = Transaction::new_unchecked(&store.conn, TransactionBehavior::Immediate)?;
        // Leaving early drops `filling`, which takes back what was written.
        if let Some(holder) = store.conversation_holder(agent, id)? {
            return Err(held(id, holder));
        }
        store.session_set_agent_session_id(session, id)?;
        let taken_in = AgentEvent::TakenIn {
            agent: agent.to_string(),
            conversation: id.to_string(),
            cost_before: earlier.cost_before,
            from: None,
            left_changes: false,
        };
        store.copy_events_into(session, &earlier.events, &taken_in)?;
        Ok(filling.commit()?)
    }
}

/// That session `session` holds conversation `id` already.
fn held(id: &str, session: i64) -> Error {
    Error::ConversationHeld {
        conversation: id.to_string(),
        session,
    }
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
    /// any it took in, by the agent its `taken_in` names.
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

    /// Records `conversation` as the agent's own id for session `id`'s conversation, which its
    /// next start resumes: for a conversation taken in, which no `init` has said yet, and for an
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
            task: "one".to_string(),
            title: None,
            first_message: None,
            changed_at,
            messages: None,
            open_elsewhere: None,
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
            highlight: None,
            fetched_head: None,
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
    fn claude_code_is_asked_about_a_worktree_as_written_and_with_its_links_followed() {
        let dir = tempfile::tempdir().expect("makes a folder");
        let worktrees = [Worktree::of(task(dir.path(), "one"))];
        let written = dir.path().join("one");
        let real = written.canonicalize().expect("resolves");
        let both = if real == written {
            vec![written.clone()]
        } else {
            vec![written.clone(), real]
        };
        assert_eq!(folders(&worktrees, CLAUDE), both);
        // Another agent is asked about the folder it is started in.
        assert_eq!(folders(&worktrees, "codex"), [written]);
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
                fetched_head: None,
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
        let held = store.conversations_held().expect("reads");
        let pair = |agent: &str, id: &str| (agent.to_string(), id.to_string());
        let expected = [
            pair("codex", "now"),
            pair(CLAUDE, "before"),
            pair(CLAUDE, "after"),
            pair("codex", "from-a-terminal"),
        ];
        assert_eq!(held, HashSet::from(expected));
        let holder = |agent, id| store.conversation_holder(agent, id).expect("reads");
        assert_eq!(holder("codex", "now"), Some(codex));
        assert_eq!(holder(CLAUDE, "before"), Some(claude));
        assert_eq!(holder("codex", "from-a-terminal"), Some(codex));
        assert_eq!(holder(CLAUDE, "from-a-terminal"), None);
        // Held by agent: another agent's conversation of the same id is not.
        assert_eq!(holder(CLAUDE, "now"), None);
        assert_eq!(holder("codex", "nowhere"), None);
    }
}
