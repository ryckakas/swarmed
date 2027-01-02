//! Which calls of Swarmed's session tools a session's own agent is making, for the two where
//! that matters: `read_session`, which hands over the messages waiting for the caller only then
//! (`peers.rs`, `queue.rs`), and a `send_message` that decides a request in the user's place
//! (`deciding.rs`), which counts only then.
//!
//! The tool server tells the core only which session called. A call made in a session's name
//! by a sub-agent of its agent, or by a script or a command in any session's shell, comes the
//! same way. Messages handed to one of those would be gone from the queue without the agent
//! having seen them, and a decision taken from one would let a session's shell allow what
//! another session asks. What the core does see is the agent's own tool calls, as its events: a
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
//! A decision is the same thing only where all of it is: the request, what was decided and what
//! was said along with it (`deciding::said`). Known by its request alone, the agent's call to
//! refuse something could be taken up by a script that allows it. And the agent reports a call
//! before it asks the user about it, so one the user is still asked about accounts for nothing
//! yet: a script must not be quicker than their answer. Where the architect's supervision has
//! the user asked about each decision (`roles::decides_unasked`), one accounts for something
//! only once they allowed it, as the agent's own requests show.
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
use crate::{Core, deciding, lock};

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
    sessions: Mutex<HashMap<i64, UnderWay>>,
}

/// What a call of one of Swarmed's session tools is for, where it matters whose it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Called {
    /// `read_session` on this session.
    Read(i64),
    /// `send_message` to `session` that decides a request of its (`deciding.rs`).
    Decide {
        /// The session whose request it is.
        session: i64,
        /// All the call says of the request (`deciding::said`).
        said: Value,
    },
}

/// What one session's agent and its sub-agents have under way.
#[derive(Debug, Default)]
struct UnderWay {
    calls: Vec<Call>,
    /// What the user was asked about decisions among the calls.
    asks: Vec<Ask>,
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

/// A decision the user is or was asked about before the call that makes it runs.
#[derive(Debug)]
struct Ask {
    /// The permission request's id, which its answer names.
    request: String,
    /// The call it is about. A request does not name the call, only what it is for.
    called: Called,
    /// Whether the user allowed it; until then they are still asked.
    allowed: bool,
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
    /// Follows an event of session `id`'s agent, or of a sub-agent of its.
    pub(crate) fn follow(&self, id: i64, event: &AgentEvent) {
        let (sub, event) = match event {
            AgentEvent::Sub { event, .. } => (true, &**event),
            event => (false, event),
        };
        let mut sessions = lock(&self.sessions);
        let open = sessions.entry(id).or_default();
        open.follow(event, sub);
        if open.calls.is_empty() && open.asks.is_empty() {
            sessions.remove(&id);
        }
    }

    /// What a call for `called`, made in session `id`'s name, is: see [`Claim`]. One the
    /// agent's own call accounts for uses that call up, and so does one that cannot be told
    /// from a sub-agent's, so that nothing else rides on it. With `allowed_first`, a call the
    /// user has not allowed accounts for nothing.
    fn claim(&self, id: i64, called: &Called, allowed_first: bool) -> Claim {
        let mut sessions = lock(&self.sessions);
        let open = sessions.get_mut(&id);
        open.map_or(Claim::Unseen, |open| open.claim(called, allowed_first))
    }
}

impl UnderWay {
    /// Follows an event of the session's agent, or of a sub-agent if `sub`: a call that matters
    /// starts, a result ends one, or the user is asked about one or answers. A turn's end ends
    /// the agent's own calls; a sub-agent can work on in the background, so its calls end with
    /// their results, or with the agent.
    fn follow(&mut self, event: &AgentEvent, sub: bool) {
        match event {
            AgentEvent::ToolUse { id, name, input } => {
                self.calls.extend(Call::of(id, name, input, sub));
            }
            AgentEvent::ToolResult { tool_use_id, .. } => {
                self.calls.retain(|call| !call.is(tool_use_id, sub));
            }
            AgentEvent::PermissionRequest {
                request_id,
                tool_name,
                input,
                ..
            } => self.asks.extend(Ask::of(request_id, tool_name, input)),
            AgentEvent::PermissionAnswered {
                request_id,
                allowed,
                ..
            } => self.answered(request_id, *allowed),
            AgentEvent::PermissionWithdrawn { request_id } => self.answered(request_id, false),
            AgentEvent::TurnDone { .. } if !sub => {
                self.calls.retain(|call| call.sub);
                self.asks.clear();
            }
            AgentEvent::Exited { .. } => *self = Self::default(),
            _ => {}
        }
    }

