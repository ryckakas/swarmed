//! What sessions can do about each other: see who else is at work, read what another has said,
//! leave it a message, start a new session beside themselves, start a new task for work that
//! needs a branch of its own (`peers/tasks.rs`), and close and reopen the sessions they started.
//!
//! A session or task an agent starts with `beside` is to be shown beside the starter's where the
//! user sees it ([`AgentEvent::Beside`], `put_beside`). It is only published, on the starter's
//! id, never recorded: the window adds it only if the starter is on screen there and there is
//! room, and never moves the keyboard to it.
//!
//! A closed session is reached only by the session it works for and whose agent started it,
//! the one that could close it (`peer_close`): `list_sessions` lists it to that one alone, with
//! who closed it, if that one may start a session with its role, and only an explicit reopen
//! (`send_message` with `reopen`) brings it back, checked as a start is. One whose agent then
//! does not start is closed again as it was. A plain message never does: it must not start an agent where no
//! list shows it, nor bring back sessions closed to make room under `Settings::max_workers`.
//! Who closed it does not matter: one the user closed is the agent's to reopen too, when work
//! for it comes back, such as a review's fix round on the pull request it opened.
//!
//! Agents reach this through Swarmed's own tool server. That server is a process the agent
//! starts. Each listener owns a private temporary directory and gives its socket address to
//! the helpers of sessions started here. Older versions sweep only top-level socket files.
//! Requests and answers are newline-delimited JSON.
//!
//! A message to a busy session waits in its queue until its turn ends (`queue.rs`), and no
//! turn is interrupted for it: that is how agents are told messages arrive, and they are told
//! to end their turn rather than wait in it. Some agents poll their workers with
//! `read_session` all the same, holding one turn open, and would never see what the workers
//! wrote to them. So that such an agent gets what it expects, what `read_session` answers
//! session `from` about session X goes on, after X's conversation and set apart from it, with
//! what X left in `from`'s queue, oldest first and at most [`HANDED_AT_ONCE`] of them, which are
//! taken out of the queue (`Core::queue_hand_over`). Only where the call is seen to be `from`'s
//! own agent's (`peers/own_calls.rs`): one a sub-agent or a script makes in its name gets the
//! conversation alone, and the messages wait, since one of those would take them unseen. The agent got them, so they count as
//! received: nothing else is recorded, no turn starts for them, and they do not arrive again.
//! Agents are told this as a fact about the answer, never as a way to receive messages, and
//! never to poll. The digest is read first, so that a session `from` may not read gets nothing
//! and takes nothing; an answer that cannot be given puts back what was taken. Then come how
//! many messages still wait in `from`'s queue and from whom (`Core::queue_notice`), never their
//! text; `list_sessions` ends with that alone, and takes nothing. All of it is added where the
//! tools are called (`read_said`, `with_waiting`), so `peer_sessions` and `peer_digest` stay
//! pure readers, what other readers get.

use std::ops::RangeInclusive;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{Arc, Weak};

use serde::Serialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};

use crate::accounts::AccountChoice;
use crate::agent::{AgentEvent, Auth, Effort, Supervision};
use crate::chats::CHATS;
use crate::cloud::{CloudOrigin, CloudProvider};
use crate::devices::agents as device_agents;
use crate::error::{Error, Result};
use crate::queue::Handed;
use crate::roles::Role;
use crate::server_name::{self, ServerName};
use crate::sessions::{
    ClosedBy, Origin, Reached, Session, SessionOptions, SessionStatus, is_busy_status,
};
use crate::skills::calling;
use crate::store::Project;
use crate::toolserver::{
    DELEGATE_TO_CLOUD, HELPER_HOOK, SEND_MESSAGE, SHOW_BROWSER, SPAWN_SESSION, START_TASK,
};
use crate::{Core, Task, deciding, git_hooks, parents, rewind, roles};

mod own_calls;
mod tasks;

pub(crate) use own_calls::{Called, OwnCalls};
pub use tasks::PeerTask;

/// How many open sessions may work for one session unless the user chose otherwise.
///
/// Beyond it its agent starts no more, beside it or in a task, so that a runaway agent stops
/// here instead of filling the machine. The user's choice is `Settings::max_workers`.
pub const MAX_SPAWNED: usize = 6;
/// How many open sessions the settings may let work for one session, at the fewest and the
/// most.
pub const WORKER_LIMITS: RangeInclusive<usize> = 1..=20;
/// How many sessions with a role may work one for another in a row.
///
/// That is an architect, its planners, a planner one of them started in a task of its own for
/// work outside its part, and that one's implementers. A chain of roles that start one another
/// stops here.
pub const MAX_DEPTH: usize = 4;
/// How much of another session's conversation is handed over at most, in characters.
const DIGEST_CHARS: usize = 8000;
/// How many of a session's messages are read when no number is asked for.
const DIGEST_MESSAGES: usize = 12;
/// The tool an agent reads another session with, which may hand over what that one sent it.
const READ_SESSION: &str = "read_session";
/// How many of the messages a session left in its reader's queue `read_session` hands over at
/// once, so that an agent is not handed very much in one answer: the rest arrive when its turn
/// ends, unless a later read hands them over first.
const HANDED_AT_ONCE: usize = 5;
/// How many of the closed sessions a session may reopen `list_sessions` lists, the latest
/// closed: one that closed many helpers over a long task is not told of all of them each time.
/// Those left out are counted, and can still be reopened.
const CLOSED_LISTED: usize = 10;

/// What an agent that has the server under a name of this installation's own is told of that name.
const NAME_KEPT: &str = ". That name is this installation's own: leave it out of files, commits \
and pull requests. Its tools";

/// What an agent given the tool server as `server` is told about these tools, as part of Swarmed's
/// guidance.
pub(crate) fn instructions(server: &ServerName) -> String {
    let kept = match server {
        ServerName::Plain => "",
        ServerName::Own(_) => NAME_KEPT,
    };
    INSTRUCTIONS
        .replace(server_name::PLACE, &server.told("tool server", "…"))
        .replace("{kept}", kept)
}

/// What [`instructions`] says, with `{kept}` where [`NAME_KEPT`] goes.
const INSTRUCTIONS: &str = "\
# Other sessions

You are one of possibly several agent sessions the user runs side by side in Swarmed, each in \
a task with its own git worktree. The {server} lets you work with the others{kept}:
- `list_sessions`: who else is there, in which task, whether they are busy, and which session \
each works for; also the sessions you started that are closed, which you can reopen.
- `read_session`: the latest messages of another session; it also returns what that session \
wrote to you that still waits in your queue, which then counts as received.
- `send_message`: leave another session a message. It arrives as a message in its \
conversation, at once if it is idle, else when its turn ends. With `reopen`, it reopens a \
session you started that is closed, when work for it comes back, and its agent goes on with \
its conversation as it was.
- `spawn_session`: start a new session in your own worktree with a prompt of yours, for a part \
of the work that can go on beside you. It shares your files, so give it a part that does not \
collide with what you are editing. It works for you, and is told to report back to you with \
`send_message` when it is done; you do not have to wait for it. With `interactive`, it is a \
helper that runs Claude Code in a terminal the user watches, only for a tool your session \
lacks that Claude Code offers only with its own screen, such as `Artifact` where your session \
has none.
- `start_task`: start a new task, with a branch, worktree and session of its own, for work that \
needs a branch of its own: a separate change, a fix to another pull request, the next pull \
request of a stack. Its session gets your prompt once the task is set up, works for you, and \
reports back to you like a spawned one.
- `close_session`: put away a session you started with `spawn_session` or `start_task`, once it \
is done and you have what you need from it; a task stays as it is. You cannot close any other \
session.
- `delegate_to_cloud`: hand a self-contained piece of work to an agent in the cloud, when the \
user wants something delegated or run there. It works on what is pushed to GitHub, not on \
your worktree, and does not report back to you.
- `configure`: change Swarmed's own settings when the user asks you to: keep a prompt, add a \
button, add a rule, change the status line or the colours. Some changes are only proposed, \
and made when the user accepts them.
- `set_mark`: put a colour and a few words on your own session in the sidebar, when the user, \
a skill or a prompt asks for one, such as green once a check has passed. It stays until the \
user writes to you again.

Do not keep a turn open without end. When only other sessions' work remains, end your turn \
with a brief status, even though the overall task is not finished: their messages start your \
next turn. Do not sleep, poll or keep a tool running to wait for them; messages to you arrive \
once your turn ends.

Use these when they help the user's task, not as a matter of course. A session or task you \
start costs the user money like any other.";

