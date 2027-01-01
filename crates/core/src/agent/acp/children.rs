//! The sub-agents of an ACP agent: sessions of their own that it starts for parts of its work.
//!
//! Four shapes are read. The protocol's own, still unstable, which Codex sends to a client
//! that declares `subagents`: a `subagent_update` on the agent's session announces a child
//! session and says how its work stands, and the child's own updates and permission requests
//! come under the child's session id. OpenCode's, to a client that declares
//! `opencode/child-session-updates` in its `_meta`: `opencode/session/child_update`
//! notifications carry a child's status and its updates. Without that, what a child does
//! during the turn that started it comes on the agent's own stream, marked as the child's.
//! Cursor's, to a client that declares `subagents` in its `_meta`: its "Task: ..." call starts
//! one, a `subagent_spawned` update on the agent's session names the child's session and that
//! call, the child's updates come under the child's session id, and a `subagent_state_update`
//! says how its run ended (`completed`, `failed`, `cancelled`, or `disconnected` when Cursor
//! lost it). A child set to work again gets a session id of its own. Cursor cancels only its
//! own sessions, so its sub-agents cannot be stopped apart, and its `cursor/task` request,
//! which only sums up a run that ended, is not needed. And Grok Build's, below.
//!
//! A sub-agent is shown as Claude Code's are: by the call that started it, with its events
//! filed under that call, and reported at work in the background from when its agent says it
//! runs to when it says it is done. Codex does not show the call that starts one, so one is
//! made up for it. A sub-agent that is set to work again is shown again, by a call of its own.
//! Antigravity tells of no sub-agents in any of these shapes, so its are plain tool calls.
//!
//! Grok Build starts one with its `spawn_subagent` call, with a `prompt` in its input. Then
//! `_x.ai/session_notification`s on the agent's own session say `subagent_spawned`, with the
//! child's session id, the call's description and the child's type, and later
//! `subagent_finished`, with how it ended and what it handed back; the child's own updates come
//! under its session id in between. One run in the background (`background` or
//! `run_in_background` in the call's input) ends its call at once, before `subagent_spawned`,
//! and names the sub-agent only in its text. So such a starter of Grok's is tied only once its
//! call has ended: it is kept apart from OpenCode's, whose tying would change otherwise, a few
//! at most, until a `subagent_spawned` with its description takes it, in the order they came,
//! or the user's next message is sent (`subagent_spawned` comes within its call's turn, and one
//! kept longer, such as a refused spawn Grok ended `completed`, would take a later sub-agent).
//! One run in the foreground holds its call open until it is done, and is tied to it while
//! open; its run ends with that call, if `subagent_finished` did not end it first. A call that
//! sets one to work again names it by `task_id` or `resume_from`; failing that, as Grok may
//! resume one under a new session, it is tied by its description, last of all. The sub-agent is
//! followed from those notices: listed, opened, and reported at work from `subagent_spawned` to
//! `subagent_finished`, with what Grok says it handed back in place of what it said last.
//! Swarmed cannot stop one. Only sub-agents of the agent's own session are followed: one that a
//! sub-agent starts stays a plain call in that sub-agent's conversation. When one in the
//! background is done, Grok takes it up in a turn of its own (`will_wake`), at once or after
//! the user's turn under way, and that turn ends when Grok says so, as for its background
//! commands (`on_notice`).
//!
//! Seen with Grok Build 1.0.92: one in the background, whose call ended `completed` a
//! millisecond or two before `subagent_spawned`, and whose first update came 70 to 150 ms after
//! it, never before (one before it would be dropped, as from a session nobody announced);
//! one that finished before the turn that started it was over, taken up by Grok as soon as it
//! was; one in the foreground, with `subagent_spawned`, then `subagent_finished` with
//! `will_wake: false`, before its call ended with what it handed back (`SubagentCompleted`),
//! and no turn of Grok's own after it; and `subagent_finished` saying `completed` with its
//! `output`, or `failed` with an `error` and no `output`. Seen with 1.0.92 and 1.0.122, with a
//! stand-in model and without a sign-in: a sub-agent's request for permission came on the
//! agent's own session and named the sub-agent's as `x.ai/requestingSessionId` in its tool
//! call's `_meta`, where a request of Grok's own names its own session. The request's own
//! `_meta`, never seen to hold it, is still read. Not tried: a spawn that is refused; one set
//! to work again (what one in the foreground hands back says to continue it with
//! `resume_from`); one in the foreground whose call ended without `subagent_finished`;
//! `cancelled`; and whether `_x.ai/subagent/cancel` (`{subagentId}`) stops a running one: Grok
//! answers it for an unknown id, and Swarmed sends it nothing.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::{Voice, str_of};
use crate::agent::{AgentEvent, BackgroundState};

/// The name a call that starts a sub-agent is shown by, which front ends know it by.
pub(super) const STARTING_TOOL: &str = "Agent";
/// The `_meta` key OpenCode marks a child session's updates and requests with.
const CHILD_META: &str = "opencode/child-session";
/// OpenCode's names for its tool that starts a sub-agent: the newer, then the older.
const OPENCODE_TOOLS: [&str; 2] = ["subagent", "task"];
/// What Cursor names its tool that starts a sub-agent, among that call's arguments.
const CURSOR_TOOL: &str = "task";
/// Grok Build's name for its tool that starts a sub-agent.
const GROK_TOOL: &str = "spawn_subagent";
/// The `_meta` key Grok Build names a tool call's tool under.
const GROK_TOOL_META: &str = "x.ai/tool";
/// The key Grok Build names the session a request on the agent's own comes from with, in the
/// `_meta` of the request's tool call.
const REQUESTING_META: &str = "x.ai/requestingSessionId";
/// How many of Grok Build's starters whose calls ended are kept for the sub-agents they start.
const KEPT: usize = 8;
/// What a call made up for a sub-agent answers: the call that started it returned at once.
const STARTED: &str = "Started; it works in the background.";

/// How a sub-agent's work stands, as its agent says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Work {
    /// It is at work, or waits on the user.
    Running,
    /// It is done, and how: with what it ended with, where its agent says, such as the error
    /// it failed on or what it handed back.
    Ended(BackgroundState, Option<String>),
}

/// Whose way a call of the agent's own starts a sub-agent, which says how long it waits for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Starts {
    /// OpenCode's: its call names the sub-agent as it ends, if nothing tied the two before.
    OpenCode,
    /// Grok Build's: its call ends at once in the background, before anything names the
    /// sub-agent, and is kept; in the foreground it is open until the sub-agent is done.
    Grok,
    /// Cursor's: `subagent_spawned` names its call, which the sub-agent is tied to by that.
    Cursor,
}

/// How the agent tells of a sub-agent, which says what can be reported of it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Told {
    /// Only by what it does, on the agent's own stream: nothing says when it starts or ends.
    #[default]
    ByWhatItDoes,
    /// In notifications or updates of the agent's own that say when it starts and ends, which
    /// nothing it offers stops: OpenCode's, Grok Build's, and Cursor's.
    InNotices,
    /// As the protocol has it, which says when it starts and ends, and stops what it does
    /// when its session is cancelled.
    ByTheProtocol,
}

/// Where a sub-agent's work stands.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Run {
    /// No run of it is under way.
    #[default]
    Idle,
    /// Its agent said a run of it started, which is not shown yet: Codex says what a
    /// sub-agent was asked just after, and the call that shows the run shows that too.
    Due,
    /// A run of it is under way, and shown.
    Running,
}

/// One sub-agent.
#[derive(Debug, Default)]
struct Child {
    /// What it is called, in its agent's words.
    title: String,
    /// What it is there for, in its agent's words: Codex names its role.
    role: String,
    /// What it has said and done and not yet passed on.
    voice: Voice,
    /// What it was last asked and has not been shown with yet.
    prompt: Option<String>,
    /// The call its events are filed under: the one its latest run is shown by.
    call: Option<String>,
    /// A call of the agent's that starts its next run, known before that run starts.
    next: Option<String>,
    /// Where its work stands.
    run: Run,
    /// How many runs it has had.
    runs: u32,
    /// How its agent tells of it.
    told: Told,
    /// Whether its run under way ends as the call it is shown by does, if nothing ended it
    /// before: Grok Build's in the foreground, whose `subagent_finished` may never come.
    ends_with_call: bool,
}

