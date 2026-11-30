//! Which calls of `read_session` a session's own agent is making: the one thing that lets
//! `read_session` hand over the messages waiting for the caller (`peers.rs`, `queue.rs`).
//!
//! The tool server tells the core only which session called. A call made in a session's name
//! by a sub-agent of its agent, or by a script or a command in its shell, comes the same way,
//! and messages handed to one of those would be gone from the queue without the agent having
//! seen them. What the core does see is the agent's own tool calls, as its events: a
//! sub-agent's come marked as that sub-agent's ([`AgentEvent::Sub`]: Claude Code names the call
//! that started it on each of its messages, and ACP agents' are filed under that call in
//! `agent/acp/children.rs`), and a script or a command shows as a call of the shell, never of
//! `read_session`. So messages are handed over only to a call that the agent's own call of
//! `read_session` on that same session, under way and not yet used, accounts for, while no
//! sub-agent's call on it is under way: then the two calls on the socket cannot be told apart,
//! and neither gets them. One call of the agent's allows one hand-over. Whatever cannot be
//! accounted for so gets what it got before: the conversation alone, the messages waiting for
//! the turn's end.
//!
//! A call is known by what the agent says, never by which agent it is: a tool named after the
//! server and the tool, `mcp__swarmed__read_session` as Claude Code says or
//! `mcp.swarmed.read_session` as Codex does, or any input that names them apart, as Codex's
//! (`{server, tool, arguments}`); the session it reads is its `session_id`, among the input or
//! its `arguments`. A call an agent names in some other way is never accounted for.
//!
//! The call on the socket and the event that shows it come by different ways: Claude Code
//! writes the call on its output and asks the tool server, which asks the core; codex-acp
//! (2.7.0) reports the call from what Codex's app server says, through its own process, while
//! Codex asks the tool server directly. Which arrives first is not settled, so a call finding
//! no event to account for it waits a little for one ([`SEEN_WITHIN`]), and only where
//! messages from that session wait for the caller: every other call of `read_session` is
//! answered at once.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::Value;

use crate::agent::AgentEvent;
use crate::toolserver::SERVER_NAME;
use crate::{Core, lock};

/// How long a call of `read_session` waits for the event of its agent's call to come, when
/// messages wait to be handed over and none came yet. Long enough for one that comes by the
/// slower way to catch up, as a few process hops can delay it; short enough that a call that
/// no event will account for, a script's, is not held up for long.
const SEEN_WITHIN: Duration = Duration::from_millis(500);
/// How often a call that waits looks again.
const LOOK_EVERY: Duration = Duration::from_millis(10);
/// What may stand between the server's name and the tool's in a tool's name, or before them.
const SEPARATORS: [char; 6] = ['_', '.', '/', ':', '-', ' '];

/// The calls of `read_session` each session's agent and its sub-agents have under way, as
/// their events show them.
#[derive(Debug, Default)]
pub(crate) struct Readings {
    calls: Mutex<HashMap<i64, Vec<Reading>>>,
}

/// One call of `read_session` under way.
#[derive(Debug)]
struct Reading {
    /// The tool call's id, which its result names.
    call: String,
    /// The session it reads.
    read: i64,
    /// Whether a sub-agent makes it, not the session's own agent.
    sub: bool,
    /// Whether a call on the socket was accounted for by it.
    used: bool,
}

/// What a call of `read_session` on the socket is, as far as the events show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Claim {
    /// The agent's own call accounts for it, and is used up now.
    Own,
    /// A sub-agent's call on the same session is under way: it cannot be told whose it is.
    Shared,
    /// No call of the agent's accounts for it, as yet.
    Unseen,
}

impl Readings {
    /// Follows an event of session `id`'s agent: a call of `read_session` starts, or a
    /// result ends one. A turn's end ends the agent's own calls; a sub-agent can work on in the
    /// background, so its calls end with their results, or with the agent.
    pub(crate) fn follow(&self, id: i64, event: &AgentEvent) {
        let (sub, event) = match event {
            AgentEvent::Sub { event, .. } => (true, &**event),
            event => (false, event),
        };
        let mut calls = lock(&self.calls);
        match event {
            AgentEvent::ToolUse {
                id: call,
                name,
                input,
            } => start(&mut calls, id, Reading::of(call, name, input, sub)),
            AgentEvent::ToolResult { tool_use_id, .. } => end(&mut calls, id, |reading| {
                reading.sub == sub && reading.call == *tool_use_id
            }),
            AgentEvent::TurnDone { .. } if !sub => end(&mut calls, id, |reading| !reading.sub),
            AgentEvent::Exited { .. } => drop(calls.remove(&id)),
            _ => {}
        }
    }