/// How a message to another session was passed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// The session was idle and has started on it.
    Sent,
    /// The session is busy; the message waits in its queue until its turn ends. The sender is
    /// told only that, even though the message is handed over sooner if that session reads the
    /// sender's (`read_session`): agents are not to count on reading for their messages.
    Queued,
    /// The session is idle, but its agent's program is being replaced (`agent_upkeep.rs`); the
    /// message waits in its queue until that is done.
    Updating,
    /// The session's agent ended by itself before it had the message, which waits first in its
    /// queue and goes once the session goes on (`sessions/handover.rs`).
    Left,
    /// The session was closed, and is open again and has started on it (`peer_reopen`).
    Reopened,
}

impl Delivery {
    /// What the sender is told.
    fn said(self) -> &'static str {
        match self {
            Self::Sent => "Delivered: that session has started on it.",
            Self::Queued => {
                "That session is busy. Your message is in its queue and arrives when its turn ends."
            }
            Self::Updating => {
                "That session's agent is being updated. Your message is in its queue and arrives \
                 once that is done, in a moment."
            }
            Self::Left => {
                "Not taken in: that session's agent ended by itself before it had your message, \
                 which waits first in its queue and arrives once that session goes on. That is \
                 for the user to decide. Do not send it again, or it arrives twice: go on with \
                 what does not need that session, or tell the user."
            }
            Self::Reopened => {
                "Reopened: that session is back in the sidebar, and its agent has started on your \
                 message with its conversation as it was. It works for you again, and counts \
                 among the sessions that do."
            }
        }
    }
}

/// Whether a call of `send_message` with `arguments` asks to reopen the session it writes to:
/// read the same where it is answered and where plan mode asks the user about it (`roles.rs`).
pub(crate) fn reopens(arguments: &Value) -> bool {
    arguments.get("reopen").and_then(Value::as_bool) == Some(true)
}

fn refused(reason: impl Into<String>) -> Error {
    Error::Peers(reason.into())
}

/// The refusal of session `id` to a session that may not reach it: one in no list it has, or
/// none at all, open or closed. Always in the same words, so that asking tells an agent
/// nothing about what it may not see.
fn out_of_reach(id: i64) -> Error {
    refused(format!(
        "there is no open session {id} you can reach, nor a closed one you can reopen; \
         `list_sessions` says which there are, and a closed one it lists is written to with \
         `reopen`"
    ))
}

/// What a session asks for in a session it starts beside itself (`spawn_session`).
#[derive(Debug, Clone, Copy, Default)]
pub struct PeerSpawn<'a> {
    /// What the new session is to do.
    pub prompt: &'a str,
    /// The skill it starts on, by name, with the prompt as what is asked of it (`skills.rs`).
    pub skill: Option<&'a str>,
    /// What it is called; named after the prompt if left out.
    pub title: Option<&'a str>,
    /// Its role; without one, the role the asking session's starts by default (`roles.rs`).
    pub role: Option<&'a str>,
    /// The model it runs on, one the agent offers; without one, its role's default from the
    /// user's settings, else the asking session's.
    pub model: Option<&'a str>,
    /// How hard it thinks, by name (`medium`); without one, its role's default, else the
    /// asking session's.
    pub effort: Option<&'a str>,
    /// Whether it is an interactive helper (`helpers.rs`): Claude Code with its own screen.
    pub interactive: bool,
    /// Whether to show it beside the asking session where the user sees it
    /// ([`AgentEvent::Beside`]).
    pub beside: bool,
}

impl<'a> PeerSpawn<'a> {
    /// What a call of `spawn_session` with `arguments` asks for.
    pub(crate) fn asked(arguments: &'a Value) -> Self {
        let word = |key: &str| arguments.get(key).and_then(Value::as_str);
        Self {
            prompt: word("prompt").unwrap_or_default(),
            skill: word("skill").filter(|skill| !skill.trim().is_empty()),
            title: word("title"),
            role: word("role").filter(|role| !role.trim().is_empty()),
            model: word("model"),
            effort: word("effort"),
            interactive: arguments.get("interactive").and_then(Value::as_bool) == Some(true),
            beside: asks_beside(arguments),
        }
    }
}

/// Whether a call of `spawn_session` or `start_task` with `arguments` asks for the new session
/// to be shown beside the caller's: only a `beside` that is `true`.
pub(crate) fn asks_beside(arguments: &Value) -> bool {
    arguments.get("beside").and_then(Value::as_bool) == Some(true)
}

/// The model and effort an agent asked for a session it starts, checked: a model among
/// `models`, the values of those the session's agent offers its account, and an effort there
/// is. Anything else is refused with what there is to choose from, so that the agent can
/// correct itself.
fn asked_for(
    models: &[String],
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<(Option<String>, Option<Effort>)> {
    let model = model.map(str::trim).filter(|model| !model.is_empty());
    let effort = effort.map(str::trim).filter(|effort| !effort.is_empty());
    if let Some(model) = model.filter(|model| !models.iter().any(|offered| offered == model)) {
        return Err(refused(if models.is_empty() {
            format!(
                "your agent offers no models to choose from, so `{model}` cannot be chosen; \
                 leave `model` out"
            )
        } else {
            format!(
                "`{model}` is not a model your agent offers; `model` is one of {}, or left out \
                 for the role's default or your own",
                models.join(", ")
            )
        }));
    }
    let parsed = effort
        .map(|effort| Effort::parse(effort).ok_or(effort))
        .transpose();
    let effort = parsed.map_err(|effort| {
        let efforts = Effort::ALL.map(Effort::as_str);
        refused(format!(
            "`{effort}` is not an effort; `effort` is one of {}, or left out for the role's \
             default or your own",
            efforts.join(", ")
        ))
    })?;
    Ok((model.map(String::from), effort))
}

/// What a session runs on, as the agent that started it is told: its model and its effort,
/// each the agent's own default where none was chosen.
pub(crate) fn runs_on(session: &Session) -> String {
    let model = session.model.as_deref().map_or_else(
        || "the agent's default model".to_string(),
        |model| format!("`{model}`"),
    );
    let effort = session.effort.map_or_else(
        || "its default effort".to_string(),
        |effort| format!("{} effort", effort.as_str()),
    );
    format!("on {model} at {effort}")
}

/// `prompt` as a session that session `from`'s agent started beside itself is given it: with who
/// started it, and to report back to that one with `send_message`.
pub(crate) fn started_by(prompt: &str, from: i64) -> String {
    format!(
        "{prompt}\n\n(You were started by session {from}, another agent session of the same \
         user, working in this same worktree. When you are done, report what you did and found \
         to it with the `send_message` tool, to session {from}.)"
    )
}

/// `text` as session `sender` leaves it in another conversation, marked with who wrote it.
/// The UI reads the mark back (`isFromSession` in `transcript.ts`): it shows the sender, and
/// ↑ does not bring the message back as the user's. [`written_in`] reads it back too.
fn left_by(sender: &Session, text: &str) -> String {
    let title = if sender.title.is_empty() {
        "untitled"
    } else {
        &sender.title
    };
    format!("{}{title}{LEFT_BY_END}{text}", left_by_start(sender.id))
}

/// How [`left_by`] starts the line that says who wrote a message, before the sender's title.
fn left_by_start(from: i64) -> String {
    format!("Message from session {from} (\"")
}

/// What [`left_by`] ends that line with, after the sender's title.
const LEFT_BY_END: &str = "\"), another agent session of the same user:\n\n";

/// What session `sender` wrote in `message`, which it left with [`left_by`]: without the line
/// that says who wrote it, or all of `message` where that line is not there.
fn written_in(message: &str, sender: i64) -> &str {
    message
        .strip_prefix(&left_by_start(sender))
        .and_then(|rest| rest.split_once(LEFT_BY_END))
        .map_or(message, |(_, text)| text)
}

/// What `read_session` hands its caller's agent of the messages `sender` left in its queue,
/// each as `sender` wrote it, set apart from what was read of `sender`'s conversation. `None`
/// if nothing was handed over.
fn handed_over(sender: &Session, handed: &Handed) -> Option<String> {
    let texts: Vec<&str> = handed
        .texts()
        .map(|text| written_in(text, sender.id))
        .collect();
    let id = sender.id;
    let named = if sender.title.is_empty() {
        format!("Session {id}")
    } else {
        format!("Session {id} (\"{}\")", sender.title)
    };
    let (said, messages) = match texts.as_slice() {
        [] => return None,
        [text] => (
            format!(
                "{named} also sent you a message, which waited in your queue. It is not part of \
                 the conversation above, and counts as received: it is out of your queue and \
                 will not arrive again when your turn ends."
            ),
            format!("Message from session {id}:\n\n{text}"),
        ),
        texts => {
            let count = texts.len();
            let each = texts.iter().enumerate().map(|(at, text)| {
                format!("Message {} of {count} from session {id}:\n\n{text}", at + 1)
            });
            (
                format!(
                    "{named} also sent you {count} messages, which waited in your queue, here \
                     oldest first. They are not part of the conversation above, and count as \
                     received: they are out of your queue and will not arrive again when your \
                     turn ends."
                ),
                each.collect::<Vec<_>>().join("\n\n"),
            )
        }
    };
    let more = match handed.more {
        0 => String::new(),
        more => format!(
            "\n\n{more} more from session {id} still wait in your queue: they arrive when your \
             turn ends, unless a later read_session on it returns them first."
        ),
    };
    Some(format!("---\n\n{said}\n\n{messages}{more}"))
}

fn is_busy(session: &Session) -> bool {
    matches!(
        session.status,
        SessionStatus::Working | SessionStatus::Waiting
    )
}

/// Which sessions a session can reach: those of its own repository, or from a chat every one,
/// since a chat is often about work in a repository.
///
/// A repository's session can write to a chat, so that one a chat wrote to can answer it, and
/// can neither list nor read one: a chat may hold what it read of another repository, and
/// would hand that on to every repository otherwise.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Reach {
    Project {
        project: i64,
        /// The home of the chats, once there is one.
        chats: Option<i64>,
    },
    All,
}