impl Child {
    fn running(&self) -> bool {
        self.run == Run::Running
    }

    /// Whether its agent says when its runs start and end, so that they are reported.
    fn reported(&self) -> bool {
        self.told != Told::ByWhatItDoes
    }

    /// Whether it can be stopped on its own, by cancelling its session.
    fn cancellable(&self) -> bool {
        self.told == Told::ByTheProtocol
    }

    /// What it is shown by: its title, or failing that its role.
    fn name(&self) -> &str {
        if self.title.is_empty() {
            &self.role
        } else {
            &self.title
        }
    }
}

/// A call of the agent's that starts a sub-agent and is not yet tied to one.
#[derive(Debug)]
struct Starter {
    call: String,
    /// What the sub-agent is to do, which OpenCode also titles the sub-agent with, and Grok
    /// Build describes it by.
    description: String,
    /// The sub-agent it sets to work again, if it names one: OpenCode by `sessionID`, Grok Build
    /// by `task_id` or `resume_from` (what a sub-agent of its hands back says to use), as the
    /// frame the call is announced with says.
    continues: Option<String>,
    starts: Starts,
    /// Whether it runs its sub-agent in the background, as Grok Build's says by `background` or
    /// `run_in_background`.
    background: bool,
}

impl Starter {
    /// Whether it is a call of Grok Build's that runs its sub-agent in the background: Grok
    /// spawns that sub-agent only once the call has ended, so it is not tied while open.
    fn spawns_once_ended(&self) -> bool {
        self.starts == Starts::Grok && self.background
    }
}

/// The call of the agent's that a run of a sub-agent is tied to.
#[derive(Debug)]
struct Tie {
    call: String,
    /// Whether the run ends as the call does: one Grok Build runs in the foreground.
    ends_with_call: bool,
}

/// Every sub-agent of a conversation, by its session id.
#[derive(Debug, Default)]
pub(super) struct Children {
    by_session: HashMap<String, Child>,
    starters: Vec<Starter>,
    /// Grok Build's starters whose calls ended before the sub-agents they start were heard
    /// of, oldest first, until the user's next message: apart from `starters`, so that
    /// OpenCode's are tied as they were.
    kept: Vec<Starter>,
}

impl Children {
    /// What sub-agent `child` has said and done and not yet passed on.
    pub(super) fn voice(&mut self, child: &str) -> Option<&mut Voice> {
        self.by_session.get_mut(child).map(|one| &mut one.voice)
    }

    /// The call sub-agent `child`'s events are filed under, once it has one.
    pub(super) fn call_of(&self, child: &str) -> Option<&str> {
        self.by_session.get(child)?.call.as_deref()
    }

    /// What sub-agent `child` is titled, in its agent's words.
    pub(super) fn title(&self, child: &str) -> Option<String> {
        Some(self.by_session.get(child)?.title.clone())
    }

    /// Passes on what every sub-agent has said since it last moved on: nothing it says after
    /// this belongs with what came before.
    pub(super) fn flush_all(&mut self) -> Vec<AgentEvent> {
        let children: Vec<String> = self.by_session.keys().cloned().collect();
        children
            .iter()
            .filter_map(|child| self.flush(child))
            .collect()
    }

    /// Whether `child` is a sub-agent heard of.
    pub(super) fn knows(&self, child: &str) -> bool {
        self.by_session.contains_key(child)
    }

    /// What a request sub-agent `child` makes of the user says about who asks.
    pub(super) fn asked_by(&self, child: &str) -> Option<String> {
        let name = self.by_session.get(child)?.name();
        Some(if name.is_empty() {
            "Asked by a sub-agent".to_string()
        } else {
            format!("Asked by the sub-agent {name}")
        })
    }

    /// The session of the sub-agent a report of work in the background is about, if it runs
    /// and can be stopped: `task_id` is the call its run is shown by.
    pub(super) fn to_stop(&self, task_id: &str) -> Option<&str> {
        let stoppable = |one: &Child| {
            one.running() && one.cancellable() && one.call.as_deref() == Some(task_id)
        };
        self.by_session
            .iter()
            .find(|(_, one)| stoppable(one))
            .map(|(session, _)| session.as_str())
    }

    /// Takes in a `subagent_update`, the protocol's word on a sub-agent: that it exists, what
    /// it is called, and how its work stands.
    pub(super) fn update(&mut self, update: &Value) -> Vec<AgentEvent> {
        let Some(child) = str_of(update, "sessionId") else {
            return vec![];
        };
        let one = self.by_session.entry(child.to_string()).or_default();
        // A run its agent cannot stop at the moment it is asked to is left as it is.
        one.told = Told::ByTheProtocol;
        if let Some(title) = str_of(update, "title") {
            one.title = title.to_string();
        }
        if let Some(role) = str_of(update, "description") {
            one.role = role.to_string();
        }
        let Some(state) = update.get("state").filter(|state| !state.is_null()) else {
            return vec![];
        };
        let work = match str_of(state, "state").unwrap_or_default() {
            "running" | "requires_action" if !one.running() && one.prompt.is_none() => {
                // Shown once it is known what it was asked, or once it does something.
                one.run = Run::Due;
                return vec![];
            }
            "running" | "requires_action" => Work::Running,
            "idle" => ended_as(state),
            // It can no longer be followed: closed, put away, or out of reach.
            "unknown" => Work::Ended(BackgroundState::Stopped, None),
            _ => return vec![],
        };
        // A run that ends before it was shown is shown all the same.
        let mut events = if one.run == Run::Due {
            self.start_run(child)
        } else {
            vec![]
        };
        events.extend(self.work(child, &work));
        events
    }

    /// Takes in what Cursor says of a sub-agent on the agent's own session: that a run of it
    /// started under the session it names, by the call of the agent's it names, or how that
    /// run ended.
    pub(super) fn cursor(&mut self, update: &Value) -> Vec<AgentEvent> {
        let Some(child) = str_of(update, "subagentSessionId") else {
            return vec![];
        };
        if str_of(update, "sessionUpdate") == Some("subagent_spawned") {
            let call = update
                .pointer("/_meta/cursor/toolCallId")
                .and_then(Value::as_str);
            let kind = str_of(update, "name").unwrap_or_default();
            return self.cursor_spawned(child, call, kind);
        }
        let work = match str_of(update, "state").unwrap_or_default() {
            "completed" => Work::Ended(BackgroundState::Completed, None),
            "failed" => Work::Ended(BackgroundState::Failed, None),
            "cancelled" | "disconnected" => Work::Ended(BackgroundState::Stopped, None),
            _ => return vec![],
        };
        self.work(child, &work)
    }

    /// Starts a run of Cursor's sub-agent `child`, of the `kind` it names, by `call` of the
    /// agent's own. It is titled by what that call set out to do, as Claude Code's are, else by
    /// its kind.
    fn cursor_spawned(&mut self, child: &str, call: Option<&str>, kind: &str) -> Vec<AgentEvent> {
        let started = |starter: &&Starter| Some(starter.call.as_str()) == call;
        let described = self.starters.iter().find(started);
        let title = described.map(|starter| starter.description.clone());
        let one = self.by_session.entry(child.to_string()).or_default();
        one.told = one.told.max(Told::InNotices);
        one.role = kind.to_string();
        one.title = title.unwrap_or_default();
        if !one.running() {
            one.next = call.map(String::from);
        }
        self.work(child, &Work::Running)
    }

    /// What the agent's own call `call` hands back, where Cursor's says only how long the
    /// sub-agent it started took: what that sub-agent ended its run with, or for one left at
    /// work in the background, that it is. `None` for any call that started no sub-agent.
    pub(super) fn handed_back(&self, call: &str, update: &Value) -> Option<String> {
        let child = self
            .by_session
            .values()
            .find(|one| one.call.as_deref() == Some(call));
        let started = self.starters.iter().any(|starter| starter.call == call);
        if child.is_none() && !started {
            return None;
        }
        let background = update.pointer("/rawOutput/isBackground")?.as_bool()?;
        if background {
            return Some(STARTED.to_string());
        }
        let said = child.map(|one| [&one.voice.said, &one.voice.text])?;
        said.into_iter().find(|said| !said.is_empty()).cloned()
    }