    /// What a call of `read_session` on session `read`, made in session `id`'s name, is: see
    /// [`Claim`]. One the agent's own call accounts for uses that call up, and so does one
    /// that cannot be told from a sub-agent's, so that nothing else rides on it.
    fn claim(&self, id: i64, read: i64) -> Claim {
        let mut calls = lock(&self.calls);
        let mut none = Vec::new();
        let open = calls.get_mut(&id).unwrap_or(&mut none);
        let shared = open
            .iter()
            .any(|reading| reading.sub && reading.read == read);
        let own = open
            .iter_mut()
            .find(|reading| !reading.sub && !reading.used && reading.read == read);
        let found = own.is_some();
        if let Some(own) = own {
            own.used = true;
        }
        match (shared, found) {
            (true, _) => Claim::Shared,
            (false, true) => Claim::Own,
            (false, false) => Claim::Unseen,
        }
    }
}

impl Reading {
    /// The call `call` of tool `name` with `input`, if it is one of `read_session`; `sub` if a
    /// sub-agent makes it.
    fn of(call: &str, name: &str, input: &Value, sub: bool) -> Option<Self> {
        Some(Self {
            call: call.to_string(),
            read: reads(name, input)?,
            sub,
            used: false,
        })
    }
}

/// Notes a call of `read_session` session `id`'s agent or a sub-agent started, if it is one.
fn start(calls: &mut HashMap<i64, Vec<Reading>>, id: i64, reading: Option<Reading>) {
    if let Some(reading) = reading {
        calls.entry(id).or_default().push(reading);
    }
}

/// Forgets the calls of session `id` that `ended` says are over.
fn end(calls: &mut HashMap<i64, Vec<Reading>>, id: i64, ended: impl Fn(&Reading) -> bool) {
    if let Some(open) = calls.get_mut(&id) {
        open.retain(|reading| !ended(reading));
    }
}

/// The session a tool call reads, if it is a call of Swarmed's `read_session` as its agent
/// names it: named after the server and the tool, or with an input that names them apart.
fn reads(name: &str, input: &Value) -> Option<i64> {
    let word = |key: &str| input.get(key).and_then(Value::as_str);
    let apart = word("server") == Some(SERVER_NAME) && word("tool") == Some("read_session");
    let arguments = if apart {
        input.get("arguments")?
    } else if names_read_session(name) {
        input
    } else {
        return None;
    };
    let read = arguments.get("session_id").or_else(|| {
        let nested = arguments.get("arguments")?;
        nested.get("session_id")
    });
    read?.as_i64()
}

/// Whether a tool's name is Swarmed's server's name and `read_session`, with something such as
/// `__` or `.` between them and perhaps a prefix before: `mcp__swarmed__read_session`,
/// `mcp.swarmed.read_session`, `swarmed_read_session`.
fn names_read_session(name: &str) -> bool {
    let Some(before) = name.strip_suffix("read_session") else {
        return false;
    };
    if !before.ends_with(SEPARATORS) {
        return false;
    }
    let server = before.trim_end_matches(SEPARATORS);
    server
        .strip_suffix(SERVER_NAME)
        .is_some_and(|prefix| prefix.is_empty() || prefix.ends_with(SEPARATORS))
}