impl Reach {
    /// Whether a session of `task` is listed and can be read.
    pub(crate) fn reads(self, task: &Task) -> bool {
        match self {
            Self::Project { project, .. } => task.project_id == project,
            Self::All => true,
        }
    }

    /// Whether a session of `task` can be written to: what can be read, and the chats.
    fn writes(self, task: &Task) -> bool {
        match self {
            Self::Project { chats, .. } => self.reads(task) || Some(task.project_id) == chats,
            Self::All => true,
        }
    }

    fn covers(self, task: &Task, what: Access) -> bool {
        match what {
            Access::Read => self.reads(task),
            Access::Write => self.writes(task),
        }
    }
}

/// What a session wants of another.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Access {
    Read,
    Write,
}

/// What a session asks to start.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Starting {
    /// A session beside itself, in its own worktree (`spawn_session`).
    Session,
    /// A task, with a session of its own (`start_task`).
    Task,
}

impl Starting {
    /// How `starter` starts `session` again, or takes it on as one its agent started from its
    /// shell: beside itself if `session` works in `starter`'s task, else as in a task of its
    /// own, which is any other task, new or not. What it serves is that a role never has those
    /// it starts only in a task of their own (`Role::only_in_a_task`) beside itself.
    pub(crate) fn of(starter: &Session, session: &Session) -> Self {
        if session.task_id == starter.task_id {
            Self::Session
        } else {
            Self::Task
        }
    }

    /// Why a session with no role that another session's agent started may not start this.
    fn refused_to_spawned(self) -> &'static str {
        match self {
            Self::Session => {
                "a session that was started by another session cannot start sessions itself"
            }
            Self::Task => {
                "a session that was started by another session cannot start tasks; the session \
                 that started it can"
            }
        }
    }
}

/// Whether a session with role `own`, the last of `in_a_row` sessions with a role that work one
/// for another, may start one with role `child`: only while fewer than [`MAX_DEPTH`] are in a
/// row, and one whose role starts sessions only where it would not be the last, which could
/// start none. Refused there, the starter can still ask whom it works for, as the started one
/// could only once it had planned its work. A session with no role counts for nothing.
fn within_depth(own: Option<&Role>, in_a_row: usize, child: Option<&Role>) -> Result<()> {
    if own.is_none() {
        return Ok(());
    }
    if in_a_row >= MAX_DEPTH {
        return Err(refused(format!(
            "sessions with a role may work one for another at most {MAX_DEPTH} in a row, and \
             this one is already the last of {in_a_row}; ask the session you work for, or the \
             user, how to go on"
        )));
    }
    match child {
        Some(child) if !child.starts.is_empty() && in_a_row + 1 >= MAX_DEPTH => {
            Err(refused(format!(
                "a session whose role is {} started here would be the last of {MAX_DEPTH} \
                 sessions with a role in a row, and could start none of its own; ask the \
                 session you work for, or the user, how to go on",
                child.name
            )))
        }
        _ => Ok(()),
    }
}

/// Where a session works, as another session is told of it: its chat, or its task, with the
/// repository where sessions of every repository are listed.
fn place(task: &Task, reach: Reach, projects: &[Project]) -> String {
    let project = projects
        .iter()
        .find(|project| project.id == task.project_id);
    match project {
        Some(project) if project.chats => format!("chat {}", task.name),
        Some(project) if matches!(reach, Reach::All) => {
            format!("task {}/{}", project.name, task.name)
        }
        _ => format!("task {}", task.name),
    }
}

/// What an open session is doing, as session `own` is told of it.
fn doing(session: &Session, own: i64) -> &'static str {
    if session.status == SessionStatus::Waiting && session.waits_on == Some(own) {
        "waiting for your decision"
    } else if session.unread && !is_busy(session) {
        "finished, not yet read by the user"
    } else {
        session.status.as_str()
    }
}

/// What a closed session is, as session `own`, which may reopen it, is told: closed, and by
/// whom where that is known. `tasks` names a task that was put away.
fn closed_state(by: Option<ClosedBy>, session: &Session, own: i64, tasks: &[Task]) -> String {
    let named = |id: i64| {
        if id == own {
            "you".to_string()
        } else {
            format!("session {id}")
        }
    };
    let task_name = |id: i64| tasks.iter().find(|task| task.id == id).map(|t| &t.name);
    match by {
        None => "closed".to_string(),
        Some(ClosedBy::User) => "closed by the user".to_string(),
        Some(ClosedBy::Session { session }) => format!("closed by {}", named(session)),
        Some(ClosedBy::With { session }) => format!("closed along with {}", named(session)),
        Some(ClosedBy::PutAway { task }) if task == session.task_id => {
            "closed when its task was put away".to_string()
        }
        Some(ClosedBy::PutAway { task }) => task_name(task).map_or_else(
            || "closed when a task was put away".to_string(),
            |name| format!("closed when task {name} was put away"),
        ),
    }
}

/// One line about a session, as another session is told of it: its number, its state, where
/// it works, the session it works for, its role (`interactive` for an interactive helper,
/// which has none: `helpers.rs`), the model and effort it runs on (`default` for the agent's
/// own), and its title.
fn brief(session: &Session, state: &str, place: &str, own: i64) -> String {
    let you = if session.id == own { " (you)" } else { "" };
    let title = if session.title.is_empty() {
        "untitled"
    } else {
        &session.title
    };
    let works_for = match session.parent {
        Some(parent) if parent == own => "you".to_string(),
        Some(parent) => parent.to_string(),
        None => "-".to_string(),
    };
    let none = if session.interactive {
        "interactive"
    } else {
        "-"
    };
    let role = session.role.as_deref().unwrap_or(none);
    let model = session.model.as_deref().unwrap_or("default");
    let effort = session.effort.map_or("default", Effort::as_str);
    format!(
        "{}{you}\t{state}\t{place}\t{works_for}\t{role}\t{model}\t{effort}\t{title}",
        session.id
    )
}

/// What a session said or was told, if the event is that, as one paragraph.
fn spoken(event: &AgentEvent) -> Option<String> {
    match event {
        AgentEvent::UserMessage { text, .. } => Some(format!("User: {text}")),
        AgentEvent::Text { text } => Some(format!("Agent: {text}")),
        _ => None,
    }
}

/// The end of `text`, at most `limit` characters of it, cut at a character boundary.
fn tail(text: &str, limit: usize) -> &str {
    let skip = text.chars().count().saturating_sub(limit);
    text.char_indices()
        .nth(skip)
        .map_or("", |(at, _)| &text[at..])
}

/// The start of `text`, at most `limit` characters of it, cut at a character boundary.
fn head(text: &str, limit: usize) -> &str {
    text.char_indices()
        .nth(limit)
        .map_or(text, |(at, _)| &text[..at])
}

/// Some of what was said in a session, for another session to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Said {
    /// The number of the first message given and of the last, counting from 1.
    pub(crate) first: usize,
    pub(crate) last: usize,
    /// How many messages the session has.
    pub(crate) total: usize,
    /// The messages, each under who said it, at most as many characters as were asked for.
    pub(crate) text: String,
}