    /// Takes in what OpenCode says of a sub-agent's work: `created`, `running`, `completed`,
    /// `failed` or `interrupted`, with the error it failed on.
    pub(super) fn status(&mut self, child: &str, title: &str, params: &Value) -> Vec<AgentEvent> {
        let mut events = self.follow_noticed(child, title);
        let work = match str_of(params, "status").unwrap_or_default() {
            "created" | "running" => Work::Running,
            "completed" => Work::Ended(BackgroundState::Completed, None),
            "interrupted" => Work::Ended(BackgroundState::Stopped, None),
            "failed" => {
                let error = params.pointer("/error/message").and_then(Value::as_str);
                Work::Ended(BackgroundState::Failed, error.map(String::from))
            }
            _ => return events,
        };
        events.extend(self.work(child, &work));
        events
    }

    /// Takes in Grok Build's `subagent_spawned`: a run of the sub-agent it names starts, shown
    /// by the call that set out to do what it describes, or that continues it.
    pub(super) fn spawned(&mut self, update: &Value) -> Vec<AgentEvent> {
        let Some(child) = noticed(update) else {
            return vec![];
        };
        let one = self.by_session.entry(child.to_string()).or_default();
        // Before its run starts, which is tied to a call by what it is titled.
        if let Some(title) = str_of(update, "description").filter(|title| !title.is_empty()) {
            one.title = title.to_string();
        }
        if let Some(role) = str_of(update, "subagent_type") {
            one.role = role.to_string();
        }
        let mut events = self.follow_as(child, None, Told::InNotices);
        // One followed before, and set to work again, starts its next run here.
        events.extend(self.work(child, &Work::Running));
        events
    }

    /// Takes in Grok Build's `subagent_finished`: the run of the sub-agent it names ends, as
    /// it says, with what it handed back or the error it ended on.
    pub(super) fn finished(&mut self, update: &Value) -> Vec<AgentEvent> {
        let Some(child) = noticed(update) else {
            return vec![];
        };
        self.work(child, &finished_as(update))
    }

    /// Makes sure sub-agent `child` is known and has a call to file its events under, which
    /// starts a run of it if it has none: what it does says it is at work.
    pub(super) fn follow(&mut self, child: &str, title: Option<&str>) -> Vec<AgentEvent> {
        self.follow_as(child, title, Told::ByWhatItDoes)
    }

    /// Follows sub-agent `child`, as [`Self::follow`] does, from OpenCode's notifications.
    pub(super) fn follow_noticed(&mut self, child: &str, title: &str) -> Vec<AgentEvent> {
        self.follow_as(child, Some(title), Told::InNotices)
    }

    fn follow_as(&mut self, child: &str, title: Option<&str>, told: Told) -> Vec<AgentEvent> {
        let one = self.by_session.entry(child.to_string()).or_default();
        one.told = one.told.max(told);
        if let Some(title) = title.filter(|title| one.title.is_empty() && !title.is_empty()) {
            one.title = title.to_string();
        }
        if one.call.is_some() && one.run != Run::Due {
            return vec![];
        }
        self.start_run(child)
    }

    /// Notes that the agent itself called `call`, a tool that starts a sub-agent `starts`'s
    /// way, with `input`.
    pub(super) fn starting(&mut self, call: &str, input: &Value, starts: Starts) {
        let flag = |key: &str| input.get(key).and_then(Value::as_bool);
        self.starters.push(Starter {
            call: call.to_string(),
            description: str_of(input, "description").unwrap_or_default().to_string(),
            continues: str_of(input, "sessionID")
                .or_else(|| str_of(input, "task_id"))
                .or_else(|| str_of(input, "resume_from"))
                .map(String::from),
            starts,
            background: flag("background")
                .or_else(|| flag("run_in_background"))
                .unwrap_or(false),
        });
    }

    /// Notes that the user's next message is sent: a call of Grok Build's kept from before
    /// started no sub-agent still to come, as `subagent_spawned` comes within its call's turn.
    /// One that Grok ended `completed` without starting one would take a later one otherwise.
    pub(super) fn prompted(&mut self) {
        self.kept.clear();
    }

    /// Takes in the end of the agent's own call `call`, and passes on what follows from it: the
    /// end of a run of Grok Build's in the foreground that it showed and that still runs.
    pub(super) fn answered(&mut self, call: &str, update: &Value) -> Vec<AgentEvent> {
        self.answered_untied(call, update);
        let ends =
            |one: &Child| one.running() && one.ends_with_call && one.call.as_deref() == Some(call);
        let child = self.by_session.iter().find(|(_, one)| ends(one));
        let Some(child) = child.map(|(child, _)| child.clone()) else {
            return vec![];
        };
        self.work(&child, &call_ended_as(update))
    }

    /// Takes in the end of the agent's own call `call`, if it started a sub-agent and is not
    /// yet tied to one: OpenCode's names it, and that ties the two. One of Grok Build's names
    /// none, and is kept for the sub-agent it started, if it did.
    fn answered_untied(&mut self, call: &str, update: &Value) {
        let Some(at) = self.starters.iter().position(|one| one.call == call) else {
            return;
        };
        let starter = self.starters.remove(at);
        let named = update.pointer("/rawOutput/metadata/sessionID");
        let Some(child) = named.and_then(Value::as_str) else {
            return self.keep(starter, update);
        };
        let one = self.by_session.entry(child.to_string()).or_default();
        if !one.running() {
            one.next = Some(call.to_string());
        }
    }

    /// Keeps `starter` for the sub-agent it started, if it is one of Grok Build's and its call
    /// ended as `update` says, `completed`: one that failed, refused, started none. The oldest
    /// goes past `KEPT`, or a sub-agent that never came would hold its starter for good.
    fn keep(&mut self, starter: Starter, update: &Value) {
        if starter.starts != Starts::Grok || str_of(update, "status") != Some("completed") {
            return;
        }
        if self.kept.len() >= KEPT {
            self.kept.remove(0);
        }
        self.kept.push(starter);
    }

    /// Takes in a message the agent sent one of its sub-agents, as Codex tells it: shown with
    /// the call of the run it starts. What one is told while at work is not shown: a front end
    /// shows a sub-agent's conversation as its own words alone.
    pub(super) fn message(&mut self, update: &Value) -> Vec<AgentEvent> {
        let to = str_of(update, "recipientSessionId").unwrap_or_default();
        let Some(one) = self.by_session.get_mut(to) else {
            return vec![];
        };
        let blocks = update.get("content").and_then(Value::as_array);
        let texts: Vec<&str> = blocks
            .into_iter()
            .flatten()
            .filter_map(|block| str_of(block, "text"))
            .collect();
        if texts.is_empty() {
            return vec![];
        }
        if one.running() {
            return vec![];
        }
        one.prompt = Some(texts.join("\n"));
        if one.run == Run::Due {
            return self.start_run(to);
        }
        vec![]
    }

    /// Passes on what sub-agent `child` has said since it last moved on, filed under its call.
    pub(super) fn flush(&mut self, child: &str) -> Option<AgentEvent> {
        let one = self.by_session.get_mut(child)?;
        let call = one.call.clone()?;
        let text = one.voice.take_text()?;
        Some(sub(&call, AgentEvent::Text { text }))
    }

    /// What follows from sub-agent `child`'s work standing as `work` now: a run that starts or
    /// one that ends, with the call it is shown by and the reports of it.
    fn work(&mut self, child: &str, work: &Work) -> Vec<AgentEvent> {
        let running = self.by_session.get(child).is_some_and(Child::running);
        match work {
            Work::Running if !running => self.start_run(child),
            Work::Ended(state, error) if running => self.end_run(child, *state, error.clone()),
            _ => vec![],
        }
    }

