//! Which calls of Swarmed's session tools a session's own agent is making, for the two where
//! that matters: `read_session`, which hands over the messages waiting for the caller only then
//! (`peers.rs`, `queue.rs`), and a `send_message` that decides a request in the user's place
//! (`deciding.rs`), which counts only then.
//!
//! The tool server tells the core only which session called. A call made in a session's name
//! by a sub-agent of its agent, or by a script or a command in any session's shell, comes the
//! same way. Messages handed to one of those would be gone from the queue without the agent
//! having seen them, and a decision taken from one would let a session's shell allow what that
//! session was asked about. What the core does see is the agent's own tool calls, as its events: a
//! sub-agent's come marked as that sub-agent's ([`AgentEvent::Sub`]: Claude Code names the call
//! that started it on each of its messages, and ACP agents' are filed under that call in
//! `agent/acp/children.rs`), and a script or a command shows as a call of the shell, never of
//! the tool. So a call counts as the agent's only where the agent's own call of the same tool
//! for the same thing ([`Called`]), under way and not yet used, accounts for it, while no
//! sub-agent's is under way: then the two calls on the socket cannot be told apart, and neither
//! counts. One call of the agent's accounts for one. A read that cannot be accounted for so gets
//! what it got before, the conversation alone, the messages waiting for the turn's end; a
//! decision is refused.
//!
//! A call is known by what the agent says, never by which agent it is: a tool named after the
//! server and the tool, `mcp__swarmed__read_session` as Claude Code says or
//! `mcp.swarmed.read_session` as Codex does, or any input that names them apart, as Codex's
//! (`{server, tool, arguments}`); the session it is about is its `session_id`, among the input or
//! its `arguments`. A call an agent names in some other way is never accounted for.
//!
//! The call on the socket and the event that shows it come by different ways: Claude Code
//! writes the call on its output and asks the tool server, which asks the core; codex-acp
//! (2.7.0) reports the call from what Codex's app server says, through its own process, while
//! Codex asks the tool server directly. Which arrives first is not settled, so a call finding
//! no event to account for it waits a little for one ([`SEEN_WITHIN`]). A read does so only
//! where messages from that session wait for the caller: every other one is answered at once.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::Value;

use crate::agent::AgentEvent;
use crate::toolserver::{SEND_MESSAGE, SERVER_NAME};
use crate::{Core, lock};

use super::READ_SESSION;

/// How long a call waits for the event of its agent's call to come, when it matters whose it is
/// and none came yet. Long enough for one that comes by the
/// slower way to catch up, as a few process hops can delay it; short enough that a call that
/// no event will account for, a script's, is not held up for long.
const SEEN_WITHIN: Duration = Duration::from_millis(500);
/// How often a call that waits looks again.
const LOOK_EVERY: Duration = Duration::from_millis(10);
/// What may stand between the server's name and the tool's in a tool's name, or before them.
const SEPARATORS: [char; 6] = ['_', '.', '/', ':', '-', ' '];

/// The calls that matter ([`Called`]) each session's agent and its sub-agents have under way,
/// as their events show them.
#[derive(Debug, Default)]
pub(crate) struct OwnCalls {
    calls: Mutex<HashMap<i64, Vec<Call>>>,
}

/// What a call of one of Swarmed's session tools is for, where it matters whose it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Called {
    /// `read_session` on this session.
    Read(i64),
    /// `send_message` to `session` that decides its request `request` (`deciding.rs`).
    Decide {
        /// The session whose request it is.
        session: i64,
        /// The request's id.
        request: String,
    },
}

/// One such call under way.
#[derive(Debug)]
struct Call {
    /// The tool call's id, which its result names.
    id: String,
    /// What it is for.
    called: Called,
    /// Whether a sub-agent makes it, not the session's own agent.
    sub: bool,
    /// Whether a call on the socket was accounted for by it.
    used: bool,
}

/// What a call on the socket is, as far as the events show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Claim {
    /// The agent's own call accounts for it, and is used up now.
    Own,
    /// A sub-agent's call for the same thing is under way: it cannot be told whose it is.
    Shared,
    /// No call of the agent's accounts for it, as yet.
    Unseen,
}