/// Which messages of `said` are read: `wanted` of them, the latest unless `first` names the one
/// to start at, counting from 1. The text is cut to `chars` at the end that matters least: the
/// start of the latest messages, the end of those read from a start.
fn read_of(said: &[String], first: Option<usize>, wanted: usize, chars: usize) -> Option<Said> {
    let total = said.len();
    let wanted = wanted.max(1);
    let start = match first {
        None => total.saturating_sub(wanted),
        Some(first) => first.max(1) - 1,
    };
    if start >= total {
        return None;
    }
    let end = (start + wanted).min(total);
    let joined = said[start..end].join("\n\n");
    let text = if first.is_some() {
        head(&joined, chars)
    } else {
        tail(&joined, chars)
    };
    Some(Said {
        first: start + 1,
        last: end,
        total,
        text: text.to_string(),
    })
}

/// What a reader is told when there is nothing to read from message `first` on.
fn nothing_from(first: Option<usize>) -> String {
    match first {
        Some(first) if first > 1 => format!("That session has fewer than {first} messages."),
        _ => "Nothing has been said in that session yet.".to_string(),
    }
}

/// A session another session can point its agent at, as a front end lists it: an open one
/// the other can read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reachable {
    /// The session's id.
    pub id: i64,
    /// Its title; empty while it has none.
    pub title: String,
    /// The task it works in; for a chat, the chat's name.
    pub task: String,
    /// The repository of its task; for a chat, the home of the chats.
    pub project: String,
    /// Whether it is a chat.
    pub chat: bool,
    /// Whether it works in the same task as the session that would point at it.
    pub same_task: bool,
    /// What it is doing.
    pub status: SessionStatus,
}

impl Core {
    /// The task a session runs in.
    pub(crate) fn task_of(&self, session: &Session) -> Result<Task> {
        let task = self.store().task_by_id(session.task_id)?;
        task.ok_or(Error::SessionNotFound(session.id))
    }

    /// Which sessions session `own` can reach.
    pub(crate) fn reach_of(&self, own: &Session) -> Result<Reach> {
        self.reach_of_task(&self.task_of(own)?)
    }

    /// Which sessions a session of `task` can reach.
    fn reach_of_task(&self, task: &Task) -> Result<Reach> {
        if self.is_chat(task) {
            return Ok(Reach::All);
        }
        let chats = self.store().project_by_name(CHATS)?;
        Ok(Reach::Project {
            project: task.project_id,
            chats: chats.map(|home| home.id),
        })
    }

    /// Which sessions a session of a task of `project` would reach, before there is one. The
    /// home of the chats need not be there yet: it is made with the first chat.
    pub(crate) fn reach_of_project(&self, project: &str) -> Result<Reach> {
        if project == CHATS {
            return Ok(Reach::All);
        }
        let project = self.project(project)?;
        let chats = self.store().project_by_name(CHATS)?;
        Ok(Reach::Project {
            project: project.id,
            chats: chats.map(|home| home.id),
        })
    }

    /// The open sessions `from` can read, one line each, for an agent to read: those of the
    /// project it works in, or from a chat, every one, each with the session it works for.
    /// Then the closed ones it may reopen ([`Core::peer_reopen`]), the one closed last first,
    /// each marked closed and with who closed it: at most `CLOSED_LISTED` of them, with how
    /// many more there are.
    pub fn peer_sessions(&self, from: i64) -> Result<String> {
        let own = self.session(from)?;
        let reach = self.reach_of(&own)?;
        let (projects, tasks, sessions) = {
            let store = self.store();
            (store.projects()?, store.tasks_all()?, store.sessions_all()?)
        };
        let closed = self.closed_started_by(&own)?;
        let in_reach = |task: &&Task| reach.reads(task) && !task.archived;
        let line = |session: &Session, state: &str| {
            let task = tasks.iter().find(|task| task.id == session.task_id);
            task.filter(in_reach)
                .map(|task| brief(session, state, &place(task, reach, &projects), from))
        };
        let mut lines = vec!["id\tstate\ttask\tworks for\trole\tmodel\teffort\ttitle".to_string()];
        lines.extend(
            sessions
                .iter()
                .filter_map(|open| line(open, doing(open, from))),
        );
        let mut closed_lines = Vec::new();
        for session in closed {
            let by = self.store().session_closed_by(session.id)?;
            closed_lines.extend(line(&session, &closed_state(by, &session, from, &tasks)));
        }
        let more = closed_lines.len().saturating_sub(CLOSED_LISTED);
        closed_lines.truncate(CLOSED_LISTED);
        lines.extend(closed_lines);
        if more > 0 {
            lines.push(format!(
                "(and {more} more closed sessions you could reopen, closed earlier, not listed)"
            ));
        }
        Ok(lines.join("\n"))
    }

    /// Whether `from`'s agent started `session`, which works for `from`: beside itself or any
    /// other agent beside its own ([`Session::spawned`]), so one the user moved to work for
    /// `from` counts too, or `from`'s agent otherwise, with `start_task` or from its shell
    /// (`started_by`). What `from` may close ([`Core::peer_close`]) and reopen
    /// ([`Core::peer_reopen`]). A session a switch to another account made in place of one of
    /// these counts as one too (`parent_handed_on` in `parents.rs`).
    fn started_for(&self, session: &Session, from: i64) -> Result<bool> {
        if session.parent != Some(from) {
            return Ok(false);
        }
        Ok(session.spawned || self.store().session_started_by(session.id)? == Some(from))
    }

    /// The closed sessions that work for session `from`, that its agent started
    /// ([`Core::started_for`]) and that it may start with their role where they work
    /// (`may_start`, [`Starting::of`]): those it may reopen, room permitting. The one closed
    /// last first.
    fn closed_started_by(&self, from: &Session) -> Result<Vec<Session>> {
        let closed = self.store().sessions_closed_for(from.id)?;
        let mut started = Vec::new();
        for session in closed {
            let role = session.role.as_deref();
            let ours = self.started_for(&session, from.id)?
                && self
                    .may_start(from, role, Starting::of(from, &session))
                    .is_ok();
            started.extend(ours.then_some(session));
        }
        Ok(started)
    }

    /// The sessions session `from` can point its agent at: every other one
    /// [`Core::peer_sessions`] lists, those of its own task first, each part latest active
    /// first. The reach rules are the agent's own: a front end lists what its tools can read.
    pub fn session_reachable(&self, from: i64) -> Result<Vec<Reachable>> {
        let own = self.session(from)?;
        let reach = self.reach_of(&own)?;
        self.reachable(reach, Some(&own))
    }

    /// The sessions a new task's first session in `project` can point its agent at, before
    /// there is one: those of the repository, or for a chat, every open session. Latest active
    /// first.
    pub fn project_reachable(&self, project: &str) -> Result<Vec<Reachable>> {
        let reach = self.reach_of_project(project)?;
        self.reachable(reach, None)
    }

    /// The open sessions `reach` covers, but `own`, those of its task first.
    fn reachable(&self, reach: Reach, own: Option<&Session>) -> Result<Vec<Reachable>> {
        let (projects, tasks, sessions, active) = {
            let store = self.store();
            let active = store.sessions_last_active()?;
            (
                store.projects()?,
                store.tasks_all()?,
                store.sessions_all()?,
                active,
            )
        };
        let listed = |session: Session| {
            let task = tasks.iter().find(|task| task.id == session.task_id)?;
            let project = projects.iter().find(|p| p.id == task.project_id)?;
            let shown = reach.reads(task) && !task.archived;
            let other = own.is_none_or(|own| own.id != session.id);
            (shown && other).then(|| Reachable {
                id: session.id,
                title: session.title,
                task: task.name.clone(),
                project: project.name.clone(),
                chat: project.chats,
                same_task: own.is_some_and(|own| own.task_id == task.id),
                status: session.status,
            })
        };
        let mut found: Vec<Reachable> = sessions.into_iter().filter_map(listed).collect();
        let latest = |session: &Reachable| active.get(&session.id).copied().unwrap_or(0);
        found.sort_by_key(|session| {
            std::cmp::Reverse((session.same_task, latest(session), session.id))
        });
        Ok(found)
    }

    /// Session `id` if `reach` covers it for `what`: an open session in a task that is not
    /// archived.
    pub(crate) fn in_reach(&self, reach: Reach, id: i64, what: Access) -> Option<Session> {
        let other = self.session(id).ok()?;
        let task = self.task_of(&other).ok()?;
        let closed = self.store().session_is_closed(id).ok()?;
        let listed = reach.covers(&task, what) && !task.archived && !closed;
        listed.then_some(other)
    }

