//! The conversation an ACP agent replays as it loads it, read into events for taking in a
//! conversation started outside Swarmed (`AgentBackend::replayed`).
//!
//! `session/load` has the agent replay the whole conversation as `session/update`
//! notifications before it answers. A session that goes on with its conversation drops them:
//! Swarmed has it stored already (`Conversation::replaying`). A conversation started outside
//! Swarmed has nothing stored, so here the agent is started in the conversation's folder, asked
//! to load it with no MCP servers, and what it replays is kept by the handling a live turn has
//! (`on_chunk`, `on_thought`, `on_tool`), with these differences:
//!
//! - What the user typed (`user_message_chunk`, which a live turn never has) is gathered and
//!   passed on whole as their message, marked as typed outside Swarmed, once something else
//!   follows.
//! - A reply is passed on whole, never in pieces as it is written: nothing of a replay is shown
//!   live, and all of it is stored as it comes.
//! - A turn ends before each message of the user's that follows a reply, and at the end, with
//!   no cost and no tokens: what each turn cost is not replayed. The running total an agent
//!   says in the protocol's own way is what the conversation had cost before it was taken in
//!   (`Spend::said_total`).
//! - Nothing runs: no `Init` is said, as no session runs; work said to be left running in the
//!   background is not passed on; the agent is never taken to be at work by itself; what it
//!   asks is refused; and a sub-agent's updates, and the notices OpenCode and Grok Build send
//!   beside the protocol's, are passed over.
//!
//! Once the agent has answered the load, the conversation is over and the agent is killed. One
//! that cannot load an earlier conversation (`loadSession`) cannot replay it, which is said in
//! words: resuming one (`session/resume`) replays nothing.

use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::oneshot;
use tokio::task::AbortHandle;

use super::{AcpBackend, Call, Conversation, HOLD_LIMIT, can_load, children, str_of};
use crate::agent::{AgentEvent, AgentHandle, Earlier, SessionSpec};
use crate::error::{Error, Result};

/// How long an agent may take to replay a conversation, from its start to its answer: longer
/// than an agent started briefly is given to answer, as a long conversation takes long to
/// replay.
const REPLAY_TIMEOUT: Duration = Duration::from_secs(120);

/// What a conversation opened only for its replay keeps beside what a live one does.
#[derive(Debug)]
pub(super) struct Recording {
    /// What the user typed, replayed in pieces and not yet passed on.
    typed: String,
    /// Whether anything of a reply was replayed since the user last typed: their next message
    /// starts a turn of its own.
    replied: bool,
    /// Where the replay goes once the agent has loaded the conversation, with what it had cost
    /// by then. Taken then, which is when the conversation is over.
    loaded: Option<oneshot::Sender<Option<f64>>>,
}

/// The conversation `spec.resume` names, as `backend`'s agent replays it, read into events.
pub(super) async fn replayed(backend: AcpBackend, spec: SessionSpec) -> Result<Earlier> {
    let (sent, loaded) = oneshot::channel();
    let recording = Recording {
        typed: String::new(),
        replied: false,
        loaded: Some(sent),
    };
    let handle = backend.launch_with(spec, HOLD_LIMIT, Some(recording))?;
    // However this ends, the agent goes with it: it is there only for the replay.
    let _ends = Ending(handle.tasks.clone());
    let replay = tokio::time::timeout(REPLAY_TIMEOUT, recorded(handle, loaded)).await;
    replay.map_err(|_| not_replayed("it did not replay the conversation in time".to_string()))?
}

/// What the conversation `handle` drives passed on, once it is over: the replay, if `loaded`
/// says it was had, else why not.
async fn recorded(
    mut handle: AgentHandle,
    loaded: oneshot::Receiver<Option<f64>>,
) -> Result<Earlier> {
    let mut events = Vec::new();
    let mut why = String::new();
    while let Some(event) = handle.events.recv().await {
        match event {
            AgentEvent::Exited { stderr, .. } => why = stderr,
            event => events.push(event),
        }
    }
    let Ok(cost_before) = loaded.await else {
        return Err(not_replayed(why));
    };
    Ok(Earlier {
        events,
        cost_before,
    })
}

/// Why a conversation could not be replayed, in words: the agent's, or that it stopped.
fn not_replayed(why: String) -> Error {
    let why = if why.trim().is_empty() {
        "the agent stopped before it replayed the conversation".to_string()
    } else {
        why
    };
    Error::Io(std::io::Error::other(why))
}

