//! Handing a message to a session's agent, which may end, be stopped or be started again at any
//! moment meanwhile.
//!
//! A message is recorded first, from when the session shows that it is at work, and goes to the
//! agent once what goes along with it is worked out and the worktree is kept as it stands
//! (`checkpoints.rs`), which can take a while. So that no message is lost in between, and no
//! session is left at work with nobody at it, each session has a lock on its handovers
//! ([`Live::handover`]). Held for a moment by whatever hands the agent something, or gives the
//! session another agent or none:
//!
//! - **a message** ([`send_text`]), twice: to record it for the run there is, and to hand it over
//!   by what became of that run. One told in the middle of a turn ([`Live::tell`]), once;
//! - **a decision** on a permission request ([`Core::decide`](crate::Core::decide)), for the last
//!   look whether it still waits and the record;
//! - **a start** (`launch`), and stopping an agent between turns for it to start again
//!   ([`Live::stop_to_restart`]), which first looks whether a turn has begun since;
//! - **a run's end** (`over`): how the run stands, and all that follows from it.
//!
//! **Nothing slow happens under it**, but the start of the agent's process: no git, no `ps`, no
//! keychain, no settings. A run's end is dealt with where the runtime runs its tasks. Never two
//! sessions' at once. What is locked before and after it is in `docs/development/core.md`.
//!
//! **What became of the run** a message was recorded for decides where it goes. It still runs: to
//! its agent. It ended by itself, or its agent takes no more, which is the same a moment sooner:
//! first into the queue, but behind what the run was given before, whoever has started another agent
//! since, whose turn it is not to get into. The user stopped it: nowhere, which whoever sends is
//! told.
//!
//! **A message no agent took in waits in the queue again.** What was sent stays noted until the
//! agent shows that it began a turn ([`shows_a_turn`]), and if it ends by itself before that, the
//! message was lost with it. In doubt it counts as taken in: work done twice is worse than a message
//! the user sees unanswered and sends again. For the same reason nothing goes back after a stop.
//! Messages told in the middle of a turn are settled only by being said back, and are kept apart
//! ([`Live::tell`]): what the agent says then belongs to the turn under way.
//!
//! **A command that Claude Code carries out itself goes alone** ([`Turn::of`]): all that follows it
//! would be read as part of the command. What the model is still to be told (the terminal's output,
//! a move of the worktree, a new role, new company, and for a fork the conversation it starts from)
//! stays untold then, and goes once, with the next message to the model that starts a turn. Role,
//! company and a fork's conversation are judged by what is recorded, where such a command counts
//! for nothing, as do the end of its turn and what the agent is told while it works on a `/goal`
//! ([`Brought`]). What had gone along with a message that waited again, and was edited into such a
//! command, is kept for the next one ([`Live::hold_back`]).
//!
//! Sent again, such a message stands in the conversation twice. That is so on purpose: it was
//! recorded where it was sent, and what came between, such as how the agent ended, is not to stand
//! before a message it came after. Nor is what is recorded ever taken back.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;

use super::{
    Live, Origin, Told, moved_note, moved_since, role_terms, skill_called, worktree_noted,
};
use crate::agent::{AgentCommand, AgentEvent};
use crate::agent_setup::capabilities;
use crate::commands::{carried_out_itself, leaves_mode_alone, sets_to_work};
use crate::error::{Error, Result};
use crate::git::Head;
use crate::paths::Paths;
use crate::store::Store;
use crate::terminal::Terminals;
use crate::{checkpoints, fork, lock, parents, queue, roles};

/// Where a message that was sent has got to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reached {
    /// The session's agent has it.
    Agent,
    /// The agent ended by itself before it had it: it waits, first in the session's queue.
    Queue,
}

/// What is known of the messages on their way to the agents.
#[derive(Debug, Default)]
pub(super) struct Handovers {
    /// Each session's lock on its handovers.
    locks: Mutex<HashMap<i64, Arc<Mutex<()>>>>,
    /// How many messages of each session are recorded and not handed over yet.
    on_their_way: Mutex<HashMap<i64, usize>>,
    /// What each run whose end has not been dealt with yet was given, by its number.
    runs: Mutex<HashMap<u64, Given>>,
    /// What each session's agent is still to be told that came along with a command sent alone.
    held_back: Mutex<HashMap<i64, Vec<String>>>,
}