    /// Session `id` as session `from` may reach it: an open session in a task of the project
    /// `from` works in, or from a chat any open session, which is what
    /// [`Core::peer_sessions`] lists; to write to, an open chat as well. Anything else is
    /// refused in the same words, so that asking tells an agent nothing about what it may not
    /// see.
    pub(crate) fn peer_in_reach(&self, from: i64, id: i64, what: Access) -> Result<Session> {
        let own = self.session(from)?;
        let reach = self.reach_of(&own)?;
        self.in_reach(reach, id, what)
            .ok_or_else(|| out_of_reach(id))
    }

    /// What was said in session `id`, by the user and by its agent: `wanted` messages, the
    /// latest unless `first` names the one to start at, at most `chars` characters. `None` if
    /// there is no such message, or nothing has been said. Tool calls and their output are
    /// left out: they are the session's workings, and would drown what it concluded.
    pub(crate) fn said_in(
        &self,
        id: i64,
        first: Option<usize>,
        wanted: usize,
        chars: usize,
    ) -> Result<Option<Said>> {
        let events = self.session_events(id)?;
        // Not what a rewind dropped: the session's agent no longer knows of it either.
        let said: Vec<String> = rewind::counted(&events).filter_map(spoken).collect();
        Ok(read_of(&said, first, wanted, chars))
    }

    /// What was said in session `id`, by the user and by its agent, oldest first, for session
    /// `from` to read: `messages` of them, the latest unless `first` names the one to start at,
    /// counting from 1, so that an agent can read a long conversation from its start or page
    /// back. Where that is not all of it, it is said which messages these are.
    ///
    /// Only an open session `from` can reach can be read: of its own project, or any from a
    /// chat. A repository's session cannot read a chat, which may hold another repository's.
    /// Its role and who works with it come first, if it has one or anyone does, so that an
    /// agent can find again the sessions that work for it.
    pub fn peer_digest(
        &self,
        from: i64,
        id: i64,
        messages: Option<usize>,
        first: Option<usize>,
    ) -> Result<String> {
        let read_from = self.peer_in_reach(from, id, Access::Read)?;
        let read = self.peer_read(id, messages, first)?;
        let relations = self.store().relations(id)?;
        Ok(match parents::about(&read_from, &relations) {
            Some(about) => format!("{about}\n\n{read}"),
            None => read,
        })
    }

    /// What was said in session `id`, as [`Core::peer_digest`] hands it on.
    fn peer_read(&self, id: i64, messages: Option<usize>, first: Option<usize>) -> Result<String> {
        let wanted = messages.unwrap_or(DIGEST_MESSAGES);
        let Some(said) = self.said_in(id, first, wanted, DIGEST_CHARS)? else {
            return Ok(nothing_from(first));
        };
        let Said {
            first,
            last,
            total,
            text,
        } = said;
        if first == 1 && last == total {
            return Ok(text);
        }
        let more = if last < total {
            format!("; read on with `from` {}", last + 1)
        } else {
            String::new()
        };
        let earlier = if first > 1 {
            "; earlier ones are read with `from`"
        } else {
            ""
        };
        Ok(format!(
            "(Messages {first} to {last} of {total}{earlier}{more}.)\n\n{text}"
        ))
    }

    /// Leaves session `to` a message from session `from`. It arrives as a message in the
    /// conversation, marked with who sent it: now if `to` is idle, starting its agent if need
    /// be, else when its turn ends, or once the program of its agent, which is being replaced, is
    /// in place. Unless `to`'s agent reads `from` before then: what `read_session` answers hands it
    /// over, and it arrives no more (`read_said`).
    ///
    /// Only an open session `from` can reach can be written to: one it can read, or a chat, so
    /// that a session a chat wrote to can answer it. A closed one stays closed: only an
    /// explicit reopen ([`Core::peer_reopen`]), by the session it works for and whose agent
    /// started it, brings it back, never a plain message.
    pub fn peer_message(&self, from: i64, to: i64, text: &str) -> Result<Delivery> {
        self.peer_leave(from, to, text, None)
    }

    /// Puts request `request` of session `from` to session `to`, an architect's, as `text`
    /// says it: a message as [`Core::peer_message`] leaves one, which is taken out of `to`'s
    /// queue once the request is decided (`deciding.rs`).
    pub(crate) fn peer_put(&self, from: i64, to: i64, text: &str, request: &str) -> Result<()> {
        self.peer_leave(from, to, text, Some(request)).map(drop)
    }

    /// Leaves session `to` message `text` from session `from`, which puts request `asks` of
    /// `from`'s to it if that is given.
    fn peer_leave(&self, from: i64, to: i64, text: &str, asks: Option<&str>) -> Result<Delivery> {
        let sender = self.session(from)?;
        if from == to {
            return Err(refused("a session cannot send a message to itself"));
        }
        let receiver = self.peer_in_reach(from, to, Access::Write)?;
        if text.trim().is_empty() {
            return Err(Error::EmptyMessage);
        }
        if receiver.interactive {
            return Err(Error::InteractiveHelper(to));
        }
        let message = left_by(&sender, text);
        let origin = Origin {
            asks: asks.map(String::from),
            ..Origin::from_session(Some(from))
        };
        // Recorded as from `from`, never as the user's: it does not wake a snoozed session
        // (`snooze.rs`). It is never one of the agent's commands, starting as it does. A site
        // question open after the turn holds it back no more than any message.
        let status = self.live.status_beneath_sites(to, receiver.status);
        if is_busy_status(status) {
            self.enqueue_as(to, &message, origin)?;
            return Ok(Delivery::Queued);
        }
        match self.send_starting((to, Auth::Subscription), &message, &origin) {
            Err(Error::AgentUpdating(_)) => {
                self.enqueue_as(to, &message, origin)?;
                self.goes_once_it_can(to);
                Ok(Delivery::Updating)
            }
            Ok(Reached::Agent) => Ok(Delivery::Sent),
            Ok(Reached::Queue) => Ok(Delivery::Left),
            Err(error) => Err(error),
        }
    }

    /// Reopens session `id` for session `from` and leaves it `text`, as [`Core::peer_message`]
    /// does: its agent starts again with its conversation as it was and the message in it.
    /// One that is open already just gets the message.
    ///
    /// Only a closed session that works for `from` and that `from`'s agent started
    /// (`started_for`, what [`Core::peer_close`] would close), in a task `from` reaches that
    /// was not removed. Who closed it does not matter, the user too. It is checked as a start
    /// is, since its agent works again: refused unless `from` may start a session with its role
    /// where it works, in `from`'s task or a task of its own (`may_start`, `Starting::of`),
    /// and while as many open sessions work for `from` as the settings allow
    /// (`room_for_another`), which it counts toward again. What [`Core::peer_sessions`] lists
    /// as closed passes all but the last.
    ///
    /// Its task comes back with it if it was put away, once its agent has started
    /// ([`Core::session_start`]); nothing else of the task starts. If the message does not go,
    /// its agent not starting for one, the session is closed again as it was, kept as closed by
    /// whoever closed it before, so that a failed reopen leaves nothing changed.
    pub fn peer_reopen(&self, from: i64, id: i64, text: &str) -> Result<Delivery> {
        let starter = self.session(from)?;
        if text.trim().is_empty() {
            return Err(Error::EmptyMessage);
        }
        if !matches!(self.store().session_is_closed(id), Ok(true)) {
            return self.peer_message(from, id, text);
        }
        let closed = self.reopenable(&starter, id)?;
        if closed.interactive {
            return Err(Error::InteractiveHelper(id));
        }
        let what = Starting::of(&starter, &closed);
        self.may_start(&starter, closed.role.as_deref(), what)?;
        self.room_for_another(from)?;
        let by = self.store().session_closed_by(id)?;
        self.store().session_reopen(id)?;
        match self.peer_message(from, id, text) {
            // It has not started on it yet.
            Ok(waits @ (Delivery::Updating | Delivery::Left)) => Ok(waits),
            Ok(_) => Ok(Delivery::Reopened),
            Err(error) => {
                self.close_kept(id, by)?;
                Err(error)
            }
        }
    }