impl Core {
    /// Whether the call of `read_session` on session `read` that the core is answering for
    /// session `from` is that session's own agent's: what lets it hand over the messages
    /// `read` left in `from`'s queue (`peers.rs`). The tool server says only which session
    /// called, so a sub-agent's call, or a script's, would come the same way; the agent's
    /// events tell them apart (this module's doc says how). Accounted for by the agent's own
    /// call of `read_session` on `read`, under way and not yet used, it is; while a
    /// sub-agent's call on `read` is under way, or no event accounts for it within
    /// [`SEEN_WITHIN`], it is not, and nothing is handed over: the old behaviour, never a lost
    /// message. Not for an agent that runs elsewhere, or no longer runs, which tells this
    /// process of no calls.
    pub(crate) async fn read_by_own_agent(&self, from: i64, read: i64) -> bool {
        if !self.live.is_running(from) {
            return false;
        }
        let until = tokio::time::Instant::now() + SEEN_WITHIN;
        loop {
            match self.live.readings.claim(from, read) {
                Claim::Own => return true,
                Claim::Shared => return false,
                Claim::Unseen if tokio::time::Instant::now() >= until => return false,
                Claim::Unseen => tokio::time::sleep(LOOK_EVERY).await,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn call(id: &str, name: &str, input: Value) -> AgentEvent {
        AgentEvent::ToolUse {
            id: id.to_string(),
            name: name.to_string(),
            input,
        }
    }

    fn of_sub(event: AgentEvent) -> AgentEvent {
        AgentEvent::Sub {
            parent: "agent".to_string(),
            event: Box::new(event),
        }
    }

    fn result(id: &str) -> AgentEvent {
        AgentEvent::ToolResult {
            tool_use_id: id.to_string(),
            content: String::new(),
            is_error: false,
            images: Vec::new(),
            returned: Vec::new(),
        }
    }

    #[test]
    fn a_call_of_read_session_is_known_as_each_agent_names_it() {
        let read = json!({ "session_id": 7 });
        assert_eq!(reads("mcp__swarmed__read_session", &read), Some(7));
        assert_eq!(reads("swarmed_read_session", &read), Some(7));
        let codex = json!({ "server": "swarmed", "tool": "read_session", "arguments": read });
        assert_eq!(reads("mcp.swarmed.read_session", &codex), Some(7));
        assert_eq!(reads("Read another session", &codex), Some(7));
        // Another server's tool, another of Swarmed's, or no session named: none.
        assert_eq!(reads("mcp__notswarmed__read_session", &read), None);
        assert_eq!(reads("mcp__other__read_session", &read), None);
        assert_eq!(reads("mcp__swarmed__list_sessions", &read), None);
        assert_eq!(reads("read_session", &read), None);
        assert_eq!(reads("mcp__swarmed__read_session", &json!({})), None);
        let elsewhere = json!({ "server": "other", "tool": "read_session", "arguments": read });
        assert_eq!(reads("mcp.other.read_session", &elsewhere), None);
    }

    #[test]
    fn one_call_of_the_agents_own_accounts_for_one_hand_over() {
        let readings = Readings::default();
        assert_eq!(readings.claim(1, 7), Claim::Unseen);
        let name = "mcp__swarmed__read_session";
        readings.follow(1, &call("a", name, json!({ "session_id": 7 })));
        readings.follow(1, &call("b", "Bash", json!({ "command": "ls" })));
        assert_eq!(readings.claim(1, 8), Claim::Unseen);
        assert_eq!(readings.claim(2, 7), Claim::Unseen);
        assert_eq!(readings.claim(1, 7), Claim::Own);
        assert_eq!(readings.claim(1, 7), Claim::Unseen);
        // Two calls at once, two hand-overs; a result or the turn's end ends a call.
        readings.follow(1, &call("c", name, json!({ "session_id": 7 })));
        readings.follow(1, &call("d", name, json!({ "session_id": 7 })));
        readings.follow(1, &result("c"));
        assert_eq!(readings.claim(1, 7), Claim::Own);
        readings.follow(1, &call("e", name, json!({ "session_id": 7 })));
        readings.follow(
            1,
            &AgentEvent::TurnDone {
                is_error: false,
                result: None,
                cost_usd: None,
                duration_ms: None,
                tokens: None,
            },
        );
        assert_eq!(readings.claim(1, 7), Claim::Unseen);
    }

    #[test]
    fn a_sub_agents_call_on_the_same_session_leaves_it_to_neither() {
        let readings = Readings::default();
        let name = "mcp__swarmed__read_session";
        readings.follow(1, &of_sub(call("s", name, json!({ "session_id": 7 }))));
        assert_eq!(readings.claim(1, 7), Claim::Shared);
        // With the agent's own under way too, neither; and that one is used up.
        readings.follow(1, &call("a", name, json!({ "session_id": 7 })));
        assert_eq!(readings.claim(1, 7), Claim::Shared);
        readings.follow(1, &of_sub(result("s")));
        assert_eq!(readings.claim(1, 7), Claim::Unseen);
        // A sub-agent's result does not end the agent's own call of the same id, nor the
        // reverse; the agent's going ends everything.
        readings.follow(1, &call("x", name, json!({ "session_id": 7 })));
        readings.follow(1, &of_sub(call("x", name, json!({ "session_id": 8 }))));
        readings.follow(1, &of_sub(result("x")));
        assert_eq!(readings.claim(1, 8), Claim::Unseen);
        readings.follow(
            1,
            &AgentEvent::Exited {
                code: None,
                stderr: String::new(),
            },
        );
        assert_eq!(readings.claim(1, 7), Claim::Unseen);
    }
}