/// What a run was given to do.
#[derive(Debug, Default)]
struct Given {
    /// Whether a message was recorded for it, or it began a turn by itself.
    begun: bool,
    /// The messages sent to it since it last showed that it was in a turn.
    untaken: Vec<Told>,
    /// Set once it has ended by itself, which whoever has a message on its way to it looks at.
    ended: Arc<AtomicBool>,
}

/// Whose turn a message starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Turn {
    /// The model's, which reads the message and all that goes along with it.
    Model,
    /// Of a command that the agent carries out itself, which holds no work of the model's.
    Command,
    /// Of a command that the agent carries out itself and then sets the model to work on.
    Goal,
}

impl Turn {
    /// The turn that `told`, what the agent of session `id` is told of a message, starts there,
    /// and what the agent is sent in its place if it calls a skill that it would not know by name.
    pub(crate) fn of(
        store: &Mutex<Store>,
        paths: &Paths,
        (id, agent): (i64, &str),
        told: &str,
    ) -> (Self, Option<String>) {
        let called = skill_called(store, paths, id, told);
        (Self::by(agent, told, called.is_some()), called)
    }

    /// The turn that `told` starts, by whether it `calls_skill`. A skill by a command's name is
    /// what the message calls: that is for the model.
    fn by(agent: &str, told: &str, calls_skill: bool) -> Self {
        if calls_skill || !carried_out_itself(agent, told) {
            Self::Model
        } else if sets_to_work(agent, told) {
            Self::Goal
        } else {
            Self::Command
        }
    }
}

/// Which messages and turns of a session's history brought its model what it was still to be told:
/// all but those of commands sent alone.
#[derive(Debug, Default)]
pub(crate) struct Brought {
    /// The places in the history of the messages that brought it nothing, and of the ends of the
    /// turns that did not.
    nothing: HashSet<usize>,
    /// The turn that is not over by the end of the history.
    under_way: Option<Turn>,
}

impl Brought {
    /// Looks through `events`, what was recorded of session `id`, whose agent is `agent`. The
    /// skills are read from disk, so each command is looked for among them only once.
    fn of(
        store: &Mutex<Store>,
        paths: &Paths,
        (id, agent): (i64, &str),
        events: &[AgentEvent],
    ) -> Self {
        let mut looked_for: HashMap<String, bool> = HashMap::new();
        let mut is_skill = |command: &str| {
            let looked = looked_for.entry(command.to_string());
            *looked.or_insert_with(|| skill_called(store, paths, id, command).is_some())
        };
        Self::by(events, |text| {
            let command = text.split(char::is_whitespace).next().unwrap_or_default();
            let calls_skill = carried_out_itself(agent, text) && is_skill(command);
            Turn::by(agent, text, calls_skill)
        })
    }

    /// Looks through `events`, `turn` saying whose turn a message starts by its text as recorded.
    pub(crate) fn by(events: &[AgentEvent], mut turn: impl FnMut(&str) -> Turn) -> Self {
        let mut brought = Self::default();
        for (at, event) in events.iter().enumerate() {
            brought.event(at, event, &mut turn);
        }
        brought
    }

    fn event(&mut self, at: usize, event: &AgentEvent, turn: impl FnOnce(&str) -> Turn) {
        match event {
            AgentEvent::UserMessage { text, .. } => self.message(at, turn(text)),
            AgentEvent::TurnDone { .. } => self.turn_over(at),
            // No turn outlasts its agent, and what was said before one of these marks is over, though
            // a copied conversation has no ends of turns in it.
            AgentEvent::Exited { .. }
            | AgentEvent::Forked { .. }
            | AgentEvent::TakenIn { .. }
            | AgentEvent::CopyStartedAnew { .. }
            | AgentEvent::Rewound { .. } => self.under_way = None,
            _ => {}
        }
    }

    /// Takes in the message at `at`, which starts `turn` unless it was told to the agent in the
    /// middle of one. What is told while the agent works on a goal has nothing along. In a command's
    /// own turn nothing is told: a message recorded there started the next turn, and the end of the
    /// command's was never heard.
    fn message(&mut self, at: usize, turn: Turn) {
        if turn != Turn::Model || self.under_way == Some(Turn::Goal) {
            self.nothing.insert(at);
        }
        if !matches!(self.under_way, Some(Turn::Model | Turn::Goal)) {
            self.under_way = Some(turn);
        }
    }