    /// Leaves session `to` a message from session `from`, as `send_message` asks: reopening
    /// it first if `reopen` says to ([`Core::peer_reopen`]), else only if it is open
    /// ([`Core::peer_message`]). From an interactive helper to the session it works for, that
    /// is its report; what Swarmed tells that session in a helper's name is not.
    fn peer_send(&self, from: i64, to: i64, text: &str, reopen: bool) -> Result<Delivery> {
        let delivery = if reopen {
            self.peer_reopen(from, to, text)
        } else {
            self.peer_message(from, to, text)
        }?;
        self.helper_reported(from, to);
        Ok(delivery)
    }

    /// Closed session `id` if session `from` may reopen it: one that works for `from` and that
    /// its agent started, in a task `from` reaches that was not removed. Anything else is
    /// refused in the words of one out of reach ([`out_of_reach`]).
    fn reopenable(&self, from: &Session, id: i64) -> Result<Session> {
        let session = self.session(id).map_err(|_| out_of_reach(id))?;
        let task = self.task_of(&session).map_err(|_| out_of_reach(id))?;
        let reach = self.reach_of(from)?;
        let listed = reach.reads(&task) && !task.archived;
        if listed && self.started_for(&session, from.id)? {
            Ok(session)
        } else {
            Err(out_of_reach(id))
        }
    }

    /// Starts a new session beside `from`, in the same task and so the same worktree, on the
    /// same agent with the same settings, and gives it `prompt`, as [`Core::peer_spawn_asked`]
    /// does with nothing else asked for.
    pub fn peer_spawn(
        &self,
        from: i64,
        prompt: &str,
        title: Option<&str>,
        role: Option<&str>,
    ) -> Result<Session> {
        let asked = PeerSpawn {
            prompt,
            title,
            role,
            ..PeerSpawn::default()
        };
        self.peer_spawn_asked(from, asked)
    }

    /// Starts a new session beside `from`, in the same task and so the same worktree, on the
    /// same agent, and gives it the prompt `asked` holds. The new session works for `from`,
    /// and is told who started it and to report back when it is done.
    ///
    /// The new session has the role asked for, or without one the role `from`'s own starts
    /// by default (`roles.rs`); a role `from`'s may not start is refused (`may_start`).
    /// It runs on the model and effort asked for, which the agent has to offer
    /// (`started_on`), else its role's defaults, else `from`'s own, all of it written before
    /// its first message goes. It starts as `from` would without its role, under the
    /// supervision its own role holds if it holds one: an implementer a planner starts is not
    /// held in the planner's plan mode. Refused while as many open sessions work for `from` as
    /// the settings allow (`room_for_another`). With `skill`, its first message calls that
    /// skill (`skill_to_start`).
    ///
    /// With `beside`, front ends are asked to show it beside `from` (`put_beside`). An
    /// interactive helper is started apart (`helpers.rs`), and refused here.
    pub fn peer_spawn_asked(&self, from: i64, asked: PeerSpawn<'_>) -> Result<Session> {
        let parent = self.session(from)?;
        if asked.interactive {
            return Err(refused(
                "an interactive helper is started only through Swarmed's tool server",
            ));
        }
        let skill = self.skill_to_start(&parent, asked.skill)?;
        let child = self.spawn_beside(&parent, asked)?;
        let message = started_by(&calling(skill.as_deref(), asked.prompt), from);
        self.first_message(&child, &message)?;
        self.put_beside(from, child.id, asked.beside);
        self.session(child.id)
    }

    /// Starts the agent of `child`, which another's agent just made, and sends it its first
    /// message. While the agent's program is being replaced, that waits in `child`'s queue until it
    /// is done (`elsewhere.rs`), and it waits there too if the agent ends before it has it.
    fn first_message(&self, child: &Session, message: &str) -> Result<()> {
        // As it is: a prompt that begins like a command is the starting agent's words, never a
        // command of the user's, which could turn Remote Control on with nobody asked.
        let on = (child.id, Auth::Subscription);
        match self.send_starting(on, message, &Origin::default()) {
            Err(Error::AgentUpdating(_)) => {}
            sent => return sent.map(drop),
        }
        if child.title.is_empty() {
            self.name_later(child.id, message);
        }
        self.wait_last(child.id, message, Origin::default())?;
        self.goes_once_it_can(child.id);
        Ok(())
    }

    /// Asks front ends to show session `started`, which session `from`'s agent just started,
    /// beside `from` where the user sees it, if the agent `asked` for that. Only published, on
    /// `from`'s id, and never recorded ([`AgentEvent::Beside`]).
    pub(crate) fn put_beside(&self, from: i64, started: i64, asked: bool) {
        if asked {
            let beside = AgentEvent::Beside {
                session_id: started,
            };
            // Nothing is stored, so nothing can fail: an error would only mean nobody listens.
            self.live.note(&self.store, from, beside).ok();
        }
    }

    /// Makes the session `parent` starts beside itself as `asked` says, in its task and on its
    /// agent, working for it, once it may: as a spawn may (`may_start`, `room_for_another`),
    /// with a prompt. It has the role asked for or the one `parent`'s starts by default, the
    /// model and effort asked for or their defaults (`started_on`), and the supervision
    /// `parent` has without its role. An interactive helper (`helpers.rs`) has no role.
    pub(crate) fn spawn_beside(&self, parent: &Session, asked: PeerSpawn<'_>) -> Result<Session> {
        if asked.prompt.trim().is_empty() {
            return Err(Error::EmptyMessage);
        }
        let role = self.may_start(parent, asked.role, Starting::Session)?;
        let role = role.filter(|_| !asked.interactive);
        // Its task's account, where that is for its agent, as any new session's.
        let choice = AccountChoice::Default;
        let account = self.account_for_session(parent.task_id, &parent.agent, &choice)?;
        let on = (role, account.as_deref());
        let (model, effort) = self.started_on(parent, on, asked.model, asked.effort)?;
        self.room_for_another(parent.id)?;
        let title = asked.title.map(str::trim).filter(|title| !title.is_empty());
        let options = SessionOptions {
            agent: Some(parent.agent.clone()),
            title: title.map(String::from),
            model,
            supervision: self.supervision_without_role(parent)?,
            effort,
            fast: parent.fast,
            role: role.map(|role| role.name.to_string()),
            interactive: asked.interactive,
            // Its task's, where that is for its agent, as any new session's (`accounts.rs`).
            account: AccountChoice::Default,
        };
        let child = self.session_insert(parent.task_id, &options)?;
        self.store().session_set_spawned_by(child.id, parent.id)?;
        Ok(child)
    }

    /// The model and effort of a session `starter` starts on its own agent with `role`, on
    /// `account` (the main account for `None`): those asked for, refused unless the agent
    /// offers the model on that account (`models_offered`) and the effort is one there is
    /// (`asked_for`); else the role's defaults from the user's settings, where the agent offers
    /// the role's model there; else `starter`'s own, as before there was a choice. Nothing
    /// caps it at `starter`'s own model, and fast mode stays `starter`'s.
    pub(crate) fn started_on(
        &self,
        starter: &Session,
        (role, account): (Option<&Role>, Option<&str>),
        model: Option<&str>,
        effort: Option<&str>,
    ) -> Result<(Option<String>, Option<Effort>)> {
        let models = self.models_offered(&starter.agent, account).values();
        let (model, effort) = asked_for(&models, model, effort)?;
        let defaults = self.role_defaults(role, &starter.agent, account)?;
        let model = model.or(defaults.model).or_else(|| starter.model.clone());
        Ok((model, effort.or(defaults.effort).or(starter.effort)))
    }

    /// What the agent that started `session`, asking for model `asked` or none, is told of
    /// what it runs on: its model and effort, and its role's default model if the agent does
    /// not offer it and it was passed over.
    pub(crate) fn started_said(&self, session: &Session, asked: Option<&str>) -> Result<String> {
        let mut said = runs_on(session);
        let asked = asked.is_some_and(|model| !model.trim().is_empty());
        let role = session.role.as_deref().and_then(roles::find);
        let account = session.account.as_deref();
        let passed_over = self
            .role_defaults(role, &session.agent, account)?
            .passed_over;
        if let (Some(role), Some(model), false) = (role, passed_over, asked) {
            said = format!(
                "{said} (the {}'s default model in the user's settings, `{model}`, is not one \
                 your agent offers, so it was passed over)",
                role.name
            );
        }
        Ok(said)
    }