    /// Starts a run of sub-agent `child`: tied to the agent's own call that started it, if
    /// one did, else to one made up for it, which is shown as having returned at once.
    fn start_run(&mut self, child: &str) -> Vec<AgentEvent> {
        let tied = self.tie(child);
        let Some(one) = self.by_session.get_mut(child) else {
            return vec![];
        };
        if one.running() {
            return vec![];
        }
        one.run = Run::Running;
        one.runs += 1;
        // What the run before it said last is not what this one hands back.
        one.voice.said.clear();
        one.ends_with_call = tied.as_ref().is_some_and(|tie| tie.ends_with_call);
        let (call, mut events) = match tied {
            Some(tie) => (tie.call, vec![]),
            None => made_up(child, one),
        };
        one.call = Some(call.clone());
        if one.reported() {
            events.push(report(one, &call, BackgroundState::Running, None));
        }
        events
    }

    /// The agent's own call that starts sub-agent `child`'s next run, if there is one: the one
    /// its end named it in, else one that says it continues it, else one that set out to do
    /// what it is titled with, else, last, one of Grok Build's that set out to do that and
    /// continues another, as Grok may resume a sub-agent under a new session. Calls still open
    /// come before those of Grok Build's that ended, and the first that fits is taken, so that
    /// sub-agents alike are tied in the order they came.
    fn tie(&mut self, child: &str) -> Option<Tie> {
        let one = self.by_session.get_mut(child)?;
        if let Some(call) = one.next.take() {
            return Some(Tie {
                call,
                ends_with_call: false,
            });
        }
        let title = one.title.clone();
        let continues = |starter: &Starter| starter.continues.as_deref() == Some(child);
        let titled =
            |starter: &Starter| starter.continues.is_none() && starter.description == title;
        let resumed =
            |starter: &Starter| starter.starts == Starts::Grok && starter.description == title;
        self.take_open(continues)
            .or_else(|| self.take_kept(continues))
            .or_else(|| self.take_open(titled))
            .or_else(|| self.take_kept(titled))
            .or_else(|| self.take_open(resumed))
            .or_else(|| self.take_kept(resumed))
    }

    /// The first call still open that `fits`, taken out, but for one of Grok Build's that runs
    /// its sub-agent in the background. A run tied to one of Grok's, in the foreground, ends as
    /// its call does.
    fn take_open(&mut self, fits: impl Fn(&Starter) -> bool) -> Option<Tie> {
        let open = |starter: &Starter| !starter.spawns_once_ended() && fits(starter);
        let at = self.starters.iter().position(open)?;
        let starter = self.starters.remove(at);
        let ends_with_call = starter.starts == Starts::Grok;
        Some(Tie {
            call: starter.call,
            ends_with_call,
        })
    }

    /// The first call of Grok Build's kept after it ended that `fits`, taken out.
    fn take_kept(&mut self, fits: impl Fn(&Starter) -> bool) -> Option<Tie> {
        let at = self.kept.iter().position(fits)?;
        Some(Tie {
            call: self.kept.remove(at).call,
            ends_with_call: false,
        })
    }

    /// Ends the run of sub-agent `child` under way: what it hands back is what it ended with,
    /// where its agent says, else what it last said.
    fn end_run(
        &mut self,
        child: &str,
        state: BackgroundState,
        ended_with: Option<String>,
    ) -> Vec<AgentEvent> {
        let mut events: Vec<AgentEvent> = self.flush(child).into_iter().collect();
        let Some(one) = self.by_session.get_mut(child) else {
            return events;
        };
        one.run = Run::Idle;
        let Some(call) = one.call.clone().filter(|_| one.reported()) else {
            return events;
        };
        let summary =
            ended_with.or_else(|| Some(one.voice.said.clone()).filter(|said| !said.is_empty()));
        events.push(report(one, &call, state, summary));
        events
    }
}

/// A call made up to show a run of sub-agent `child`, which no call of its agent's shows, and
/// how it is shown: started, and returned at once, as its starter's own call did.
fn made_up(child: &str, one: &mut Child) -> (String, Vec<AgentEvent>) {
    let call = if one.runs == 1 {
        child.to_string()
    } else {
        format!("{child}~{}", one.runs)
    };
    let prompt = one.prompt.take().unwrap_or_default();
    let input = json!({ "description": one.name(), "subagent_type": one.role, "prompt": prompt });
    let started = AgentEvent::ToolUse {
        id: call.clone(),
        name: STARTING_TOOL.to_string(),
        input,
    };
    let returned = AgentEvent::ToolResult {
        tool_use_id: call.clone(),
        content: STARTED.to_string(),
        is_error: false,
        images: Vec::new(),
        returned: Vec::new(),
    };
    (call, vec![started, returned])
}

/// `event` filed under the sub-agent shown by `call`.
fn sub(call: &str, event: AgentEvent) -> AgentEvent {
    AgentEvent::Sub {
        parent: call.to_string(),
        event: Box::new(event),
    }
}

/// A report of sub-agent `one`'s run shown by `call`, as work in the background.
fn report(one: &Child, call: &str, state: BackgroundState, summary: Option<String>) -> AgentEvent {
    AgentEvent::Background {
        task_id: call.to_string(),
        description: one.name().to_string(),
        kind: "local_agent".to_string(),
        state,
        summary,
        tool_use_id: Some(call.to_string()),
        output_file: None,
        moved: false,
        unstoppable: !one.cancellable(),
    }
}

/// How a run ended, by why the protocol says its sub-agent is idle.
fn ended_as(state: &Value) -> Work {
    match str_of(state, "stopReason").unwrap_or_default() {
        "cancelled" => Work::Ended(BackgroundState::Stopped, None),
        "error" => {
            let said = state.pointer("/error/message").and_then(Value::as_str);
            Work::Ended(BackgroundState::Failed, said.map(String::from))
        }
        _ => Work::Ended(BackgroundState::Completed, None),
    }
}

/// How a run ended, by what Grok Build's `subagent_finished` says: with what the sub-agent
/// handed back, or the error it ended on. A status not known of ends it all the same.
fn finished_as(update: &Value) -> Work {
    let said = |key: &str| {
        str_of(update, key)
            .filter(|text| !text.is_empty())
            .map(String::from)
    };
    match str_of(update, "status").unwrap_or_default() {
        "completed" => Work::Ended(BackgroundState::Completed, said("output")),
        "cancelled" | "canceled" => Work::Ended(BackgroundState::Stopped, said("error")),
        _ => Work::Ended(
            BackgroundState::Failed,
            said("error").or_else(|| said("output")),
        ),
    }
}

/// How a run of Grok Build's in the foreground ended, by how its call did: with what the
/// sub-agent handed back, which the call's `SubagentCompleted` output holds, or with what the
/// call said as it failed.
fn call_ended_as(update: &Value) -> Work {
    if str_of(update, "status") == Some("failed") {
        return Work::Ended(BackgroundState::Failed, call_said(update));
    }
    let output = update
        .get("rawOutput")
        .filter(|output| str_of(output, "type") == Some("SubagentCompleted"));
    let handed_back = output.and_then(|output| str_of(output, "output"));
    Work::Ended(BackgroundState::Completed, handed_back.map(String::from))
}

/// What a call said as it ended, in the text of its content.
fn call_said(update: &Value) -> Option<String> {
    let blocks = update.get("content").and_then(Value::as_array)?;
    let texts: Vec<&str> = blocks
        .iter()
        .filter_map(|block| block.pointer("/content/text").and_then(Value::as_str))
        .collect();
    Some(texts.join("\n")).filter(|said| !said.is_empty())
}

/// The session of the sub-agent one of Grok Build's notices is about.
fn noticed(update: &Value) -> Option<&str> {
    str_of(update, "child_session_id").or_else(|| str_of(update, "subagent_id"))
}

/// The session Grok Build says a request on the agent's own session comes from, which may be
/// one of its sub-agents': in the request's tool call, or failing that in the request itself,
/// where it was never seen.
pub(super) fn requesting(params: &Value) -> Option<&str> {
    let places = [params.get("toolCall"), Some(params)];
    // Not a JSON pointer: the key has a `/` in it.
    let mut places = places.into_iter().flatten();
    places.find_map(|place| place.get("_meta")?.get(REQUESTING_META)?.as_str())
}

/// The sub-agent an update on the agent's own stream belongs to, by its session id and
/// title, if OpenCode marked it as one's.
pub(super) fn marked(value: &Value) -> Option<(String, String)> {
    let child = value.get("_meta")?.get(CHILD_META)?;
    let id = str_of(child, "id")?;
    let title = str_of(child, "title").unwrap_or_default();
    Some((id.to_string(), title.to_string()))
}