    /// Takes in the end at `at` of the turn under way.
    fn turn_over(&mut self, at: usize) {
        if matches!(self.under_way.take(), Some(Turn::Command | Turn::Goal)) {
            self.nothing.insert(at);
        }
    }

    /// Whether the message or the end of a turn at `at` in the history brought the model something.
    pub(crate) fn something(&self, at: usize) -> bool {
        !self.nothing.contains(&at)
    }
}

/// A message recorded for the run `run` of session `id`, and on its way to it for as long as this
/// is held.
struct OnItsWay<'a> {
    live: &'a Live,
    id: i64,
    run: u64,
    ended: Arc<AtomicBool>,
}

/// What became of the run a message was recorded for.
enum Fate {
    Runs(mpsc::UnboundedSender<AgentCommand>),
    /// Its agent ended by itself.
    Ended,
    /// The user stopped it.
    Stopped,
}

impl<'a> OnItsWay<'a> {
    /// A message on its way to the agent session `id` has, under its lock on handovers.
    fn begin(live: &'a Live, id: i64) -> Result<Self> {
        let run = live.run_of(id).ok_or(Error::SessionNotRunning(id))?;
        *lock(&live.handovers.on_their_way).entry(id).or_default() += 1;
        let ended = Arc::clone(&lock(&live.handovers.runs).entry(run).or_default().ended);
        Ok(Self {
            live,
            id,
            run,
            ended,
        })
    }

    fn fate(&self) -> Fate {
        if self.ended.load(Ordering::Relaxed) {
            return Fate::Ended;
        }
        let commands = self.live.commands();
        let run = commands.get(&self.id).filter(|run| run.number == self.run);
        run.map_or(Fate::Stopped, |run| Fate::Runs(run.commands.clone()))
    }
}

impl Drop for OnItsWay<'_> {
    fn drop(&mut self) {
        let mut on_their_way = lock(&self.live.handovers.on_their_way);
        let count = on_their_way.remove(&self.id).unwrap_or_default();
        if count > 1 {
            on_their_way.insert(self.id, count - 1);
        }
    }
}

impl Live {
    /// The lock on session `id`'s handovers: `lock(&live.handover(id))`, kept in two lines so that
    /// the lock outlives what holds it.
    pub(super) fn handover(&self, id: i64) -> Arc<Mutex<()>> {
        Arc::clone(lock(&self.handovers.locks).entry(id).or_default())
    }

    /// The number of the run session `id` has now, if its agent runs here.
    pub(crate) fn run_of(&self, id: i64) -> Option<u64> {
        self.commands().get(&id).map(|run| run.number)
    }

    /// Whether session `id`'s agent is at work ([`Live::agent_busy`]) or about to be, with a
    /// message on its way to it. The two differ where a turn the agent began by itself ends in
    /// between, whose end shows the session idle.
    pub(crate) fn engaged(&self, store: &Mutex<Store>, id: i64) -> bool {
        lock(&self.handovers.on_their_way).contains_key(&id) || self.agent_busy(store, id)
    }

    /// Takes in what `event` of run number `run`, one of `agent`'s, says of the messages sent to it:
    /// that it took them in, if it shows a turn. That a conversation opened shows one too, on an
    /// agent of which that is known (`Capabilities::opening_takes_command`), where the message
    /// whose turn it is, the first, is a command: Claude Code may never say it back, and one
    /// done twice may cost money or undo itself.
    ///
    /// Who calls it has no `Core` at hand, so it goes by the table of known agents
    /// (`agent_setup::capabilities`).
    pub(super) fn settles(&self, (run, agent): (u64, &str), event: &AgentEvent) {
        let turn = shows_a_turn(event);
        let opened =
            matches!(event, AgentEvent::Init { .. }) && capabilities(agent).opening_takes_command;
        if !turn && !opened {
            return;
        }
        let mut runs = lock(&self.handovers.runs);
        let given = runs.entry(run).or_default();
        if turn {
            given.begun = true;
            given.untaken.clear();
        } else if given.untaken.first().is_some_and(is_command) {
            given.untaken.remove(0);
        }
    }