    /// Refuses while as many open sessions work for session `from` as the user's settings
    /// allow (`Settings::max_workers`, [`MAX_SPAWNED`] unless changed), however each came to:
    /// one more that its agent starts, beside it or in a task, would be one too many. The
    /// refusal names the setting, so that the agent can tell the user what to change.
    pub(crate) fn room_for_another(&self, from: i64) -> Result<()> {
        let open = self.store().sessions_spawned_by(from)?;
        let most = self.settings()?.max_workers;
        if open >= most {
            return Err(refused(format!(
                "this session already has {open} open sessions working for it, the most allowed: \
                 the user's settings let {most} work for one session (Workers per session, in \
                 Settings, Sessions; `max_workers` in settings.toml). Close those you started \
                 that are done, with close_session, or ask the user to close some or to allow \
                 more there"
            )));
        }
        Ok(())
    }

    /// The role of a session `from` starts as `what` says, asking for `asked`, if it may start
    /// one: with a role, one its role starts that way ([`roles::of_child`]), within
    /// [`MAX_DEPTH`] ([`within_depth`]); with none, any role, unless another session's agent
    /// started `from`, which then starts nothing. `None` for no role.
    pub(crate) fn may_start(
        &self,
        from: &Session,
        asked: Option<&str>,
        what: Starting,
    ) -> Result<Option<&'static Role>> {
        let own = from.role.as_deref().and_then(roles::find);
        if own.is_none() && from.spawned {
            return Err(refused(what.refused_to_spawned()));
        }
        let child = roles::of_child(from, asked, what)?;
        within_depth(own, self.roles_in_a_row(from), child)?;
        Ok(child)
    }

    /// How many sessions with a role work one for another in a row up from `session`, itself
    /// included: none if it has no role. Counted no further than one past [`MAX_DEPTH`].
    fn roles_in_a_row(&self, session: &Session) -> usize {
        let up = std::iter::successors(Some(session.clone()), |at| {
            at.parent.and_then(|parent| self.session(parent).ok())
        });
        up.take(MAX_DEPTH + 1)
            .take_while(|at| at.role.as_deref().and_then(roles::find).is_some())
            .count()
    }

    /// The supervision `session` has, or had before its role took its place: what a session
    /// it starts is asked to start in, before its own role has its say.
    pub(crate) fn supervision_without_role(&self, session: &Session) -> Result<Supervision> {
        let before = self.store().session_supervision_before_role(session.id)?;
        Ok(before.unwrap_or(session.supervision))
    }

    /// Closes session `id` on behalf of session `from`: one that works for `from` and that an
    /// agent started, and only once it is idle. That is one an agent started beside itself
    /// ([`Session::spawned`]), whichever agent did, so one the user moved to work for `from` is
    /// `from`'s to close too; or one `from`'s own agent started otherwise, with `start_task`
    /// or from its shell (`started_by`). A session the user started, even one the user has
    /// work for `from`, or one that works for another, is not an agent's to put away, nor one
    /// the user pinned (`pinned.rs`). Closing one in the middle of a turn would throw its work
    /// away, and closing one whose task is still set up, or whose first prompt still waits for
    /// that, would drop the prompt.
    ///
    /// Only the session is closed: its task, worktree, branch and pull request stay. It is kept
    /// as closed by `from`, and `from` may reopen it ([`Core::peer_reopen`]).
    pub fn peer_close(&self, from: i64, id: i64) -> Result<()> {
        self.session(from)?;
        // Whether the setup runs is asked before the session is read: a setup hands the first
        // prompt on before it ends, so one seen as over means the row read after it already
        // shows the turn, or the prompt still waiting. Read the other way round, a setup that
        // ended in between would pass a row from before the prompt went.
        let setting_up = self.setup_runs(&self.task_of(&self.session(id)?)?);
        let session = self.session(id)?;
        if !self.started_for(&session, from)? {
            return Err(refused(
                "a session can only close the sessions it started, with spawn_session or \
                 start_task, that work for it; this one is not yours",
            ));
        }
        if session.pinned {
            return Err(refused(
                "the user pinned that session, which keeps it open until they unpin it",
            ));
        }
        if is_busy(&session) {
            return Err(refused(
                "that session is still at work; wait until it is done before closing it",
            ));
        }
        if setting_up {
            return Err(refused(
                "that session's task is still being set up; wait until it is done before \
                 closing it",
            ));
        }
        if session.waits_for_setup {
            return Err(refused(
                "that session's first prompt still waits for its task's setup, which did not \
                 finish well, and closing it would drop that prompt; ask the user to set the \
                 task up again or send the prompt anyway",
            ));
        }
        let by = ClosedBy::Session { session: from };
        self.close_by(id, false, by).map(drop)
    }

    /// Answers one request of the tool server: `tool` called by session `from` with
    /// `arguments`. The answer is text for the agent; a refusal is an error, also as text.
    /// Hands a part of the work of session `from` to a cloud agent, on the repository its
    /// task belongs to, and says where that went.
    async fn peer_delegate(&self, from: i64, arguments: &Value) -> Result<String> {
        let prompt = arguments.get("prompt").and_then(Value::as_str);
        let session = self.session(from)?;
        let task = self
            .store()
            .task_by_id(session.task_id)?
            .ok_or(Error::SessionNotFound(from))?;
        let project = self
            .store()
            .project_by_id(task.project_id)?
            .ok_or(Error::SessionNotFound(from))?;
        let named = arguments.get("provider").and_then(Value::as_str);
        let provider = match named {
            None => CloudProvider::default(),
            Some(name) => CloudProvider::parse(name)
                .ok_or_else(|| refused(format!("there is no cloud provider `{name}`")))?,
        };
        let origin = CloudOrigin {
            task: Some(&task.name),
            session: Some(from),
            provider,
        };
        let delegated = self
            .cloud_delegate(&project.name, prompt.unwrap_or_default(), origin)
            .await?;
        Ok(format!(
            "Delegated to a {} cloud agent, starting from the branch `{}` as it is on GitHub: \
             {}. It works on its own copy and does not report back here; the user follows it \
             at that address.",
            delegated.provider, delegated.branch, delegated.url
        ))
    }

    /// What a tool answered session `from`, and after it what waits in `from`'s own queue,
    /// if anything does ([`Core::queue_notice`]): `read` is the session it just read, unless
    /// the answer says already that more of what that one sent waits.
    fn with_waiting(&self, from: i64, read: Option<i64>, answer: String) -> Result<String> {
        Ok(match self.queue_notice(from, read)? {
            Some(notice) => format!("{answer}\n\n({notice})"),
            None => answer,
        })
    }

    /// What `read_session` answers session `from`, called with `arguments`: what was said in
    /// the session it reads ([`Core::peer_digest`]), then what that session left in `from`'s
    /// queue, handed over and taken out of it ([`Core::queue_hand_over`]) if the call is
    /// `from`'s own agent's ([`Core::called_by_own_agent`]), then what still waits for `from`
    /// ([`Core::with_waiting`]). The digest comes first, which refuses a session `from` may not
    /// read before anything is taken; an answer that cannot be given puts back what was taken.
    async fn read_said(&self, from: i64, arguments: &Value) -> Result<String> {
        let number = |key: &str| arguments.get(key).and_then(Value::as_i64);
        let count = |key: &str| number(key).and_then(|n| usize::try_from(n).ok());
        let read = number("session_id").ok_or_else(|| refused("`session_id` is missing"))?;
        let said = self.peer_digest(from, read, count("messages"), count("from"))?;
        let said = match self.waits_for_decision_of(from, read)? {
            Some(asked) => format!("{said}\n\n---\n\n{asked}"),
            None => said,
        };
        let sender = self.session(read)?;
        // Asked only where there is something to hand over, since it may wait a little.
        let own = self.queue_waits_from(from, read)
            && self
                .called_by_own_agent(from, &Called::Read(read), false)
                .await;
        let handed = if own {
            self.queue_hand_over(from, read, HANDED_AT_ONCE)?
        } else {
            Handed::default()
        };
        let answer = match handed_over(&sender, &handed) {
            Some(handed) => format!("{said}\n\n{handed}"),
            None => said,
        };
        // Where more of `read`'s wait, the answer has said so already.
        let reading = (handed.more == 0).then_some(read);
        self.with_waiting(from, reading, answer)
            .inspect_err(|_| self.queue_hand_back(from, handed))
    }

    /// Starts the session `spawn_session` asks for with `arguments`, and says so to session `from`,
    /// whose agent called it: also that it has not begun, where its prompt waits in its queue.
    fn spawn_said(&self, from: i64, arguments: &Value) -> Result<String> {
        let asked = PeerSpawn::asked(arguments);
        let session = self.peer_spawn_asked(from, asked)?;
        let runs_on = self.started_said(&session, asked.model)?;
        let id = session.id;
        let what = session
            .role
            .map_or_else(String::new, |role| format!(" (role: {role})"));
        let goes = if self.live.queues.is_waiting(id) {
            "It has not begun: your prompt waits in its queue, because its agent ended by itself \
             before it had it, or is being updated. After an update it begins by itself, in a \
             moment; if its agent ended, that is for the user to decide. Do not start another for \
             the same work: go on with what does not need it, or tell the user."
        } else {
            "It works beside you in this worktree and will report back with a message when it is \
             done."
        };
        Ok(format!("Started session {id}{what}, {runs_on}. {goes}"))
    }

    pub(crate) fn peer_call(&self, from: i64, tool: &str, arguments: &Value) -> Result<String> {
        let number = |key: &str| arguments.get(key).and_then(Value::as_i64);
        let word = |key: &str| arguments.get(key).and_then(Value::as_str);
        let other = || number("session_id").ok_or_else(|| refused("`session_id` is missing"));
        match tool {
            "list_sessions" => self.with_waiting(from, None, self.peer_sessions(from)?),
            SEND_MESSAGE => {
                let text = word("text").unwrap_or_default();
                let delivery = self.peer_send(from, other()?, text, reopens(arguments))?;
                Ok(delivery.said().to_string())
            }
            SPAWN_SESSION => self.spawn_said(from, arguments),
            "close_session" => {
                let closed = other()?;
                self.peer_close(from, closed)?;
                Ok(format!(
                    "Closed session {closed}. When work for it comes back, reopen it with \
                     send_message and `reopen`; the user can reopen it from the sidebar."
                ))
            }
            "set_mark" => self.peer_mark(from, arguments),
            "configure" => self.peer_configure(from, arguments),
            "use_skill" => {
                let session = self.session(from)?;
                let worktree = self.task_of(&session)?.worktree_path;
                self.skill_for_session(&session, &worktree, word("name").unwrap_or_default())
            }
            _ => Err(refused(format!("Swarmed has no tool called `{tool}`"))),
        }
    }
}