impl OwnCalls {
    /// Follows an event of session `id`'s agent: a call that matters starts, or a result ends
    /// one. A turn's end ends the agent's own calls; a sub-agent can work on in the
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
            } => start(&mut calls, id, Call::of(call, name, input, sub)),
            AgentEvent::ToolResult { tool_use_id, .. } => {
                end(&mut calls, id, |call| call.is(tool_use_id, sub));
            }
            AgentEvent::TurnDone { .. } if !sub => end(&mut calls, id, |call| !call.sub),
            AgentEvent::Exited { .. } => drop(calls.remove(&id)),
            _ => {}
        }
    }

    /// What a call for `called`, made in session `id`'s name, is: see [`Claim`]. One the
    /// agent's own call accounts for uses that call up, and so does one that cannot be told
    /// from a sub-agent's, so that nothing else rides on it.
    fn claim(&self, id: i64, called: &Called) -> Claim {
        let mut calls = lock(&self.calls);
        let mut none = Vec::new();
        let open = calls.get_mut(&id).unwrap_or(&mut none);
        let shared = open.iter().any(|call| call.sub && call.called == *called);
        let own = open
            .iter_mut()
            .find(|call| !call.sub && !call.used && call.called == *called);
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

impl Call {
    /// Whether it is the call `id`, made by a sub-agent if `sub`.
    fn is(&self, id: &str, sub: bool) -> bool {
        self.sub == sub && self.id == id
    }

    /// The call `id` of tool `name` with `input`, if it is one that matters ([`Called`]);
    /// `sub` if a sub-agent makes it.
    fn of(id: &str, name: &str, input: &Value, sub: bool) -> Option<Self> {
        Some(Self {
            id: id.to_string(),
            called: Called::of(name, input)?,
            sub,
            used: false,
        })
    }
}

/// Notes a call session `id`'s agent or a sub-agent started, if it is one that matters.
fn start(calls: &mut HashMap<i64, Vec<Call>>, id: i64, call: Option<Call>) {
    if let Some(call) = call {
        calls.entry(id).or_default().push(call);
    }
}

/// Forgets the calls of session `id` that `ended` says are over.
fn end(calls: &mut HashMap<i64, Vec<Call>>, id: i64, ended: impl Fn(&Call) -> bool) {
    if let Some(open) = calls.get_mut(&id) {
        open.retain(|call| !ended(call));
    }
}

impl Called {
    /// What a tool call is for, if it is one of Swarmed's that matters.
    fn of(name: &str, input: &Value) -> Option<Self> {
        if let Some(read) = arguments(READ_SESSION, name, input) {
            return Some(Self::Read(read.get("session_id")?.as_i64()?));
        }
        let sent = arguments(SEND_MESSAGE, name, input)?;
        Some(Self::Decide {
            session: sent.get("session_id")?.as_i64()?,
            request: sent.get("request")?.as_str()?.to_string(),
        })
    }
}

/// What a tool call hands Swarmed's `tool`, if it is a call of that as its agent names it:
/// named after the server and the tool, or with an input that names them apart.
fn arguments<'a>(tool: &str, name: &str, input: &'a Value) -> Option<&'a Value> {
    let word = |key: &str| input.get(key).and_then(Value::as_str);
    let apart = word("server") == Some(SERVER_NAME) && word("tool") == Some(tool);
    let given = if apart {
        input.get("arguments")?
    } else if names(tool, name) {
        input
    } else {
        return None;
    };
    let nested = given.get("arguments");
    Some(
        nested
            .filter(|_| given.get("session_id").is_none())
            .unwrap_or(given),
    )
}