    /// Forgets what run number `run` of session `id` was given, which is over, and says what it
    /// was sent and never took in, if it ended by itself: `None` for one that was stopped, or
    /// whose place another took. Under the lock on the session's handovers.
    pub(super) fn over_by_itself(&self, id: i64, run: u64) -> Option<Vec<Told>> {
        let given = lock(&self.handovers.runs).remove(&run).unwrap_or_default();
        if self.run_of(id) != Some(run) {
            return None;
        }
        given.ended.store(true, Ordering::Relaxed);
        Some(given.untaken)
    }

    /// Keeps `along`, what was to go along with a command that went to session `id`'s agent alone,
    /// for the next message to its model that starts a turn.
    pub(crate) fn hold_back(&self, id: i64, along: Option<String>) {
        if let Some(along) = along {
            let mut held_back = lock(&self.handovers.held_back);
            held_back.entry(id).or_default().push(along);
        }
    }

    /// Forgets what waits for the agent of session `id`, which is closed or gone: its queue, and
    /// what was held back for its model.
    pub(super) fn forget_waiting(&self, id: i64) {
        self.queues.clear(id);
        self.take_held_back(id);
    }

    /// Takes what was held back for the model of session `id`, oldest first.
    fn take_held_back(&self, id: i64) -> Vec<String> {
        let mut held_back = lock(&self.handovers.held_back);
        held_back.remove(&id).unwrap_or_default()
    }

    /// Whether the agent session `id` has was given a message or began a turn by itself.
    fn has_begun(&self, id: i64) -> bool {
        let run = self.run_of(id);
        let runs = lock(&self.handovers.runs);
        run.is_some_and(|run| runs.get(&run).is_some_and(|given| given.begun))
    }

    /// Records a turn as over that no agent of session `id` will end: the session shows it at
    /// work for a message whose agent was stopped, and the agent started since, whose place the
    /// other's end does not speak for, has begun nothing. Under the lock on the session's
    /// handovers.
    pub(super) fn end_leftover_turn(&self, store: &Mutex<Store>, id: i64) {
        // With no agent there, the end of the one that was stopped says so, or has.
        if self.run_of(id).is_none() || self.has_begun(id) || !self.agent_busy(store, id) {
            return;
        }
        let ended = AgentEvent::TurnDone {
            is_error: true,
            result: Some("the agent was stopped".to_string()),
            cost_usd: None,
            duration_ms: None,
            tokens: None,
        };
        // An error only means the session is gone.
        self.note(store, id, ended).ok();
    }
}

/// Whether `event` shows that an agent is in a turn, and so has taken in what it was sent before.
/// A kind nobody thought of does: in doubt a message counts as taken in.
///
/// What does not is what an agent says of itself between turns, and what work it left in the
/// background in an earlier turn does. Nor that its conversation opened: an ACP agent says so
/// before it is given anything. Claude Code says it as each turn begins, and more soon after of a
/// message, but not always of a command, such as `/compact`: for those alone it counts, and only
/// on an agent that does so ([`Live::settles`]).
fn shows_a_turn(event: &AgentEvent) -> bool {
    !matches!(
        event,
        AgentEvent::Init { .. }
            | AgentEvent::Applied { .. }
            | AgentEvent::ContextUsage { .. }
            | AgentEvent::RateLimit { .. }
            | AgentEvent::ExtraUsage { .. }
            | AgentEvent::NoExtraUsage
            | AgentEvent::UsageLimits { .. }
            | AgentEvent::AgentUsage { .. }
            | AgentEvent::UsageReadFailed { .. }
            | AgentEvent::Suggestion { .. }
            | AgentEvent::RemoteControl { .. }
            | AgentEvent::ModelsListed { .. }
            | AgentEvent::MemoryFolder { .. }
            | AgentEvent::Background { .. }
            | AgentEvent::Sub { .. }
    )
}

/// Whether `message` is a command to Claude Code: it takes what starts with a slash for one.
fn is_command(message: &Told) -> bool {
    message.sent.trim_start().starts_with('/')
}

/// Whether the turn the agent of session `id` is in, if it is in one, is that of a command it
/// carries out itself, in which the model does no work.
pub(crate) fn in_a_command(store: &Mutex<Store>, paths: &Paths, id: i64) -> Result<bool> {
    let (agent, events) = {
        let store = lock(store);
        (store.session_by_id(id)?.agent, store.events(id)?)
    };
    let brought = Brought::of(store, paths, (id, &agent), &events);
    Ok(brought.under_way == Some(Turn::Command))
}