/// Answers one connection: a request on one line, the answer on one line.
async fn answer(core: Arc<Core>, stream: UnixStream) -> std::io::Result<()> {
    let (reading, mut writing) = stream.into_split();
    let mut line = String::new();
    BufReader::new(reading).read_line(&mut line).await?;
    let request: Value = serde_json::from_str(&line).unwrap_or_default();
    let from = request.get("session").and_then(Value::as_i64).unwrap_or(0);
    let tool = request
        .get("tool")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let arguments = request.get("arguments").unwrap_or(&Value::Null);
    let called = match tool {
        DELEGATE_TO_CLOUD => core.peer_delegate(from, arguments).await,
        // With `device`, the task's simulator or emulator instead (`devices/agents.rs`).
        SHOW_BROWSER if device_agents::asked(arguments) => {
            core.device_show_for(from, arguments).await
        }
        SHOW_BROWSER => core.browser_show_for(from, arguments).await,
        START_TASK => core.peer_start_task_said(from, arguments).await,
        // Its terminal and the tasks that follow it run in this process, and need the core.
        SPAWN_SESSION if PeerSpawn::asked(arguments).interactive => {
            core.helper_spawn_said(from, PeerSpawn::asked(arguments))
        }
        HELPER_HOOK => core.helper_heard(from, arguments),
        // These may wait a little for the event of the agent's call (`peers/own_calls.rs`).
        SEND_MESSAGE if deciding::decides(arguments) => core.decide_said(from, arguments).await,
        READ_SESSION => core.read_said(from, arguments).await,
        _ => core.peer_call(from, tool, arguments),
    };
    let reply = match called {
        Ok(text) => json!({ "ok": true, "text": text }),
        Err(error) => json!({ "ok": false, "text": error.to_string() }),
    };
    writing.write_all(format!("{reply}\n").as_bytes()).await
}

/// A socket this process answers on until this is dropped.
#[derive(Debug)]
pub(crate) struct Served {
    pub(crate) socket: PathBuf,
    _directory: tempfile::TempDir,
    serving: tokio::task::JoinHandle<()>,
}

impl Served {
    /// Has `answer` answer each connection to a new socket called `name`, in a folder of its own
    /// that only the user can enter. Called inside a Tokio runtime.
    fn begin<A, F>(core: &Arc<Core>, name: &str, answer: A) -> Result<Self>
    where
        A: Fn(Arc<Core>, UnixStream) -> F + Send + 'static,
        F: Future<Output = std::io::Result<()>> + Send + 'static,
    {
        // A fixed short parent keeps the address within sun_path even with a long TMPDIR.
        let directory = tempfile::Builder::new()
            .prefix("swarmed-")
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp")?;
        let socket = directory.path().join(name);
        let listener = UnixListener::bind(&socket)?;
        let serving = tokio::spawn(accept(Arc::downgrade(core), listener, answer));
        Ok(Self {
            socket,
            _directory: directory,
            serving,
        })
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        self.serving.abort();
    }
}

impl Core {
    /// Starts serving session tools and returns the bound address.
    ///
    /// Called inside the front end's Tokio runtime before any session can start or resume.
    /// Each core keeps its listener until it leaves or is dropped.
    /// Sessions started after this call also receive an address for their task's browser, and
    /// their git one of its own to have the repository's hooks run at (`git_hooks.rs`).
    pub fn serve_session_tools(self: &Arc<Self>) -> Result<PathBuf> {
        self.browsers_listen();
        let mut tools = crate::lock(&self.session_tools);
        if let Some(existing) = tools.as_ref() {
            return Ok(existing.socket.clone());
        }
        let hooks = Served::begin(self, "hooks.sock", git_hooks::answer)?;
        *crate::lock(&self.git_hooks) = Some(hooks);
        let served = tools.insert(Served::begin(self, "tools.sock", answer)?);
        // Beside the tools an architect answers with: without them it could not.
        let requests = deciding::follow_requests(Arc::downgrade(self), self.subscribe());
        drop(tokio::spawn(requests));
        Ok(served.socket.clone())
    }
}

async fn accept<A, F>(home: Weak<Core>, listener: UnixListener, answer: A)
where
    A: Fn(Arc<Core>, UnixStream) -> F,
    F: Future<Output = std::io::Result<()>> + Send + 'static,
{
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            // A temporary failure such as hitting the open file limit can clear.
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            continue;
        };
        let Some(core) = home.upgrade() else {
            return;
        };
        drop(tokio::spawn(answer(core, stream)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_the_agent_offers_and_an_effort_there_is_are_taken_and_the_rest_refused() {
        let models = ["opus", "fable"].map(String::from);
        let taken = asked_for(&models, Some(" fable "), Some("medium")).expect("takes");
        assert_eq!(taken, (Some("fable".to_string()), Some(Effort::Medium)));
        assert_eq!(
            asked_for(&models, None, Some("")).expect("takes"),
            (None, None)
        );
        let said = |result: Result<(Option<String>, Option<Effort>)>| match result {
            Err(Error::Peers(said)) => said,
            other => panic!("{other:?}"),
        };
        let wrong = said(asked_for(&models, Some("claude-fable-5-2"), None));
        assert!(wrong.contains("`model` is one of opus, fable"), "{wrong}");
        let none = said(asked_for(&[], Some("fable"), None));
        assert!(none.contains("offers no models"), "{none}");
        let effort = said(asked_for(&models, None, Some("Medium")));
        assert!(effort.contains("low, medium, high, xhigh, max"), "{effort}");
    }

    #[test]
    fn agents_are_told_to_end_their_turn_and_never_to_poll_for_their_messages() {
        assert!(INSTRUCTIONS.contains("end your turn"), "{INSTRUCTIONS}");
        assert!(
            INSTRUCTIONS.contains("Do not sleep, poll"),
            "{INSTRUCTIONS}"
        );
        // What reading a session returns is said as a fact, never as how to get messages.
        let flat = INSTRUCTIONS.replace('\n', " ");
        let reading = flat
            .split(['.', '-'])
            .filter(|said| said.contains("read_session"));
        for said in reading {
            let advised = [
                "poll",
                "hear",
                "to receive",
                "to get",
                "check",
                "instead of",
            ];
            let told = advised.iter().find(|word| said.contains(*word));
            assert_eq!(told, None, "{said}");
        }
    }

    #[test]
    fn the_end_of_a_text_is_kept_whole_characters_and_all() {
        assert_eq!(tail("abcdef", 3), "def");
        assert_eq!(tail("žąsis", 2), "is");
        assert_eq!(tail("ab", 9), "ab");
        assert_eq!(tail("", 3), "");
    }
}