/// Ends the tasks it holds as it goes: a task's end kills the agent it drives.
struct Ending(Vec<AbortHandle>);

impl Drop for Ending {
    fn drop(&mut self) {
        self.0.iter().for_each(AbortHandle::abort);
    }
}

/// What the user typed outside Swarmed, as their message.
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

impl Conversation {
    /// Whether the replay the conversation was opened for is had, which is when it is over.
    pub(super) fn recorded(&self) -> bool {
        let had = |recording: &Recording| recording.loaded.is_none();
        self.recording.as_ref().is_some_and(had)
    }

    /// Opens the earlier conversation to record what the agent replays of it: loaded, in the
    /// session's folder, with no MCP servers.
    pub(super) async fn open_to_record(&mut self, capabilities: &Value) {
        let Some(earlier) = self.spec.resume.clone() else {
            self.failure = Some("no earlier conversation was named to replay".to_string());
            return;
        };
        if !can_load(capabilities) {
            self.failure = Some("this agent cannot replay an earlier conversation".to_string());
            return;
        }
        let cwd = self.spec.cwd.to_string_lossy().into_owned();
        let params = json!({ "sessionId": earlier, "cwd": cwd, "mcpServers": [] });
        self.session_id = Some(earlier);
        self.replaying = true;
        self.call(Call::OpenSession, "session/load", params).await;
    }

    /// One update the agent replays: kept as a live turn's would be, but for what the user
    /// typed, and for what is not said or done in the conversation itself.
    pub(super) fn on_replayed(&mut self, params: &Value, update: &Value) {
        let session = str_of(params, "sessionId");
        let own = session.is_none_or(|session| Some(session) == self.session_id.as_deref());
        if !own || children::marked(update).is_some() {
            return;
        }
        match str_of(update, "sessionUpdate").unwrap_or_default() {
            "user_message_chunk" => self.on_typed(update),
            "agent_message_chunk" => {
                self.replying();
                self.on_chunk(update, None);
            }
            "agent_thought_chunk" => {
                self.replying();
                self.on_thought(update);
            }
            "tool_call" | "tool_call_update" => {
                self.replying();
                self.on_tool(update, None);
            }
            "usage_update" => self.spend.total_said(update, false),
            // Plans, modes and command lists are not part of what was said.
            _ => {}
        }
    }

    /// A piece of what the user typed. A reply before it ends its turn first.
    fn on_typed(&mut self, update: &Value) {
        let piece = update.pointer("/content/text").and_then(Value::as_str);
        if self
            .recording
            .as_ref()
            .is_some_and(|recording| recording.replied)
        {
            self.end_replayed_turn();
        }
        if let Some(recording) = self.recording.as_mut() {
            recording.typed.push_str(piece.unwrap_or_default());
        }
    }

    /// Something of a reply comes: the user's message it answers is passed on first, whole.
    fn replying(&mut self) {
        let Some(recording) = self.recording.as_mut() else {
            return;
        };
        recording.replied = true;
        let typed = std::mem::take(&mut recording.typed);
        if !typed.trim().is_empty() {
            self.emit(typed_outside(typed));
        }
    }

    /// Ends a turn of the replay: its reply whole, then its end, with no cost, as what it cost
    /// is not replayed.
    fn end_replayed_turn(&mut self) {
        self.flush_text(None);
        if let Some(recording) = self.recording.as_mut() {
            recording.replied = false;
        }
        self.emit(AgentEvent::TurnDone {
            is_error: false,
            result: None,
            cost_usd: None,
            duration_ms: None,
            tokens: None,
        });
    }

    /// The agent has loaded the conversation, having replayed all of it: what is left of it is
    /// passed on, its last turn ends, and the replay goes, with what the conversation had cost.
    pub(super) fn end_replay(&mut self) {
        let Some(recording) = self.recording.as_mut() else {
            return;
        };
        let typed = std::mem::take(&mut recording.typed);
        let typed = Some(typed).filter(|typed| !typed.trim().is_empty());
        let open = recording.replied || typed.is_some();
        if let Some(typed) = typed {
            self.emit(typed_outside(typed));
        }
        if open {
            self.end_replayed_turn();
        }
        let cost_before = self.spend.said_total();
        let loaded = self
            .recording
            .as_mut()
            .and_then(|recording| recording.loaded.take());
        if let Some(loaded) = loaded {
            loaded.send(cost_before).ok();
        }
    }
}