    /// Notes what became of asking the user about request `request`.
    fn answered(&mut self, request: &str, allowed: bool) {
        self.asks.retain(|ask| allowed || ask.request != request);
        let asked = self.asks.iter_mut().find(|ask| ask.request == request);
        if let Some(ask) = asked {
            ask.allowed = true;
        }
    }

    /// What a call for `called` is, as [`OwnCalls::claim`] says.
    fn claim(&mut self, called: &Called, allowed_first: bool) -> Claim {
        let shared = self
            .calls
            .iter()
            .any(|call| call.sub && call.called == *called);
        if !shared && !self.may_run(called, allowed_first) {
            return Claim::Unseen;
        }
        let own = self
            .calls
            .iter_mut()
            .find(|call| !call.sub && !call.used && call.called == *called);
        let found = own.is_some();
        if let Some(own) = own {
            own.used = true;
            let allowed = self.asks.iter().position(|ask| ask.called == *called);
            allowed.map(|at| self.asks.remove(at));
        }
        match (shared, found) {
            (true, _) => Claim::Shared,
            (false, true) => Claim::Own,
            (false, false) => Claim::Unseen,
        }
    }

    /// Whether a call for `called` can be running by now: not while the user is asked about
    /// one, and with `allowed_first` only once they allowed one.
    fn may_run(&self, called: &Called, allowed_first: bool) -> bool {
        let mut asked = self.asks.iter().filter(|ask| ask.called == *called);
        let allowed = asked.clone().next().is_some() || !allowed_first;
        allowed && asked.all(|ask| ask.allowed)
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

impl Ask {
    /// Request `request` for the use of tool `name` with `input`, if that is a decision.
    fn of(request: &str, name: &str, input: &Value) -> Option<Self> {
        let called = Called::of(name, input);
        Some(Self {
            request: request.to_string(),
            called: called.filter(|called| matches!(called, Called::Decide { .. }))?,
            allowed: false,
        })
    }
}

impl Called {
    /// What a tool call is for, if it is one of Swarmed's that matters.
    fn of(name: &str, input: &Value) -> Option<Self> {
        if let Some(read) = arguments(READ_SESSION, name, input) {
            return Some(Self::Read(read.get("session_id")?.as_i64()?));
        }
        Self::decision(arguments(SEND_MESSAGE, name, input)?)
    }

    /// The decision a call of `send_message` with `arguments` makes, if it makes one.
    pub(crate) fn decision(arguments: &Value) -> Option<Self> {
        Some(Self::Decide {
            session: arguments.get("session_id")?.as_i64()?,
            said: deciding::said(arguments)?,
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
/// `.` between them and perhaps `mcp` before: `mcp__swarmed__read_session`,
/// `mcp.swarmed.read_session`, `swarmed_read_session`. Anything else before them is another
/// server's name, one that only ends as Swarmed's does.
fn names(tool: &str, name: &str) -> bool {
    let Some(before) = name.strip_suffix(tool) else {
        return false;
    };
    if !before.ends_with(SEPARATORS) {
        return false;
    }
    let server = before.trim_end_matches(SEPARATORS);
    let Some(prefix) = server.strip_suffix(SERVER_NAME) else {
        return false;
    };
    let of_mcp = prefix.strip_prefix("mcp").filter(|rest| !rest.is_empty());
    of_mcp
        .unwrap_or(prefix)
        .trim_start_matches(SEPARATORS)
        .is_empty()
}

impl Core {
    /// Whether the call for `called` that the core is answering for session `from` is that
    /// session's own agent's. The tool server says only which session called, so a sub-agent's
    /// call, or a script's, would come the same way; the agent's events tell them apart (this
    /// module's doc says how). Accounted for by the agent's own call for the same, under way
    /// and not yet used, it is; while a sub-agent's is under way, or no event accounts for it
    /// within [`SEEN_WITHIN`], it is not. With `allowed_first`, nor is one the user did not
    /// allow before. Not for an agent that runs elsewhere, or no longer runs, which tells this
    /// process of no calls.
    pub(crate) async fn called_by_own_agent(
        &self,
        from: i64,
        called: &Called,
        allowed_first: bool,
    ) -> bool {
        if !self.live.is_running(from) {
            return false;
        }
        let until = tokio::time::Instant::now() + SEEN_WITHIN;
        loop {
            match self.live.own_calls.claim(from, called, allowed_first) {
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

    fn turn_done() -> AgentEvent {
        AgentEvent::TurnDone {
            is_error: false,
            result: None,
            cost_usd: None,
            duration_ms: None,
            tokens: None,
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
        assert_eq!(reads("mcp__x_swarmed__read_session", &read), None);
        assert_eq!(reads("mcpswarmed__read_session", &read), None);
        assert_eq!(reads("mcp__other__read_session", &read), None);
        assert_eq!(reads("mcp__swarmed__list_sessions", &read), None);
        assert_eq!(reads("read_session", &read), None);
        assert_eq!(reads("mcp__swarmed__read_session", &json!({})), None);
        let elsewhere = json!({ "server": "other", "tool": "read_session", "arguments": read });
        assert_eq!(reads("mcp.other.read_session", &elsewhere), None);
    }

    /// The call of `send_message` to session 7 that decides as `said` says, and what it is for.
    fn decision(said: Value) -> (AgentEvent, Called) {
        let mut input = said;
        input["session_id"] = json!(7);
        let called = Called::decision(&input).expect("decides");
        (call("a", "mcp__swarmed__send_message", input), called)
    }

    #[test]
    fn a_message_that_decides_is_known_and_any_other_does_not_matter() {
        let decides = json!({ "session_id": 7, "request": "r1", "decision": "allow" });
        let called = Some(Called::Decide {
            session: 7,
            said: json!({ "request": "r1", "decision": "allow" }),
        });
        assert_eq!(Called::of("mcp__swarmed__send_message", &decides), called);
        let codex = json!({ "server": "swarmed", "tool": "send_message", "arguments": decides });
        assert_eq!(Called::of("Send a message", &codex), called);
        let plain = json!({ "session_id": 7, "text": "hello" });
        assert_eq!(Called::of("mcp__swarmed__send_message", &plain), None);
        assert_eq!(Called::of("mcp__other__send_message", &decides), None);
        assert_eq!(Called::of("mcp__my_swarmed__send_message", &decides), None);
    }

    #[test]
    fn a_decision_is_accounted_for_only_by_a_call_that_says_all_of_the_same() {
        let calls = OwnCalls::default();
        let refuses = json!({ "request": "r1", "decision": "refuse", "text": "Smaller." });
        let (made, refusal) = decision(refuses);
        calls.follow(1, &made);
        for other in [
            json!({ "request": "r2", "decision": "refuse", "text": "Smaller." }),
            json!({ "request": "r1", "decision": "allow", "text": "Smaller." }),
            json!({ "request": "r1", "decision": "refuse", "text": "Delete it." }),
            json!({ "request": "r1", "decision": "allow" }),
            json!({ "request": "r1", "answers": ["Yes"] }),
        ] {
            let (_, other) = decision(other);
            assert_eq!(calls.claim(1, &other, false), Claim::Unseen, "{other:?}");
        }
        // What is left out and what is given as nothing say the same.
        let same = json!({ "request": "r1", "decision": "refuse", "text": "Smaller.",
                           "answers": null });
        assert_eq!(decision(same).1, refusal);
        assert_eq!(calls.claim(1, &refusal, false), Claim::Own);
        assert_eq!(calls.claim(1, &refusal, false), Claim::Unseen, "used up");
    }

    #[test]
    fn a_decision_the_user_is_asked_about_counts_only_once_they_allow_it() {
        let calls = OwnCalls::default();
        let (made, called) = decision(json!({ "request": "r1", "decision": "allow" }));
        let AgentEvent::ToolUse { name, input, .. } = made.clone() else {
            unreachable!("a call");
        };
        let asks = |request: &str| AgentEvent::PermissionRequest {
            request_id: request.to_string(),
            tool_name: name.clone(),
            input: input.clone(),
            description: None,
            mcp_call: None,
        };
        let answers = |request: &str, allowed: bool| AgentEvent::PermissionAnswered {
            request_id: request.to_string(),
            allowed,
            by_session: None,
        };
        // In Auto nobody is asked, and nothing need be allowed; in Ask it must be.
        calls.follow(1, &made);
        assert_eq!(calls.claim(1, &called, true), Claim::Unseen);
        // While they are asked it counts in neither, as when the supervision changed meanwhile.
        calls.follow(1, &asks("p1"));
        for allowed_first in [true, false] {
            assert_eq!(calls.claim(1, &called, allowed_first), Claim::Unseen);
        }
        calls.follow(1, &answers("p1", true));
        assert_eq!(calls.claim(1, &called, true), Claim::Own);
        // What they allowed once is used up by the one call.
        calls.follow(1, &made);
        assert_eq!(calls.claim(1, &called, true), Claim::Unseen);
        // Refused, or taken back, it allows nothing, and the turn's end forgets it.
        for ends in [
            answers("p2", false),
            AgentEvent::PermissionWithdrawn {
                request_id: "p2".to_string(),
            },
        ] {
            calls.follow(1, &asks("p2"));
            calls.follow(1, &ends);
            assert_eq!(calls.claim(1, &called, true), Claim::Unseen);
        }
        calls.follow(1, &asks("p3"));
        calls.follow(1, &answers("p3", true));
        calls.follow(1, &turn_done());
        calls.follow(1, &made);
        assert_eq!(calls.claim(1, &called, true), Claim::Unseen);
        assert_eq!(calls.claim(1, &called, false), Claim::Own);
    }

    #[test]
    fn one_call_of_the_agents_own_accounts_for_one_hand_over() {
        let calls = OwnCalls::default();
        assert_eq!(calls.claim(1, &Called::Read(7), false), Claim::Unseen);
        let name = "mcp__swarmed__read_session";
        calls.follow(1, &call("a", name, json!({ "session_id": 7 })));
        calls.follow(1, &call("b", "Bash", json!({ "command": "ls" })));
        assert_eq!(calls.claim(1, &Called::Read(8), false), Claim::Unseen);
        assert_eq!(calls.claim(2, &Called::Read(7), false), Claim::Unseen);
        assert_eq!(calls.claim(1, &Called::Read(7), false), Claim::Own);
        assert_eq!(calls.claim(1, &Called::Read(7), false), Claim::Unseen);
        // Two calls at once, two hand-overs; a result or the turn's end ends a call.
        calls.follow(1, &call("c", name, json!({ "session_id": 7 })));
        calls.follow(1, &call("d", name, json!({ "session_id": 7 })));
        calls.follow(1, &result("c"));
        assert_eq!(calls.claim(1, &Called::Read(7), false), Claim::Own);
        calls.follow(1, &call("e", name, json!({ "session_id": 7 })));
        calls.follow(1, &turn_done());
        assert_eq!(calls.claim(1, &Called::Read(7), false), Claim::Unseen);
    }

    #[test]
    fn a_sub_agents_call_on_the_same_session_leaves_it_to_neither() {
        let calls = OwnCalls::default();
        let name = "mcp__swarmed__read_session";
        calls.follow(1, &of_sub(call("s", name, json!({ "session_id": 7 }))));
        assert_eq!(calls.claim(1, &Called::Read(7), false), Claim::Shared);
        // With the agent's own under way too, neither; and that one is used up.
        calls.follow(1, &call("a", name, json!({ "session_id": 7 })));
        assert_eq!(calls.claim(1, &Called::Read(7), false), Claim::Shared);
        calls.follow(1, &of_sub(result("s")));
        assert_eq!(calls.claim(1, &Called::Read(7), false), Claim::Unseen);
        // A sub-agent's result does not end the agent's own call of the same id, nor the
        // reverse; the agent's going ends everything.
        calls.follow(1, &call("x", name, json!({ "session_id": 7 })));
        calls.follow(1, &of_sub(call("x", name, json!({ "session_id": 8 }))));
        calls.follow(1, &of_sub(result("x")));
        assert_eq!(calls.claim(1, &Called::Read(8), false), Claim::Unseen);
        calls.follow(
            1,
            &AgentEvent::Exited {
                code: None,
                stderr: String::new(),
                signal: None,
            },
        );
        assert_eq!(calls.claim(1, &Called::Read(7), false), Claim::Unseen);
    }
}