/// Whether a tool's name is Swarmed's server's name and `tool`, with something such as `__` or
/// `.` between them and perhaps a prefix before: `mcp__swarmed__read_session`,
/// `mcp.swarmed.read_session`, `swarmed_read_session`.
fn names(tool: &str, name: &str) -> bool {
    let Some(before) = name.strip_suffix(tool) else {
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
    /// Whether the call for `called` that the core is answering for session `from` is that
    /// session's own agent's. The tool server says only which session called, so a sub-agent's
    /// call, or a script's, would come the same way; the agent's events tell them apart (this
    /// module's doc says how). Accounted for by the agent's own call for the same, under way
    /// and not yet used, it is; while a sub-agent's is under way, or no event accounts for it
    /// within [`SEEN_WITHIN`], it is not. Not for an agent that runs elsewhere, or no longer
    /// runs, which tells this process of no calls.
    pub(crate) async fn called_by_own_agent(&self, from: i64, called: &Called) -> bool {
        if !self.live.is_running(from) {
            return false;
        }
        let until = tokio::time::Instant::now() + SEEN_WITHIN;
        loop {
            match self.live.own_calls.claim(from, called) {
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
        let reads = |name: &str, input: &Value| match Called::of(name, input) {
            Some(Called::Read(read)) => Some(read),
            _ => None,
        };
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
    fn a_message_that_decides_is_known_by_its_request_and_any_other_does_not_matter() {
        let decides = json!({ "session_id": 7, "request": "r1", "decision": "allow" });
        let one = Called::Decide {
            session: 7,
            request: "r1".to_string(),
        };
        let called = Some(one.clone());
        assert_eq!(Called::of("mcp__swarmed__send_message", &decides), called);
        let codex = json!({ "server": "swarmed", "tool": "send_message", "arguments": decides });
        assert_eq!(Called::of("Send a message", &codex), called);
        let plain = json!({ "session_id": 7, "text": "hello" });
        assert_eq!(Called::of("mcp__swarmed__send_message", &plain), None);
        assert_eq!(Called::of("mcp__other__send_message", &decides), None);
        // The agent's call on one request accounts for no other's.
        let calls = OwnCalls::default();
        calls.follow(1, &call("a", "mcp__swarmed__send_message", decides));
        let other = Called::Decide {
            session: 7,
            request: "r2".to_string(),
        };
        assert_eq!(calls.claim(1, &other), Claim::Unseen);
        assert_eq!(calls.claim(1, &one), Claim::Own);
    }

    #[test]
    fn one_call_of_the_agents_own_accounts_for_one_hand_over() {
        let calls = OwnCalls::default();
        assert_eq!(calls.claim(1, &Called::Read(7)), Claim::Unseen);
        let name = "mcp__swarmed__read_session";
        calls.follow(1, &call("a", name, json!({ "session_id": 7 })));
        calls.follow(1, &call("b", "Bash", json!({ "command": "ls" })));
        assert_eq!(calls.claim(1, &Called::Read(8)), Claim::Unseen);
        assert_eq!(calls.claim(2, &Called::Read(7)), Claim::Unseen);
        assert_eq!(calls.claim(1, &Called::Read(7)), Claim::Own);
        assert_eq!(calls.claim(1, &Called::Read(7)), Claim::Unseen);
        // Two calls at once, two hand-overs; a result or the turn's end ends a call.
        calls.follow(1, &call("c", name, json!({ "session_id": 7 })));
        calls.follow(1, &call("d", name, json!({ "session_id": 7 })));
        calls.follow(1, &result("c"));
        assert_eq!(calls.claim(1, &Called::Read(7)), Claim::Own);
        calls.follow(1, &call("e", name, json!({ "session_id": 7 })));
        calls.follow(
            1,
            &AgentEvent::TurnDone {
                is_error: false,
                result: None,
                cost_usd: None,
                duration_ms: None,
                tokens: None,
            },
        );
        assert_eq!(calls.claim(1, &Called::Read(7)), Claim::Unseen);
    }

    #[test]
    fn a_sub_agents_call_on_the_same_session_leaves_it_to_neither() {
        let calls = OwnCalls::default();
        let name = "mcp__swarmed__read_session";
        calls.follow(1, &of_sub(call("s", name, json!({ "session_id": 7 }))));
        assert_eq!(calls.claim(1, &Called::Read(7)), Claim::Shared);
        // With the agent's own under way too, neither; and that one is used up.
        calls.follow(1, &call("a", name, json!({ "session_id": 7 })));
        assert_eq!(calls.claim(1, &Called::Read(7)), Claim::Shared);
        calls.follow(1, &of_sub(result("s")));
        assert_eq!(calls.claim(1, &Called::Read(7)), Claim::Unseen);
        // A sub-agent's result does not end the agent's own call of the same id, nor the
        // reverse; the agent's going ends everything.
        calls.follow(1, &call("x", name, json!({ "session_id": 7 })));
        calls.follow(1, &of_sub(call("x", name, json!({ "session_id": 8 }))));
        calls.follow(1, &of_sub(result("x")));
        assert_eq!(calls.claim(1, &Called::Read(8)), Claim::Unseen);
        calls.follow(
            1,
            &AgentEvent::Exited {
                code: None,
                stderr: String::new(),
            },
        );
        assert_eq!(calls.claim(1, &Called::Read(7)), Claim::Unseen);
    }
}