/// Starts a turn with `text` in a running session: records the message, then hands it to the
/// agent together with what happened in the session's terminal since its last turn, and says
/// whether the agent has it. A command that the agent carries out itself goes as it is, and what
/// would have gone with it goes with the next message. `origin` says who it is from when the user
/// did not type it now.
///
/// Refused with nothing recorded where the session has no agent ([`Error::SessionNotRunning`]).
/// An agent that ends by itself before it has the message leaves it first in the queue; one the
/// user stops meanwhile is [`Error::AgentStopped`], with the message recorded and nothing queued.
pub(crate) fn send_text(
    store: &Mutex<Store>,
    live: &Live,
    (terminals, paths): (&Terminals, &Paths),
    id: i64,
    text: &str,
    origin: Origin,
) -> Result<Reached> {
    // Asked again under the lock, which counts: here so that nothing is worked out for nobody.
    live.sender(id)?;
    // What a watch filled in, a pull request's news sent by itself, or a skill's call without
    // who wrote it, is the agent's alone: what is recorded is the prompt as written, or
    // Swarmed's own line.
    let told = origin.told(text);
    let agent = lock(store).session_by_id(id)?.agent;
    leaves_mode_alone(&agent, told)?;
    // A message that calls a skill the agent would not know by name is sent with what the
    // skill says. Worked out before anything is recorded; what is recorded is what was typed.
    let (turn, called) = Turn::of(store, paths, (id, &agent), told);
    let (way, before) = recorded(store, live, id, text, &origin)?;
    // From here on it is recorded: nothing that fails may keep it from getting somewhere.
    let waited = origin.along.clone();
    let ((sent, along), held_back) = if turn == Turn::Model {
        let brought = Brought::of(store, paths, (id, &agent), &before);
        let said = (called.as_deref().unwrap_or(told), waited);
        let with = (terminals, paths);
        let sent = with_what_is_untold(store, live, with, id, said, (&before, &brought));
        (sent, None)
    } else {
        worktree_noted(store, live, id);
        ((told.to_string(), None), waited)
    };
    let message = Told {
        sent,
        typed: text.to_string(),
        origin: Origin { along, ..origin },
    };
    // The message's number, counted as a fork counts them: every message recorded before it.
    let number = before
        .iter()
        .filter(|event| matches!(event, AgentEvent::UserMessage { .. }))
        .count();
    // The worktree as it stands before the agent can write to it.
    checkpoints::before_message((store, live, paths), id, (number, text));
    handed_over(store, way, message, held_back)
}

/// What the agent of session `id` is sent for `said`, a message to its model: that, and below it all
/// that the model was not told yet. And what of this goes along with the message if it has to be
/// sent again, as `waited` did, which it had from being sent before. `history` is what was recorded
/// until then, and what of it brought the model something.
fn with_what_is_untold(
    store: &Mutex<Store>,
    live: &Live,
    with: (&Terminals, &Paths),
    id: i64,
    (said, waited): (&str, Option<String>),
    history: (&[AgentEvent], &Brought),
) -> (String, Option<String>) {
    let mut along = live.take_held_back(id);
    along.extend(waited);
    along.extend(told_along(store, live, with, id, history));
    // A fork's agent has not heard the conversation it starts from: it is told with its message.
    let earlier = fork::carried(history.0, history.1);
    let said = earlier.map_or_else(
        || said.to_string(),
        |earlier| fork::with_carried(said, &earlier),
    );
    let along = (!along.is_empty()).then(|| along.join("\n\n"));
    let sent: Vec<String> = std::iter::once(said).chain(along.clone()).collect();
    (sent.join("\n\n"), along)
}

/// Starts an agent with `start` and has `send` send it a message, both once more if the agent was
/// gone by the time it was sent, with nothing recorded.
pub(super) fn started_and_sent(
    start: impl Fn() -> Result<()>,
    send: impl Fn() -> Result<Reached>,
) -> Result<Reached> {
    start()?;
    match send() {
        Err(Error::SessionNotRunning(_)) => start().and_then(|()| send()),
        done => done,
    }
}