/// `update` without what OpenCode puts before a sub-agent's tool call's title: the
/// sub-agent's own title, which the sub-agent's own conversation needs no reminding of.
pub(super) fn untitled(update: &Value, title: &str) -> Value {
    let mut update = update.clone();
    let prefix = format!("{title}: ");
    let shorter = str_of(&update, "title")
        .and_then(|said| said.strip_prefix(&prefix))
        .map(String::from);
    if let (Some(shorter), Some(fields)) = (shorter, update.as_object_mut()) {
        fields.insert("title".to_string(), Value::String(shorter));
    }
    update
}

/// Whose way `tool`, a call of the agent's own, starts a sub-agent, if it starts one: with a
/// prompt for it, and of kind `think` by one of OpenCode's names, by the name Cursor gives its
/// tool among the call's arguments, or by Grok Build's, in its title or its `_meta`.
pub(super) fn starts_one(tool: &Value) -> Option<Starts> {
    let input = tool.get("rawInput");
    let asked = input.and_then(|input| str_of(input, "prompt")).is_some();
    if !asked {
        return None;
    }
    let named = |key: &str| str_of(tool, key).is_some_and(|name| OPENCODE_TOOLS.contains(&name));
    if str_of(tool, "kind") == Some("think") && (named("name") || named("title")) {
        return Some(Starts::OpenCode);
    }
    if input.and_then(|input| str_of(input, "_toolName")) == Some(CURSOR_TOOL) {
        return Some(Starts::Cursor);
    }
    let tagged = tool
        .get("_meta")
        .and_then(|meta| meta.get(GROK_TOOL_META))
        .and_then(|tool| str_of(tool, "name"));
    (str_of(tool, "title") == Some(GROK_TOOL) || tagged == Some(GROK_TOOL)).then_some(Starts::Grok)
}

/// The arguments of a call that starts a sub-agent, with its kind under the name front ends
/// read it by: OpenCode calls it `agent`, and before that called it what Claude Code does.
/// Cursor names its own tool among them, which is no argument.
pub(super) fn starting_input(input: &Value) -> Value {
    let mut input = input.clone();
    let agent = str_of(&input, "agent").map(String::from);
    let Some(fields) = input.as_object_mut() else {
        return input;
    };
    fields.remove("_toolName");
    if let Some(agent) = agent {
        fields
            .entry("subagent_type")
            .or_insert(Value::String(agent));
    }
    input
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(events: &[AgentEvent]) -> Vec<String> {
        let kind = |event: &AgentEvent| match event {
            AgentEvent::ToolUse { name, .. } => format!("use {name}"),
            AgentEvent::ToolResult { .. } => "result".to_string(),
            AgentEvent::Background { state, .. } => format!("background {state:?}"),
            AgentEvent::Sub { event, .. } => format!("sub {:?}", std::mem::discriminant(&**event)),
            other => format!("{other:?}"),
        };
        events.iter().map(kind).collect()
    }

    fn update(body: Value) -> Value {
        let mut body = body;
        body["sessionUpdate"] = json!("subagent_update");
        body
    }

    const CODEX_CHILD: &str = "P:subagent:T1";

    /// A sub-agent Codex announced, titled, asked something and set to work.
    fn codex_child_at_work(children: &mut Children) -> Vec<AgentEvent> {
        let announced = children.update(&update(
            json!({ "sessionId": CODEX_CHILD, "capabilities": {} }),
        ));
        assert_eq!(announced, [], "nothing to show before it works");
        children.update(&update(
            json!({ "sessionId": CODEX_CHILD, "title": "Explorer 1", "description": "explorer" }),
        ));
        let asked = json!({ "sessionUpdate": "session_message", "senderSessionId": "P",
            "recipientSessionId": CODEX_CHILD, "content": [{ "type": "text", "text": "Find it." }] });
        assert_eq!(
            children.message(&asked),
            [],
            "kept for the call that starts its run"
        );
        children.update(&update(
            json!({ "sessionId": CODEX_CHILD, "state": { "state": "running" } }),
        ))
    }

    #[test]
    fn a_codex_sub_agent_is_shown_by_a_call_made_up_for_it_and_reported_while_it_works() {
        let mut children = Children::default();
        let started = codex_child_at_work(&mut children);
        assert_eq!(
            kinds(&started),
            ["use Agent", "result", "background Running"]
        );
        let AgentEvent::ToolUse { id, input, .. } = &started[0] else {
            panic!("not a call: {started:?}");
        };
        assert_eq!(id, CODEX_CHILD);
        assert_eq!(
            input,
            &json!({ "description": "Explorer 1", "subagent_type": "explorer", "prompt": "Find it." })
        );
        assert_eq!(children.call_of(CODEX_CHILD), Some(CODEX_CHILD));
        assert_eq!(children.to_stop(CODEX_CHILD), Some(CODEX_CHILD));
    }

    #[test]
    fn a_codex_sub_agent_hands_back_what_it_said_last_and_is_shown_again_when_set_to_work() {
        let mut children = Children::default();
        codex_child_at_work(&mut children);
        let voice = children.voice(CODEX_CHILD).expect("known");
        voice.text.push_str("Found it in auth.rs.");
        let idle = json!({ "sessionId": CODEX_CHILD, "state": { "state": "idle", "stopReason": "end_turn" } });
        let ended = children.update(&update(idle));
        assert!(
            matches!(&ended[1], AgentEvent::Background { state: BackgroundState::Completed, summary: Some(said), .. } if said == "Found it in auth.rs.")
        );
        assert_eq!(children.to_stop(CODEX_CHILD), None, "nothing runs");
        let more = json!({ "recipientSessionId": CODEX_CHILD, "content": [{ "type": "text", "text": "More." }] });
        assert_eq!(children.message(&more), []);
        let again = children.update(&update(
            json!({ "sessionId": CODEX_CHILD, "state": { "state": "running" } }),
        ));
        assert!(
            matches!(&again[0], AgentEvent::ToolUse { id, input, .. } if id == "P:subagent:T1~2" && input["prompt"] == "More.")
        );
        // Stopped before it said a word, it hands back nothing, not the first run's words.
        let idle = json!({ "sessionId": CODEX_CHILD, "state": { "state": "idle", "stopReason": "cancelled" } });
        let ended = children.update(&update(idle));
        let handed_back = ended.iter().find_map(|event| match event {
            AgentEvent::Background { summary, .. } => Some(summary.clone()),
            _ => None,
        });
        assert_eq!(handed_back, Some(None), "{ended:?}");
    }

    #[test]
    fn a_run_said_to_start_before_what_it_was_asked_is_shown_with_that() {
        let mut children = Children::default();
        children.update(&update(
            json!({ "sessionId": "c", "capabilities": {}, "title": "Worker" }),
        ));
        let early = children.update(&update(
            json!({ "sessionId": "c", "state": { "state": "running" } }),
        ));
        assert!(early.is_empty(), "held until it is known what it was asked");
        let asked =
            json!({ "recipientSessionId": "c", "content": [{ "type": "text", "text": "Count." }] });
        let started = children.message(&asked);
        assert!(
            matches!(&started[0], AgentEvent::ToolUse { input, .. } if input["prompt"] == "Count.")
        );
        // One that does something first is shown then, without it.
        children.update(&update(
            json!({ "sessionId": "c", "state": { "state": "idle" } }),
        ));
        children.update(&update(
            json!({ "sessionId": "c", "state": { "state": "running" } }),
        ));
        let doing = children.follow("c", None);
        assert!(
            matches!(&doing[0], AgentEvent::ToolUse { id, input, .. } if id == "c~2" && input["prompt"] == "")
        );
        // And one that ends before either is shown as it ends.
        children.update(&update(
            json!({ "sessionId": "c", "state": { "state": "idle" } }),
        ));
        children.update(&update(
            json!({ "sessionId": "c", "state": { "state": "running" } }),
        ));
        let ended = children.update(&update(
            json!({ "sessionId": "c", "state": { "state": "idle" } }),
        ));
        assert_eq!(
            kinds(&ended),
            [
                "use Agent",
                "result",
                "background Running",
                "background Completed"
            ]
        );
    }

    #[test]
    fn a_failed_or_cancelled_run_says_so() {
        let failed = json!({ "state": "idle", "stopReason": "error", "error": { "code": -32603, "message": "boom" } });
        assert_eq!(
            ended_as(&failed),
            Work::Ended(BackgroundState::Failed, Some("boom".into()))
        );
        let stopped = json!({ "state": "idle", "stopReason": "cancelled" });
        assert_eq!(
            ended_as(&stopped),
            Work::Ended(BackgroundState::Stopped, None)
        );
    }

    #[test]
    fn an_opencode_sub_agent_hangs_from_the_call_that_started_it_and_cannot_be_stopped() {
        let mut children = Children::default();
        let call = json!({ "toolCallId": "call_1", "name": "subagent", "title": "subagent", "kind": "think",
            "rawInput": { "agent": "explore", "description": "Find auth code", "prompt": "Look." } });
        assert_eq!(starts_one(&call), Some(Starts::OpenCode));
        let input = starting_input(&call["rawInput"]);
        assert_eq!(input["subagent_type"], "explore");
        children.starting("call_1", &input, Starts::OpenCode);
        let created = children.status("ses_C", "Find auth code", &json!({ "status": "created" }));
        // Its own call shows it: nothing is made up.
        assert_eq!(kinds(&created), ["background Running"]);
        assert_eq!(children.call_of("ses_C"), Some("call_1"));
        assert_eq!(children.to_stop("call_1"), None, "OpenCode cannot stop one");
        assert!(matches!(
            &created[0],
            AgentEvent::Background {
                unstoppable: true,
                ..
            }
        ));
        children.answered(
            "call_1",
            &json!({ "rawOutput": { "metadata": { "sessionID": "ses_C", "status": "running" } } }),
        );
        let failed = children.status(
            "ses_C",
            "Find auth code",
            &json!({ "status": "failed", "error": { "message": "no model" } }),
        );
        assert!(
            matches!(&failed[..], [AgentEvent::Background { state: BackgroundState::Failed, summary: Some(why), .. }] if why == "no model")
        );
        // Continued by a call that names it, that call shows its next run.
        let again = json!({ "agent": "explore", "description": "Look again", "prompt": "More.", "sessionID": "ses_C" });
        children.starting("call_2", &again, Starts::OpenCode);
        let running = children.status("ses_C", "Find auth code", &json!({ "status": "running" }));
        assert!(
            matches!(&running[..], [AgentEvent::Background { task_id, .. }] if task_id == "call_2")
        );
    }

    #[test]
    fn a_sub_agent_whose_call_ended_first_is_tied_by_what_the_call_named() {
        let mut children = Children::default();
        children.starting(
            "call_9",
            &json!({ "description": "Other words", "prompt": "Go." }),
            Starts::OpenCode,
        );
        children.answered(
            "call_9",
            &json!({ "rawOutput": { "metadata": { "sessionID": "ses_D" } } }),
        );
        let created = children.status("ses_D", "Its own title", &json!({ "status": "created" }));
        assert!(
            matches!(&created[..], [AgentEvent::Background { task_id, .. }] if task_id == "call_9")
        );
    }

    #[test]
    fn opencode_marks_and_titles_are_read_and_taken_off() {
        let update = json!({ "sessionUpdate": "tool_call", "toolCallId": "ses_C:call_1", "title": "Find auth code: read",
            "_meta": { "opencode/child-session": { "id": "ses_C", "parentID": "ses_R", "depth": 1, "title": "Find auth code" } } });
        assert_eq!(
            marked(&update),
            Some(("ses_C".to_string(), "Find auth code".to_string()))
        );
        assert_eq!(untitled(&update, "Find auth code")["title"], "read");
        assert_eq!(marked(&json!({ "title": "x" })), None);
        // A call of another kind, or of another name, starts none.
        let read = json!({ "kind": "read", "title": "subagent", "rawInput": { "prompt": "x" } });
        assert_eq!(starts_one(&read), None);
    }

    const GROK_CHILD: &str = "019a-child";

    /// Grok Build's `spawn_subagent` call as it first comes, with what it is to do.
    fn grok_call(description: &str) -> Value {
        json!({ "sessionUpdate": "tool_call", "toolCallId": "call-1", "title": "spawn_subagent",
            "rawInput": { "description": description, "prompt": "Count them.", "background": true },
            "_meta": { "x.ai/tool": { "version": 1, "name": "spawn_subagent", "kind": "task",
                "label": "Subagent" }, "subagentBackground": true } })
    }

    /// Notes Grok Build's call `call` with `input`, and ends it as Grok does, before the
    /// sub-agent it starts is heard of.
    fn grok_started_by(children: &mut Children, call: &str, input: &Value) {
        children.starting(call, input, Starts::Grok);
        let text = "Subagent started in background.\nsubagent_id: 019a-child\ndescription: x";
        let ended = json!({ "sessionUpdate": "tool_call_update", "toolCallId": call,
            "status": "completed", "rawOutput": { "type": "Text", "text": text } });
        children.answered(call, &ended);
    }

    fn grok_spawned(child: &str, description: &str) -> Value {
        json!({ "sessionUpdate": "subagent_spawned", "subagent_id": child,
            "child_session_id": child, "parent_session_id": "P", "parent_prompt_id": "p1",
            "subagent_type": "general-purpose", "description": description, "model": "grok" })
    }

    #[test]
    fn grok_s_call_is_known_by_its_title_or_its_meta_and_others_are_not() {
        assert_eq!(starts_one(&grok_call("Count lines")), Some(Starts::Grok));
        let retitled = json!({ "title": "Count lines", "kind": "other",
            "rawInput": { "variant": "Task", "prompt": "Count them.", "description": "Count lines",
                "run_in_background": true, "task_id": null },
            "_meta": { "x.ai/tool": { "name": "spawn_subagent", "kind": "task" } } });
        assert_eq!(starts_one(&retitled), Some(Starts::Grok), "by its `_meta`");
        let titled = json!({ "title": "spawn_subagent", "rawInput": { "prompt": "Count them." } });
        assert_eq!(starts_one(&titled), Some(Starts::Grok), "by its title");
        // Without a prompt, or by another name, it starts none.
        let unasked = json!({ "title": "spawn_subagent", "rawInput": { "description": "x" } });
        assert_eq!(starts_one(&unasked), None);
        let other = json!({ "title": "run_command", "rawInput": { "prompt": "x" },
            "_meta": { "x.ai/tool": { "name": "run_command" } } });
        assert_eq!(starts_one(&other), None);
    }

    #[test]
    fn a_grok_sub_agent_whose_call_ended_first_hangs_from_that_call_and_cannot_be_stopped() {
        let mut children = Children::default();
        let input = starting_input(&grok_call("Count lines")["rawInput"]);
        grok_started_by(&mut children, "call-1", &input);
        let started = children.spawned(&grok_spawned(GROK_CHILD, "Count lines"));
        // Its own call shows it: nothing is made up.
        assert!(
            matches!(&started[..], [AgentEvent::Background { task_id, description, state: BackgroundState::Running, unstoppable: true, .. }] if task_id == "call-1" && description == "Count lines"),
            "{started:?}"
        );
        assert_eq!(children.call_of(GROK_CHILD), Some("call-1"));
        assert_eq!(children.to_stop("call-1"), None, "Swarmed cannot stop one");
        assert_eq!(
            children.asked_by(GROK_CHILD).as_deref(),
            Some("Asked by the sub-agent Count lines")
        );
        // What Grok says it handed back is what it hands back, not what it said last.
        let voice = children.voice(GROK_CHILD).expect("known");
        voice.text.push_str("SUBAGENT_DONE");
        let finished = json!({ "sessionUpdate": "subagent_finished", "subagent_id": GROK_CHILD,
            "child_session_id": GROK_CHILD, "status": "completed", "output": "42 lines",
            "tool_calls": 2, "turns": 1, "will_wake": true });
        let ended = children.finished(&finished);
        assert!(
            matches!(&ended[..], [AgentEvent::Sub { parent, .. }, AgentEvent::Background { task_id, state: BackgroundState::Completed, summary: Some(said), .. }] if parent == "call-1" && task_id == "call-1" && said == "42 lines"),
            "{ended:?}"
        );
        assert_eq!(children.finished(&finished), [], "it ended once");
    }

    #[test]
    fn how_grok_says_a_sub_agent_finished_is_how_its_run_ends() {
        let ended = |body: Value| finished_as(&body);
        let with = |state, said: &str| Work::Ended(state, Some(said.to_string()));
        assert_eq!(
            ended(json!({ "status": "completed", "output": "Done." })),
            with(BackgroundState::Completed, "Done.")
        );
        assert_eq!(
            ended(json!({ "status": "failed", "error": "no model", "output": "Half." })),
            with(BackgroundState::Failed, "no model")
        );
        assert_eq!(
            ended(json!({ "status": "failed", "output": "Half." })),
            with(BackgroundState::Failed, "Half.")
        );
        assert_eq!(
            ended(json!({ "status": "cancelled", "error": "stopped" })),
            with(BackgroundState::Stopped, "stopped")
        );
        assert_eq!(
            ended(json!({ "status": "canceled" })),
            Work::Ended(BackgroundState::Stopped, None)
        );
        // One not known of is not left running.
        assert_eq!(
            ended(json!({ "status": "timed_out", "error": "too slow" })),
            with(BackgroundState::Failed, "too slow")
        );
    }

    #[test]
    fn a_starter_whose_call_ended_without_naming_its_sub_agent_is_kept_only_if_grok_s() {
        let mut children = Children::default();
        let input = json!({ "description": "Find auth code", "prompt": "Look." });
        children.starting("call_1", &input, Starts::OpenCode);
        children.answered("call_1", &json!({ "status": "completed", "rawOutput": {} }));
        let created = children.status("ses_C", "Find auth code", &json!({ "status": "created" }));
        assert_eq!(
            kinds(&created),
            ["use Agent", "result", "background Running"],
            "a call made up for it"
        );
        assert_eq!(children.call_of("ses_C"), Some("ses_C"));
        // Grok's call that failed, refused, started none.
        children.starting("call-2", &input, Starts::Grok);
        children.answered("call-2", &json!({ "status": "failed" }));
        let spawned = children.spawned(&grok_spawned(GROK_CHILD, "Find auth code"));
        assert_eq!(
            kinds(&spawned),
            ["use Agent", "result", "background Running"]
        );
    }

    #[test]
    fn grok_sub_agents_alike_hang_from_their_calls_in_order_and_few_calls_are_kept() {
        let mut children = Children::default();
        let input = json!({ "description": "Look", "prompt": "Look." });
        for at in 0..=KEPT {
            grok_started_by(&mut children, &format!("call-{at}"), &input);
        }
        assert_eq!(children.kept.len(), KEPT);
        // The oldest was let go: the first sub-agent hangs from the second call.
        children.spawned(&grok_spawned("a", "Look"));
        assert_eq!(children.call_of("a"), Some("call-1"));
        children.spawned(&grok_spawned("b", "Look"));
        assert_eq!(children.call_of("b"), Some("call-2"));
        // A call still open, in the foreground, comes first.
        children.starting("open", &input, Starts::Grok);
        children.spawned(&grok_spawned("c", "Look"));
        assert_eq!(children.call_of("c"), Some("open"));
    }

    #[test]
    fn a_grok_call_running_its_sub_agent_in_the_background_is_not_tied_while_open() {
        let mut children = Children::default();
        let input = json!({ "description": "Look", "prompt": "Look.", "background": true });
        grok_started_by(&mut children, "call-a", &input);
        let open = json!({ "description": "Look", "prompt": "Look.", "run_in_background": true });
        children.starting("call-b", &open, Starts::Grok);
        children.spawned(&grok_spawned("a", "Look"));
        assert_eq!(
            children.call_of("a"),
            Some("call-a"),
            "B's call is open: its sub-agent comes once it ended"
        );
        let started = json!({ "status": "completed",
            "rawOutput": { "type": "Text", "text": "Subagent started in background." } });
        assert_eq!(children.answered("call-b", &started), []);
        children.spawned(&grok_spawned("b", "Look"));
        assert_eq!(children.call_of("b"), Some("call-b"));
    }

    #[test]
    fn a_grok_sub_agent_in_the_foreground_ends_with_its_call_if_nothing_ended_it_before() {
        let mut children = Children::default();
        let input =
            json!({ "description": "Count lines", "prompt": "Count.", "background": false });
        children.starting("call-f", &input, Starts::Grok);
        let started = children.spawned(&grok_spawned(GROK_CHILD, "Count lines"));
        assert!(
            matches!(&started[..], [AgentEvent::Background { task_id, state: BackgroundState::Running, .. }] if task_id == "call-f"),
            "tied while its call is open: {started:?}"
        );
        let voice = children.voice(GROK_CHILD).expect("known");
        voice.text.push_str("Counting.");
        let output = json!({ "type": "SubagentCompleted", "output": "42 lines",
            "subagent_id": GROK_CHILD, "resume_from_hint": GROK_CHILD });
        let ended = children.answered(
            "call-f",
            &json!({ "status": "completed", "rawOutput": output }),
        );
        assert!(
            matches!(&ended[..], [AgentEvent::Sub { .. }, AgentEvent::Background { task_id, state: BackgroundState::Completed, summary: Some(said), .. }] if task_id == "call-f" && said == "42 lines"),
            "{ended:?}"
        );
        let finished = json!({ "child_session_id": GROK_CHILD, "status": "completed",
            "output": "42 lines", "will_wake": false });
        assert_eq!(children.finished(&finished), [], "it ended with its call");
        // One whose call failed failed with it, with what the call said.
        let again = json!({ "description": "Again", "prompt": "x", "background": false });
        children.starting("call-g", &again, Starts::Grok);
        children.spawned(&grok_spawned("019a-other", "Again"));
        let failed = json!({ "status": "failed",
            "content": [{ "type": "content", "content": { "type": "text", "text": "Interrupted" } }] });
        let ended = children.answered("call-g", &failed);
        assert!(
            matches!(&ended[..], [AgentEvent::Background { state: BackgroundState::Failed, summary: Some(said), .. }] if said == "Interrupted"),
            "{ended:?}"
        );
    }

    #[test]
    fn an_opencode_sub_agent_tied_to_its_open_call_runs_on_when_the_call_ends() {
        let mut children = Children::default();
        let input =
            json!({ "agent": "explore", "description": "Find auth code", "prompt": "Look." });
        children.starting("call_1", &input, Starts::OpenCode);
        children.status("ses_C", "Find auth code", &json!({ "status": "running" }));
        assert_eq!(children.call_of("ses_C"), Some("call_1"));
        let returned = json!({ "status": "completed",
            "rawOutput": { "metadata": { "sessionID": "ses_C", "status": "running" } } });
        assert_eq!(children.answered("call_1", &returned), []);
        let done = children.status("ses_C", "Find auth code", &json!({ "status": "completed" }));
        assert!(
            matches!(
                &done[..],
                [AgentEvent::Background {
                    state: BackgroundState::Completed,
                    ..
                }]
            ),
            "it ran on until OpenCode said it ended: {done:?}"
        );
    }

    #[test]
    fn a_grok_sub_agent_resumed_under_a_new_session_hangs_from_the_call_that_resumed_it() {
        let mut children = Children::default();
        let first = json!({ "description": "Count lines", "prompt": "Count." });
        grok_started_by(&mut children, "call-1", &first);
        children.spawned(&grok_spawned(GROK_CHILD, "Count lines"));
        children.finished(&json!({ "child_session_id": GROK_CHILD, "status": "completed" }));
        let resumed =
            json!({ "description": "Count again", "prompt": "Again.", "resume_from": GROK_CHILD });
        grok_started_by(&mut children, "call-2", &resumed);
        let running = children.spawned(&grok_spawned("019a-new", "Count again"));
        // Nothing is made up for it.
        assert!(
            matches!(&running[..], [AgentEvent::Background { task_id, .. }] if task_id == "call-2"),
            "{running:?}"
        );
        assert_eq!(children.call_of("019a-new"), Some("call-2"));
    }

    #[test]
    fn a_grok_call_kept_from_before_the_users_next_message_takes_no_sub_agent() {
        let mut children = Children::default();
        // Ended `completed`, as a refused spawn may be, without a sub-agent coming.
        let input = json!({ "description": "Look", "prompt": "Look.", "background": true });
        grok_started_by(&mut children, "call-1", &input);
        children.prompted();
        let spawned = children.spawned(&grok_spawned("a", "Look"));
        assert_eq!(
            kinds(&spawned),
            ["use Agent", "result", "background Running"],
            "a call made up for it"
        );
    }

    #[test]
    fn a_grok_sub_agent_set_to_work_again_hangs_from_the_call_that_continues_it() {
        let mut children = Children::default();
        let first = json!({ "description": "Count lines", "prompt": "Count." });
        grok_started_by(&mut children, "call-1", &first);
        children.spawned(&grok_spawned(GROK_CHILD, "Count lines"));
        let done = json!({ "child_session_id": GROK_CHILD, "status": "completed", "output": "42" });
        children.finished(&done);
        let again =
            json!({ "description": "Count again", "prompt": "Again.", "task_id": GROK_CHILD });
        grok_started_by(&mut children, "call-2", &again);
        let running = children.spawned(&grok_spawned(GROK_CHILD, "Count again"));
        assert!(
            matches!(&running[..], [AgentEvent::Background { task_id, description, state: BackgroundState::Running, .. }] if task_id == "call-2" && description == "Count again"),
            "{running:?}"
        );
        assert_eq!(children.call_of(GROK_CHILD), Some("call-2"));
        // Or by `resume_from`, as what one hands back tells Grok to continue it.
        children.finished(&done);
        let resumed = json!({ "description": "Count once more", "prompt": "More.",
            "resume_from": GROK_CHILD });
        grok_started_by(&mut children, "call-3", &resumed);
        children.spawned(&grok_spawned(GROK_CHILD, "Count once more"));
        assert_eq!(children.call_of(GROK_CHILD), Some("call-3"));
    }

    #[test]
    fn the_session_grok_says_a_request_comes_from_is_read() {
        let named = |session: &str| json!({ "x.ai/requestingSessionId": session });
        let in_call = json!({ "sessionId": "P", "toolCall": { "_meta": named(GROK_CHILD) } });
        assert_eq!(requesting(&in_call), Some(GROK_CHILD));
        // The agent's own request names its own session: `child_of` takes only another's.
        let own = json!({ "sessionId": "P", "toolCall": { "_meta": named("P") } });
        assert_eq!(requesting(&own), Some("P"));
        let beside_it = json!({ "sessionId": "P", "toolCall": {}, "_meta": named(GROK_CHILD) });
        assert_eq!(requesting(&beside_it), Some(GROK_CHILD));
        let both = json!({ "sessionId": "P", "toolCall": { "_meta": named(GROK_CHILD) },
            "_meta": named("P") });
        assert_eq!(
            requesting(&both),
            Some(GROK_CHILD),
            "the tool call's counts"
        );
        let none = json!({ "sessionId": "P", "toolCall": { "_meta": { "x.ai/tool": {} } } });
        assert_eq!(requesting(&none), None);
    }

    /// What Cursor says of a sub-agent on the agent's session, `body` besides.
    fn cursor_said(kind: &str, child: &str, call: &str, body: Value) -> Value {
        let mut said = json!({ "sessionUpdate": kind, "subagentSessionId": child,
            "_meta": { "cursor": { "toolCallId": call, "agentId": child } } });
        if let (Some(said), Value::Object(body)) = (said.as_object_mut(), body) {
            said.extend(body);
        }
        said
    }

    #[test]
    fn a_cursor_sub_agent_hangs_from_the_call_its_start_names_and_cannot_be_stopped() {
        let mut children = Children::default();
        let call = json!({ "toolCallId": "call_t", "title": "Task: Read the notes", "kind": "other",
            "rawInput": { "_toolName": "task", "prompt": "Read notes.txt.", "description": "Read the notes" } });
        assert_eq!(starts_one(&call), Some(Starts::Cursor));
        let input = starting_input(&call["rawInput"]);
        assert_eq!(
            input,
            json!({ "prompt": "Read notes.txt.", "description": "Read the notes" })
        );
        children.starting("call_t", &input, Starts::Cursor);
        let spawned =
            json!({ "name": "generalPurpose", "task": "Read notes.txt.", "capabilities": {} });
        let started = children.cursor(&cursor_said("subagent_spawned", "s1", "call_t", spawned));
        assert!(
            matches!(&started[..], [AgentEvent::Background { task_id, description, state: BackgroundState::Running, unstoppable: true, .. }]
                if task_id == "call_t" && description == "Read the notes"),
            "{started:?}"
        );
        assert_eq!(children.call_of("s1"), Some("call_t"));
        assert_eq!(
            children.to_stop("call_t"),
            None,
            "Cursor cancels only its own sessions"
        );
        children
            .voice("s1")
            .expect("known")
            .text
            .push_str("It says hello.");
        let ended = children.cursor(&cursor_said(
            "subagent_state_update",
            "s1",
            "call_t",
            json!({ "state": "completed" }),
        ));
        assert!(
            matches!(&ended[..], [AgentEvent::Sub { .. }, AgentEvent::Background { state: BackgroundState::Completed, summary: Some(said), .. }]
                if said == "It says hello."),
            "{ended:?}"
        );
        // Its call says only how long it took: it hands back what the sub-agent found.
        let done = json!({ "rawOutput": { "durationMs": 4440, "isBackground": false } });
        assert_eq!(
            children.handed_back("call_t", &done).as_deref(),
            Some("It says hello.")
        );
        let left = json!({ "rawOutput": { "isBackground": true } });
        assert_eq!(
            children.handed_back("call_t", &left).as_deref(),
            Some(STARTED)
        );
        // Any other call's end is its own, even one that says it went on in the background.
        assert_eq!(
            children.handed_back("call_t", &json!({ "rawOutput": "x" })),
            None
        );
        assert_eq!(children.handed_back("call_other", &left), None);
    }

    #[test]
    fn a_cursor_run_ends_as_cursor_says_and_one_unheard_of_is_left_alone() {
        let ended = |state: &str| {
            let mut children = Children::default();
            let spawned = json!({ "name": "explore" });
            children.cursor(&cursor_said("subagent_spawned", "s", "c", spawned));
            let said = children.cursor(&cursor_said(
                "subagent_state_update",
                "s",
                "c",
                json!({ "state": state }),
            ));
            said.iter().find_map(|event| match event {
                AgentEvent::Background { state, .. } => Some(*state),
                _ => None,
            })
        };
        assert_eq!(ended("completed"), Some(BackgroundState::Completed));
        assert_eq!(ended("failed"), Some(BackgroundState::Failed));
        assert_eq!(ended("cancelled"), Some(BackgroundState::Stopped));
        assert_eq!(ended("disconnected"), Some(BackgroundState::Stopped));
        assert_eq!(ended("something new"), None);
        // Without a call of its own to start it, it is named by its kind.
        let mut children = Children::default();
        let started = children.cursor(&cursor_said(
            "subagent_spawned",
            "s",
            "c",
            json!({ "name": "explore" }),
        ));
        assert!(
            matches!(&started[..], [AgentEvent::Background { description, task_id, .. }] if description == "explore" && task_id == "c")
        );
        // An end of a run nobody heard start says nothing.
        let unheard = cursor_said(
            "subagent_state_update",
            "x",
            "c",
            json!({ "state": "completed" }),
        );
        assert_eq!(children.cursor(&unheard), []);
    }

    #[test]
    fn a_sub_agent_heard_of_only_by_what_it_does_gets_a_call_and_no_reports() {
        let mut children = Children::default();
        let followed = children.follow("ses_E", Some("Count lines"));
        assert_eq!(kinds(&followed), ["use Agent", "result"]);
        assert_eq!(children.follow("ses_E", None), [], "once");
        assert_eq!(
            children.asked_by("ses_E").as_deref(),
            Some("Asked by the sub-agent Count lines")
        );
    }
}