/// Records `text` for the agent session `id` has, on its way to it from then on, and gives what the
/// session held before it. Refused where it has none, with nothing recorded.
fn recorded<'a>(
    store: &Mutex<Store>,
    live: &'a Live,
    id: i64,
    text: &str,
    origin: &Origin,
) -> Result<(OnItsWay<'a>, Vec<AgentEvent>)> {
    let handover = live.handover(id);
    let _held = lock(&handover);
    let _no_rewind = live.not_taking_back(store, id)?;
    let way = OnItsWay::begin(live, id)?;
    // Under the lock too, so that no message recorded meanwhile is missing: whether a fork's
    // agent, a new role or new company was told of goes by what is recorded.
    let before = lock(store).events(id)?;
    live.note(store, id, origin.recorded(text))?;
    let mut runs = lock(&live.handovers.runs);
    runs.entry(way.run).or_default().begun = true;
    Ok((way, before))
}

/// What the agent of session `id` is told along with a message, below it: what happened in the
/// session's terminal since its last turn, where its worktree was moved, and its role and who works
/// with it, if either changed since its last message, by what was recorded `before` and what of that
/// `brought` the model something. `None` where there is nothing. What of it cannot be recorded or
/// read is left out or told all the same: the message is recorded already, and the session counts as
/// at work until the agent has it.
fn told_along(
    store: &Mutex<Store>,
    live: &Live,
    (terminals, paths): (&Terminals, &Paths),
    id: i64,
    (before, brought): (&[AgentEvent], &Brought),
) -> Option<String> {
    let mut notes = vec![];
    let shared = terminals.take_unshared(id);
    let moved = moved_since(store, live, id);
    if !shared.is_empty() {
        notes.push(format!(
            "<terminal>\nWhat the user ran in this session's terminal since your last turn, with \
             its output:\n{shared}\n</terminal>"
        ));
        let shown = AgentEvent::TerminalShared { text: shared };
        live.note(store, id, shown).ok();
    }
    if let Some((Head(from), Head(to))) = moved {
        notes.push(moved_note(from.as_deref(), to.as_deref()));
        let moved = AgentEvent::WorktreeMoved {
            from,
            to,
            between_turns: true,
        };
        live.note(store, id, moved).ok();
    }
    if let Some((now, previous)) = roles::changed(before, brought) {
        let now = now.as_deref().and_then(roles::find);
        let terms = role_terms(store, paths, id, now);
        notes.push(roles::note(now, terms, previous.as_deref()));
    }
    if parents::regrouped(before, brought) {
        let relations = lock(store).relations(id);
        notes.extend(relations.ok().map(|relations| parents::note(&relations)));
    }
    (!notes.is_empty()).then(|| notes.join("\n\n"))
}

/// Hands `message`, recorded and on its `way`, to where it goes by what became of the run it was
/// recorded for. `held_back`, what it had along and goes without, is kept for the next message,
/// but not where the user stopped the agent: then whoever sent it still has it with all of that.
fn handed_over(
    store: &Mutex<Store>,
    way: OnItsWay<'_>,
    message: Told,
    held_back: Option<String>,
) -> Result<Reached> {
    let (live, id, run) = (way.live, way.id, way.run);
    let handover = live.handover(id);
    let _held = lock(&handover);
    let fate = way.fate();
    drop(way);
    if !matches!(fate, Fate::Runs(_)) && !live.has_begun(id) {
        // Of a turn that never was. Not where another agent is in one, whose it may be.
        live.checkpoints.forget(id);
    }
    if matches!(fate, Fate::Stopped) {
        live.end_leftover_turn(store, id);
        return Err(Error::AgentStopped(id));
    }
    // Before the command goes: the message after it may be sent as soon as its turn is over.
    live.hold_back(id, held_back);
    if let Fate::Runs(commands) = fate {
        live.sent(id, &message.sent);
        // Held until it is noted, so that whatever the agent says to it is taken in after.
        let mut runs = lock(&live.handovers.runs);
        let sent = AgentCommand::UserMessage(message.sent.clone());
        if commands.send(sent).is_ok() {
            runs.entry(run).or_default().untaken.push(message);
            return Ok(Reached::Agent);
        }
        // An agent that takes no more has ended, and its end is still to come: that finds
        // nothing of this one, which waits already.
    }
    queue::waits_too(store, live, id, message, run);
    Ok(Reached::Queue)
}

#[cfg(test)]
mod tests;
