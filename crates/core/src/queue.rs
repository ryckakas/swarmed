//! Messages the user wrote while an agent was busy, waiting for its turn to end.
//!
//! A queue belongs to a session and lives only as long as the core does. When a turn ends well,
//! or the user stops it, the first message is sent as if the user had just typed it; a turn
//! that failed leaves the queue as it is, for the user to decide, and so does an agent that
//! was stopped. The user can also send a waiting message at once, which puts it first and
//! stops the turn under way. Every change is published as an event and not stored: a queue is
//! not part of what was said.
//!
//! A message an agent was given and never took in, because it ended by itself first, waits here
//! again, ahead of the others (`sessions/handover.rs`). Like what a failed turn leaves, it is the
//! user's to send: nothing starts an agent for it, which might end on it each time. Nor does what is
//! sent by itself behind it, such as a schedule's prompt, which waits with it
//! (`Core::deliver_into`).
//!
//! A message the user has open for editing is held. While the first message is held, the queue
//! sends nothing by itself: a send that would have gone is owed, and goes once the hold is let
//! go, with whatever text the edit left. An edit box renews its hold; one that went away with
//! its window lets it lapse, and the owed send goes then.
//!
//! The first session of a task started from a prompt is made before the task is set up, with
//! the prompt waiting in its queue. While a task is set up, its sessions' queues send nothing
//! by themselves; the setup sends them when it finishes well. That message is also kept in the
//! database until it goes (`setup_prompt`), and is put back in the queue after a restart: the
//! queue itself lives in memory.
//!
//! One tool call takes messages out besides: `read_session` (`peers.rs`), for an agent that polls
//! the sessions working for it inside one turn although it is told not to. One that reads session
//! X by a call of its own, as its events show (`peers/own_calls.rs`), is handed, in what the tool
//! answers, the messages X left in its queue, oldest first and a few at a time
//! (`Core::queue_hand_over`). The agent has them then, so they are out of the queue as if sent,
//! and the change is published; but nothing is recorded in the conversation, and no turn starts or
//! ends for them. What waits among them keeps its place. A message the user has open for editing
//! stays, and so does the one kept for a task's setup, and one that waits again with more for its
//! agent than its own text, which only a turn of its own brings; nothing is taken while the
//! session waits for its setup, nor while a turn the user stopped or a message they send at once
//! is to send its first message (`pressing`), under whose lock the messages are taken, so that no
//! turn's end sends one of them meanwhile. Everything else goes only as above, one at a time,
//! never into a turn under way. An agent that looks at other sessions is also told what still
//! waits for it (`Core::queue_notice`): how many messages and from whom, never their text.
//!
//! A queue is this process's, in memory, and a session's tool server reaches the core that
//! started its agent: the one whose queue it is. A message left by a session that another
//! Swarmed runs waits in that one's queue until this run is over (`elsewhere.rs`), and is
//! neither told of nor handed over here.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::agent::{AgentEvent, Auth};
use crate::commands::leaves_mode_alone;
use crate::error::{Error, Result};
use crate::github_mentions::{addresses_in, fresh_list};
use crate::paths::Paths;
use crate::sessions::{Live, Origin, Reached, Told, Turn, in_a_command, send_text, skill_called};
use crate::store::Store;
use crate::terminal::Terminals;
use crate::{Core, PullFix, Scheduled, Watched, lock};

/// A message waiting to be sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueuedMessage {
    /// What the message is referred to by while it waits.
    pub id: u64,
    /// What it says.
    pub text: String,
    /// Whether Swarmed put it there by itself, when the usage limit that stopped the session
    /// reset, as the user asked it to. Absent from what the user wrote.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub at_reset: bool,
    /// Whether Swarmed sent it when the user chose to go on after the session's agent stopped
    /// with an error (`go_on.rs`), and it waits again because the agent never took it in.
    /// Absent from what the user wrote.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub after_error: bool,
    /// The session whose agent left it (`peers.rs`), while this one was busy. Absent from what
    /// the user wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_session: Option<i64>,
    /// The schedule that put it there at its time (`schedules.rs`), while the session was
    /// busy. Absent from what the user wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled: Option<Scheduled>,
    /// What a watch saw on GitHub that put it there (`watches.rs`): `text` is the prompt as
    /// the user wrote it. Absent from what the user wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watched: Option<Watched>,
    /// What of its task's pull request Swarmed put there by itself (`pull_fixes.rs`): `text`
    /// is Swarmed's own line, with nothing GitHub said. Absent from what the user wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_fix: Option<PullFix>,
    /// What the agent is told in place of `text`: a watch's prompt filled in, a pull request's
    /// news, or a skill's call without who wrote it (`peers/tasks.rs`). Never sent to a front
    /// end, and gone once the user edits the message.
    #[serde(skip)]
    pub(crate) filled: Option<String>,
    /// What the agent is told below it besides, from when it was sent to an agent that ended
    /// before it took it in ([`Origin::along`]). Never sent to a front end, and kept when the user
    /// edits the message: none of it is what the message says.
    #[serde(skip)]
    pub(crate) along: Option<String>,
    /// The request of session `from_session` it puts to this one, an architect's, to decide
    /// (`deciding.rs`): it is taken out once that is decided. Never sent to a front end.
    #[serde(skip)]
    pub(crate) asks: Option<String>,
    /// The number of the run it was given to, whose agent ended by itself before it took it in.
    /// Never sent to a front end, and kept when the user edits the message: what the agent ended on
    /// may still be in it.
    #[serde(skip)]
    died_with: Option<u64>,
}

impl QueuedMessage {
    /// Who it is from, as it is recorded once it is sent.
    fn origin(&self) -> Origin {
        Origin {
            at_reset: self.at_reset,
            after_error: self.after_error,
            from_session: self.from_session,
            scheduled: self.scheduled,
            watched: self.watched.clone(),
            pull_fix: self.pull_fix.clone(),
            filled: self.filled.clone(),
            along: self.along.clone(),
            asks: self.asks.clone(),
        }
    }
}

/// Who left a waiting message, as an agent is told of it (`Core::queue_notice`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sender {
    /// Another session's agent.
    Session(i64),
    /// A schedule or a watch of the user's.
    Schedule,
    Watch,
    /// Swarmed, with news of the task's pull request (`pull_fixes.rs`).
    PullFix,
    /// The user: what they wrote, changed, or had Swarmed send when a usage limit reset or
    /// when they chose to go on after an error.
    User,
}

impl Sender {
    fn of(message: &QueuedMessage) -> Self {
        match message {
            QueuedMessage {
                from_session: Some(session),
                ..
            } => Self::Session(*session),
            QueuedMessage {
                scheduled: Some(_), ..
            } => Self::Schedule,
            QueuedMessage {
                watched: Some(_), ..
            } => Self::Watch,
            QueuedMessage {
                pull_fix: Some(_), ..
            } => Self::PullFix,
            _ => Self::User,
        }
    }
}

/// The senders of `waiting` messages, each once, in the order their first message waits,
/// with how many each left.
fn senders(waiting: &[QueuedMessage]) -> Vec<(Sender, usize)> {
    let mut counted: Vec<(Sender, usize)> = Vec::new();
    for sender in waiting.iter().map(Sender::of) {
        match counted.iter_mut().find(|(known, _)| *known == sender) {
            Some((_, count)) => *count += 1,
            None => counted.push((sender, 1)),
        }
    }
    counted
}

/// What is added for an agent that just read session `read`, if that is one of the `senders`
/// of what still waits for it, `many` saying whether more than one message waits: what
/// `read_session` handed over of it is above, and these are not.
fn read_among(senders: &[(Sender, usize)], read: i64, many: bool) -> Option<String> {
    let (_, count) = senders
        .iter()
        .find(|(sender, _)| *sender == Sender::Session(read))?;
    Some(if many {
        format!(" Session {read}, which you just read, sent {count} of them, which are not above.")
    } else {
        format!(" Session {read}, which you just read, sent it, and it is not above.")
    })
}

/// What a session's waiting messages wait for.
#[derive(Debug, Clone, Copy)]
enum Until {
    TurnEnds,
    /// The user has the first one open for editing.
    Edited,
    /// The session's task is being set up, or its setup failed.
    SetUp,
}

impl Until {
    fn said(self, many: bool) -> &'static str {
        match (self, many) {
            (Self::TurnEnds, false) => {
                "It arrives when your turn ends: end your turn to receive it."
            }
            (Self::TurnEnds, true) => {
                "They arrive one at a time, the first when your turn ends: end your turn to \
                 receive them."
            }
            (Self::Edited, false) => {
                "The user is editing it: it arrives once they are done and your turn has ended."
            }
            (Self::Edited, true) => {
                "The user is editing the first: they arrive one at a time once the user is done \
                 and your turn has ended."
            }
            (Self::SetUp, false) => "It arrives once your task is set up.",
            (Self::SetUp, true) => "They arrive one at a time once your task is set up.",
        }
    }
}

/// How long a hold on a waiting message lasts unless it is renewed. An open edit box renews it
/// every few seconds.
pub(crate) const HOLD_FOR: Duration = Duration::from_secs(10);

/// How often a send that was put off for an edit looks again whether the edit is over.
const LOOK_AGAIN: Duration = Duration::from_millis(500);

/// A waiting message the user has open for editing, and when the edit box last said so.
#[derive(Debug, Clone, Copy)]
struct Hold {
    message: u64,
    renewed: Instant,
}

impl Hold {
    fn lasts(&self) -> bool {
        self.renewed.elapsed() < HOLD_FOR
    }
}

/// What `read_session` took out of its caller's queue to hand to its agent
/// ([`Core::queue_hand_over`]).
#[derive(Debug, Default)]
pub(crate) struct Handed {
    /// The messages, in the order they waited, each with where it waited: put back there if
    /// the answer they go with cannot be given.
    taken: Vec<(usize, QueuedMessage)>,
    /// How many more of the sender's messages wait that the next call would take.
    pub(crate) more: usize,
}

impl Handed {
    /// What the messages say, in the order they waited.
    pub(crate) fn texts(&self) -> impl Iterator<Item = &str> {
        self.taken.iter().map(|(_, message)| message.text.as_str())
    }
}

/// The waiting messages of a session that `read_session` never hands over: the one the user
/// has open for editing, by a hold that lasts, the one kept for its task's setup, and any with
/// something the agent is to be told along with it, which a turn of its own brings.
#[derive(Debug, Clone, Copy)]
struct Stays {
    held: Option<u64>,
    kept: Option<u64>,
}

impl Stays {
    fn of(session: i64, kept: &HashMap<i64, u64>, holds: &HashMap<i64, Hold>) -> Self {
        let held = holds.get(&session).filter(|hold| hold.lasts());
        Self {
            held: held.map(|hold| hold.message),
            kept: kept.get(&session).copied(),
        }
    }

    /// Whether `message` may be handed over, as far as these say.
    fn lets(self, message: &QueuedMessage) -> bool {
        let stays = Some(message.id) == self.held || Some(message.id) == self.kept;
        !stays && message.along.is_none()
    }
}

/// The runs whose turn the user stopped, one for each session at most. A mark counts for the run
/// it was made for alone: an agent may end in the turn and never end that, and the mark that is
/// left says nothing of the next one's turns.
#[derive(Debug, Default)]
pub(crate) struct Pressing(HashMap<i64, u64>);

impl Pressing {
    /// Marks the turn run number `run` of session `id` is in as stopped by the user.
    pub(crate) fn insert(&mut self, id: i64, run: u64) {
        self.0.insert(id, run);
    }

    /// Whether the turn run number `run` of session `id` is in is marked.
    fn marks(&self, id: i64, run: u64) -> bool {
        self.0.get(&id) == Some(&run)
    }

    /// Takes the mark off the turn run number `run` of session `id` was in, and says whether it
    /// had one.
    pub(crate) fn take(&mut self, id: i64, run: u64) -> bool {
        let marked = self.marks(id, run);
        if marked {
            self.0.remove(&id);
        }
        marked
    }

    /// Takes any mark off session `id`.
    pub(crate) fn forget(&mut self, id: i64) {
        self.0.remove(&id);
    }

    /// Whether any run of session `id` has a mark.
    #[cfg(test)]
    pub(crate) fn contains<Id>(&self, id: &Id) -> bool
    where
        i64: std::borrow::Borrow<Id>,
        Id: std::hash::Hash + Eq,
    {
        self.0.contains_key(id)
    }
}

/// Every session's queue.
#[derive(Debug, Default)]
pub(crate) struct Queues {
    waiting: Mutex<HashMap<i64, Vec<QueuedMessage>>>,
    /// The waiting message of each session that the user has open for editing. Where it is
    /// held with others, its lock is taken after `kept`'s and before `waiting`'s.
    holds: Mutex<HashMap<i64, Hold>>,
    /// The sessions whose first message would have been sent but was held: it goes once the
    /// hold is gone.
    owed: Mutex<HashSet<i64>>,
    /// The sessions whose turn the user stopped, which sends their first waiting message the
    /// moment it ends. Also held while a turn's end is dealt with and while a message is sent
    /// from the queue at once, so that the two cannot both send one. Never while an agent's end
    /// is: a message being sent is checkpointed under this, which can take a while.
    pressing: Mutex<Pressing>,
    /// The sessions of each task being set up here, by the task: their queues send nothing by
    /// themselves until the setup is over.
    setting_up: Mutex<HashMap<i64, Vec<i64>>>,
    /// The waiting message of each session that it was made with and waits for its task's
    /// setup, by its id: kept in the database until it goes. Its lock is taken before the
    /// store's and `waiting`'s, never after.
    kept: Mutex<HashMap<i64, u64>>,
    ids: AtomicU64,
}

impl Queues {
    fn list(&self, session: i64) -> Vec<QueuedMessage> {
        lock(&self.waiting)
            .get(&session)
            .cloned()
            .unwrap_or_default()
    }

    /// The addresses of the pull requests and issues the waiting messages of every session
    /// mention, each once.
    pub(crate) fn addresses_waiting(&self) -> Vec<String> {
        let waiting = lock(&self.waiting);
        let mut addresses: Vec<String> = waiting
            .values()
            .flatten()
            .flat_map(|message| addresses_in(&message.text))
            .collect();
        addresses.sort();
        addresses.dedup();
        addresses
    }

    /// Whether a message is waiting to be sent to the session.
    pub(crate) fn is_waiting(&self, session: i64) -> bool {
        let waiting = lock(&self.waiting);
        waiting.get(&session).is_some_and(|queue| !queue.is_empty())
    }

    /// Puts a message last in the queue, from whom `origin` says: behind what waits already,
    /// what the user queued among it. Returns the id it waits by.
    pub(crate) fn push(&self, session: i64, text: &str, origin: Origin) -> u64 {
        let message = self.message(text, origin);
        let id = message.id;
        lock(&self.waiting)
            .entry(session)
            .or_default()
            .push(message);
        id
    }

    /// Puts a message first in the queue, ahead of those waiting, from whom `origin` says.
    fn push_front(&self, session: i64, text: &str, origin: Origin) {
        let message = self.message(text, origin);
        lock(&self.waiting)
            .entry(session)
            .or_default()
            .insert(0, message);
    }

    /// Puts the message that continues a session when the usage limit that stopped it resets
    /// first in its queue: what the user queued meanwhile goes after it.
    pub(crate) fn push_front_at_reset(&self, session: i64, text: &str) {
        let origin = Origin {
            at_reset: true,
            ..Origin::default()
        };
        self.push_front(session, text, origin);
    }

    fn message(&self, text: &str, origin: Origin) -> QueuedMessage {
        let id = self.ids.fetch_add(1, Ordering::Relaxed) + 1;
        QueuedMessage {
            id,
            text: text.to_string(),
            at_reset: origin.at_reset,
            after_error: origin.after_error,
            from_session: origin.from_session,
            scheduled: origin.scheduled,
            watched: origin.watched,
            pull_fix: origin.pull_fix,
            filled: origin.filled,
            along: origin.along,
            asks: origin.asks,
            died_with: None,
        }
    }

    /// Puts back messages an agent was given and never took in, in the order of `told`: of run
    /// number `run`, if that ended by itself. First, or right behind those that wait again of the
    /// same run if they were given to it `after`.
    fn put_again(&self, session: i64, told: &[Told], run: Option<u64>, after: bool) {
        let again = |told: &Told| QueuedMessage {
            died_with: run,
            ..self.message(&told.typed, told.origin.clone())
        };
        let mut waiting = lock(&self.waiting);
        let queue = waiting.entry(session).or_default();
        let last = queue.iter().rposition(|it| after && it.died_with == run);
        let at = last.map_or(0, |last| last + 1);
        queue.splice(at..at, told.iter().map(again));
    }

    /// Whether an agent ended by itself on the session's first waiting message.
    pub(crate) fn agent_died_on_first(&self, session: i64) -> bool {
        let waiting = lock(&self.waiting);
        let first = waiting.get(&session).and_then(|queue| queue.first());
        first.is_some_and(|message| message.died_with.is_some())
    }

    /// Takes out the messages that go on after an error and that no agent took in, but one the
    /// user has open for editing, which is about to be their own.
    pub(crate) fn take_after_error(&self, session: i64) -> Vec<QueuedMessage> {
        let open = {
            let holds = lock(&self.holds);
            let hold = holds.get(&session).filter(|hold| hold.lasts());
            hold.map(|hold| hold.message)
        };
        let mut waiting = lock(&self.waiting);
        let queue = waiting.entry(session).or_default();
        let goes_on = |it: &mut QueuedMessage| it.after_error && open != Some(it.id);
        queue.extract_if(.., goes_on).collect()
    }

    /// Whether message `id` still waits in the session's queue.
    pub(crate) fn holds(&self, session: i64, id: u64) -> bool {
        self.list(session).iter().any(|message| message.id == id)
    }

    /// Whether a message schedule `schedule` put there waits in the session's queue.
    pub(crate) fn holds_scheduled(&self, session: i64, schedule: i64) -> bool {
        let of = |message: &QueuedMessage| {
            message
                .scheduled
                .is_some_and(|scheduled| scheduled.schedule == schedule)
        };
        self.list(session).iter().any(of)
    }

    /// Gives a waiting message new text, which makes it the user's own; text with nothing in
    /// it takes the message out.
    fn edit(&self, session: i64, id: u64, text: &str) {
        let mut waiting = lock(&self.waiting);
        let queue = waiting.entry(session).or_default();
        if text.trim().is_empty() {
            queue.retain(|message| message.id != id);
        } else if let Some(message) = queue.iter_mut().find(|message| message.id == id) {
            message.text = text.to_string();
            // The user's own words now, whatever put the message there.
            message.at_reset = false;
            message.after_error = false;
            message.from_session = None;
            message.scheduled = None;
            message.watched = None;
            message.pull_fix = None;
            message.filled = None;
            message.asks = None;
        }
    }

    /// Puts a waiting message first, the others keeping their order. `false` if it is no
    /// longer waiting.
    fn to_front(&self, session: i64, id: u64) -> bool {
        let mut waiting = lock(&self.waiting);
        let Some(queue) = waiting.get_mut(&session) else {
            return false;
        };
        let Some(at) = queue.iter().position(|message| message.id == id) else {
            return false;
        };
        queue[..=at].rotate_right(1);
        true
    }

    /// The sessions whose first waiting message goes as soon as their turn ends. Neither a
    /// turn's end nor a message sent at once sends from a queue while this is held.
    pub(crate) fn pressing(&self) -> MutexGuard<'_, Pressing> {
        lock(&self.pressing)
    }

    /// Holds a waiting message while the user edits it, or renews the hold. `false` if it is no
    /// longer waiting.
    fn hold(&self, session: i64, id: u64) -> bool {
        if !self.list(session).iter().any(|message| message.id == id) {
            return false;
        }
        let hold = Hold {
            message: id,
            renewed: Instant::now(),
        };
        lock(&self.holds).insert(session, hold);
        true
    }

    /// Lets go of the hold on a waiting message, if it has one.
    fn let_go(&self, session: i64, id: u64) {
        let mut holds = lock(&self.holds);
        if holds.get(&session).is_some_and(|hold| hold.message == id) {
            holds.remove(&session);
        }
    }

    /// Whether the session's first waiting message is held, by a hold that has not lapsed.
    fn first_held(&self, session: i64) -> bool {
        let first = self.list(session).first().map(|message| message.id);
        let holds = lock(&self.holds);
        let hold = holds.get(&session).filter(|hold| hold.lasts());
        first.is_some() && hold.map(|hold| hold.message) == first
    }

    /// Notes that the session's first message would have been sent now. `true` if that was
    /// not noted already.
    fn owe(&self, session: i64) -> bool {
        lock(&self.owed).insert(session)
    }

    fn is_owed(&self, session: i64) -> bool {
        lock(&self.owed).contains(&session)
    }

    /// Takes back what was owed to the session. `true` if anything was.
    fn settle(&self, session: i64) -> bool {
        lock(&self.owed).remove(&session)
    }

    /// Takes waiting message `id` out of the queue, if it is still there.
    fn take(&self, session: i64, id: u64) -> Option<QueuedMessage> {
        let mut waiting = lock(&self.waiting);
        let queue = waiting.get_mut(&session)?;
        let at = queue.iter().position(|message| message.id == id)?;
        Some(queue.remove(at))
    }

    fn take_first(&self, session: i64) -> Option<QueuedMessage> {
        let mut waiting = lock(&self.waiting);
        let queue = waiting.get_mut(&session)?;
        (!queue.is_empty()).then(|| queue.remove(0))
    }

    pub(crate) fn put_back(&self, session: i64, message: QueuedMessage) {
        lock(&self.waiting)
            .entry(session)
            .or_default()
            .insert(0, message);
    }

    /// Takes out of the session's queue the oldest `most` of the messages session `sender`'s
    /// agent left there, for `read_session` to hand to its agent, and counts how many more of
    /// them the next call would take. What [`Stays`] stays, and so does every other message,
    /// in its place.
    fn take_left_by(&self, session: i64, sender: i64, most: usize) -> Handed {
        // Held together, so that no edit starts on a message as it is taken.
        let kept = lock(&self.kept);
        let holds = lock(&self.holds);
        let mut waiting = lock(&self.waiting);
        let stays = Stays::of(session, &kept, &holds);
        let Some(queue) = waiting.get_mut(&session) else {
            return Handed::default();
        };
        let left_by =
            |message: &QueuedMessage| message.from_session == Some(sender) && stays.lets(message);
        let places: Vec<usize> = (0..queue.len()).filter(|at| left_by(&queue[*at])).collect();
        let more = places.len().saturating_sub(most);
        // From the last, so that each place is still where its message is.
        let mut taken: Vec<(usize, QueuedMessage)> = places
            .into_iter()
            .take(most)
            .rev()
            .map(|at| (at, queue.remove(at)))
            .collect();
        taken.reverse();
        Handed { taken, more }
    }

    /// Takes out of every queue the messages that put a request to an architect it need not be
    /// asked about any more, as `over` says of the architect's session, the asking one and its
    /// request, but one the user has open for editing. Says whose queues changed.
    pub(crate) fn take_asks(&self, over: impl Fn(i64, i64, &str) -> bool) -> Vec<i64> {
        let holds = lock(&self.holds);
        let mut waiting = lock(&self.waiting);
        let edited = |session: &i64, message: &QueuedMessage| {
            let hold = holds.get(session).filter(|hold| hold.lasts());
            hold.is_some_and(|hold| hold.message == message.id)
        };
        let gone = |session: &i64, message: &QueuedMessage| {
            let asks = message.from_session.zip(message.asks.as_deref());
            asks.is_some_and(|(asking, request)| over(*session, asking, request))
        };
        let changed = waiting.iter_mut().filter_map(|(session, queue)| {
            let before = queue.len();
            queue.retain(|message| !gone(session, message) || edited(session, message));
            (queue.len() != before).then_some(*session)
        });
        changed.collect()
    }

    /// Puts messages [`Queues::take_left_by`] took back where they waited, in the order they
    /// waited: each at its place, or last if the queue has grown shorter since.
    fn put_back_at(&self, session: i64, taken: Vec<(usize, QueuedMessage)>) {
        let mut waiting = lock(&self.waiting);
        let queue = waiting.entry(session).or_default();
        for (at, message) in taken {
            let at = at.min(queue.len());
            queue.insert(at, message);
        }
    }

    pub(crate) fn clear(&self, session: i64) {
        lock(&self.waiting).remove(&session);
        lock(&self.holds).remove(&session);
        lock(&self.owed).remove(&session);
        lock(&self.kept).remove(&session);
    }

    /// Holds the queues of `sessions`, those of `task`, while the task is set up.
    pub(crate) fn hold_for_setup(&self, task: i64, sessions: &[i64]) {
        lock(&self.setting_up).insert(task, sessions.to_vec());
    }

    /// Lets go of the queues of `task`'s sessions: its setup is over.
    pub(crate) fn release_for_setup(&self, task: i64) {
        lock(&self.setting_up).remove(&task);
    }

    /// Whether the session's queue waits for its task's setup.
    pub(crate) fn held_for_setup(&self, session: i64) -> bool {
        let setting_up = lock(&self.setting_up);
        setting_up
            .values()
            .any(|sessions| sessions.contains(&session))
    }

    /// The sessions of `task` whose queues wait for its setup.
    pub(crate) fn held_of(&self, task: i64) -> Vec<i64> {
        lock(&self.setting_up)
            .get(&task)
            .cloned()
            .unwrap_or_default()
    }

    /// Adds `session` to those of `task` whose queues wait for its setup.
    fn hold_too(&self, task: i64, session: i64) {
        lock(&self.setting_up)
            .entry(task)
            .or_default()
            .push(session);
    }

    // The message a session keeps for its task's setup is in two places: here, and in the
    // database, which is where it is found again after a restart. Each change to either is
    // made under the lock on `kept`, and so is each look at both: a look made between the
    // two halves of a change found the message in the database and not here, and put it back
    // in the queue after it had gone to the agent.

    /// Puts `text` last in the session's queue as the message it keeps for its task's setup,
    /// from whom `origin` says, and keeps it in the database until it goes. The database keeps
    /// the text, and what a watch saw if one sent it, never what its agent is told in its place:
    /// after a restart a watch's prompt goes unfilled, with the line that names what it saw
    /// (`Origin::kept_again`), and any other as the user's own (`keep_again`).
    fn keep(&self, store: &Mutex<Store>, session: i64, text: &str, origin: Origin) -> Result<()> {
        let mut kept = lock(&self.kept);
        lock(store).session_keep_setup_prompt(session, Some(text), origin.watched.as_ref())?;
        let message = self.message(text, origin);
        kept.insert(session, message.id);
        lock(&self.waiting)
            .entry(session)
            .or_default()
            .push(message);
        Ok(())
    }

    /// Puts the message the database keeps for the session's task's setup first in its queue,
    /// unless it is kept here already. `true` if it was put there.
    fn keep_again(&self, store: &Mutex<Store>, session: i64) -> Result<bool> {
        let mut kept = lock(&self.kept);
        if kept.contains_key(&session) {
            return Ok(false);
        }
        let Some((text, watched)) = lock(store).session_setup_kept(session)? else {
            return Ok(false);
        };
        let message = self.message(&text, Origin::kept_again(&text, watched));
        kept.insert(session, message.id);
        lock(&self.waiting)
            .entry(session)
            .or_default()
            .insert(0, message);
        Ok(true)
    }

    /// Forgets message `id`, taken out of the session's queue, as the one kept for its task's
    /// setup, if it is: in the database, then here. `true` if it was. One the database cannot
    /// forget stays kept here too, so that it is not put back in the queue.
    fn unkeep(&self, store: &Mutex<Store>, session: i64, id: u64) -> Result<bool> {
        let mut kept = lock(&self.kept);
        if kept.get(&session) != Some(&id) {
            return Ok(false);
        }
        lock(store).session_keep_setup_prompt(session, None, None)?;
        kept.remove(&session);
        Ok(true)
    }

    /// Whether message `id`, taken out of the session's queue, is the one kept for its task's
    /// setup and the database no longer keeps it: another Swarmed has sent it. It is no longer
    /// kept here either then.
    fn kept_went_elsewhere(&self, store: &Mutex<Store>, session: i64, id: u64) -> bool {
        let mut kept = lock(&self.kept);
        if kept.get(&session) != Some(&id) {
            return false;
        }
        // One that cannot be read is taken to be kept still: better sent than lost.
        let gone = matches!(lock(store).session_setup_prompt(session), Ok(None));
        if gone {
            kept.remove(&session);
        }
        gone
    }

    /// Keeps the database in step with an edit of message `id`, if it is the one the session
    /// keeps for its task's setup: its new text, or nothing once text with nothing in it took
    /// it out.
    fn kept_edited(&self, store: &Mutex<Store>, session: i64, id: u64, text: &str) -> Result<()> {
        if text.trim().is_empty() {
            return self.unkeep(store, session, id).map(drop);
        }
        let kept = lock(&self.kept);
        if kept.get(&session) == Some(&id) {
            // Edited, it is the user's own: what a watch saw goes.
            lock(store).session_keep_setup_prompt(session, Some(text), None)?;
        }
        Ok(())
    }

    /// The id of the message the session keeps for its task's setup, if it is in the queue.
    fn kept_of(&self, session: i64) -> Option<u64> {
        lock(&self.kept).get(&session).copied()
    }
}

/// What sending from a queue needs, owned, so that a send put off for an edit can be made later.
#[derive(Clone)]
pub(crate) struct Outbox {
    pub(crate) store: Arc<Mutex<Store>>,
    pub(crate) live: Arc<Live>,
    pub(crate) terminals: Arc<Terminals>,
    pub(crate) paths: Paths,
}

/// Tells every front end what a session's queue now holds.
pub(crate) fn publish(store: &Mutex<Store>, live: &Live, session: i64) -> Result<()> {
    let messages = live.queues.list(session);
    live.note(store, session, AgentEvent::Queue { messages })
}

/// Puts messages the session's agent was given and never took in back at the front of the session's
/// queue, in the order it was given them, each as typed and from whom it was. They wait there as any
/// message, but that nothing sent by itself starts an agent for one whose agent ended by itself,
/// which was run number `died` then.
pub(crate) fn wait_again(
    store: &Mutex<Store>,
    live: &Live,
    session: i64,
    told: &[Told],
    died: Option<u64>,
) {
    if told.is_empty() {
        return;
    }
    live.queues.put_again(session, told, died, false);
    // An error only means the session is gone, and its queue with it.
    publish(store, live, session).ok();
}

/// Puts back `message` as [`wait_again`] does, which was on its way to run number `run` when that
/// ended by itself: behind those the run was given before it.
pub(crate) fn waits_too(store: &Mutex<Store>, live: &Live, session: i64, message: Told, run: u64) {
    live.queues.put_again(session, &[message], Some(run), true);
    // An error only means the session is gone, and its queue with it.
    publish(store, live, session).ok();
}

/// Sends the session's first waiting message, if it has one, and says which one an agent has now.
/// A message that cannot be sent, because the agent is not running or the user stops it meanwhile,
/// goes back to the front of the queue; one whose agent ends by itself is there again as another
/// (`sessions/handover.rs`). One the user has open for editing is not sent: it is owed, and goes
/// once the edit is over.
pub(crate) fn send_next(outbox: &Outbox, session: i64) -> Result<Option<u64>> {
    let (store, live) = (&*outbox.store, &*outbox.live);
    if live.queues.first_held(session) {
        if live.queues.owe(session) {
            wait_for_edit(outbox.clone(), session);
        }
        return Ok(None);
    }
    let Some(message) = live.queues.take_first(session) else {
        return Ok(None);
    };
    let id = message.id;
    if live.queues.kept_went_elsewhere(store, session, id) {
        return publish(store, live, session).map(|()| None);
    }
    // Whatever was owed is being sent now.
    live.queues.settle(session);
    let with = (&*outbox.terminals, &outbox.paths);
    // The pull requests and issues it mentions as they are now, not as when it was typed.
    let text = fresh_list(&message.text, &live.github);
    let sent = send_text(store, live, with, session, &text, message.origin());
    if sent.is_err() {
        live.queues.put_back(session, message);
    } else {
        // An error only means the session is gone, and what it kept with it.
        live.queues.unkeep(store, session, id).ok();
    }
    publish(store, live, session)?;
    sent.map(|reached| (reached == Reached::Agent).then_some(id))
}

/// Sends the session's first waiting message, as a turn's end does: not while its task is
/// set up, which sends it once it is over.
pub(crate) fn send_next_by_itself(outbox: &Outbox, session: i64) -> Result<Option<u64>> {
    if outbox.live.queues.held_for_setup(session) {
        return Ok(None);
    }
    send_next(outbox, session)
}

/// Looks again every [`LOOK_AGAIN`] whether the edit that holds back an owed send is over, for
/// an edit box that went away without letting go: its hold lapses and the send goes. Without
/// a runtime nothing looks: letting go sends it then.
fn wait_for_edit(outbox: Outbox, session: i64) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    runtime.spawn(async move {
        while outbox.live.queues.is_owed(session) {
            tokio::time::sleep(LOOK_AGAIN).await;
            send_owed(&outbox, session).ok();
        }
    });
}

/// Sends the session's first waiting message if a send was owed and the edit that held it back
/// is over. Not while the agent is busy again: the end of that turn sends it.
fn send_owed(outbox: &Outbox, session: i64) -> Result<()> {
    let queues = &outbox.live.queues;
    // Held until the message has gone: nothing else sends from the queue meanwhile.
    let _pressing = queues.pressing();
    if queues.first_held(session) || !queues.settle(session) {
        return Ok(());
    }
    if outbox.live.engaged(&outbox.store, session) {
        return Ok(());
    }
    send_next_by_itself(outbox, session).map(drop)
}

impl Core {
    /// The messages waiting for the session's agent, in the order they will be sent. The
    /// message the session was made with and keeps for its task's setup is among them, also
    /// after a restart.
    pub fn session_queue(&self, id: i64) -> Result<Vec<QueuedMessage>> {
        self.session(id)?;
        self.queue_kept_again(id)?;
        Ok(self.live.queues.list(id))
    }

    /// What session `id`'s agent is told of the messages waiting in its own queue, at the end
    /// of what a tool that looks at other sessions answers: how many wait, from whom, and
    /// when they arrive. `None` when nothing waits. Where `reading` is the session the agent
    /// just read and one of the senders, it is said that what that one sent is not in the
    /// answer, since the agent is looking for what that session told it. Never that reading
    /// a session would hand its messages over: agents are not to poll for them.
    ///
    /// Never a message's text, and only a look: nothing is taken, sent, stored or published,
    /// so it is safe whoever calls the tool, a sub-agent or a script too. It reads this
    /// process's queue as it is, without putting back a message kept for a setup
    /// ([`Core::session_queue`] does that), and holds no lock of the queue's while it reads
    /// the store.
    pub fn queue_notice(&self, id: i64, reading: Option<i64>) -> Result<Option<String>> {
        let waiting = self.live.queues.list(id);
        if waiting.is_empty() {
            return Ok(None);
        }
        let until = if self.waits_for_setup(id)? {
            Until::SetUp
        } else if self.live.queues.first_held(id) {
            Until::Edited
        } else {
            Until::TurnEnds
        };
        let senders = senders(&waiting);
        let from: Vec<String> = senders
            .iter()
            .map(|(sender, count)| format!("{count} from {}", self.sender_named(*sender)))
            .collect();
        let many = waiting.len() > 1;
        let notice = if many {
            format!(
                "{} messages wait in your queue: {}. {}",
                waiting.len(),
                from.join(", "),
                until.said(true)
            )
        } else {
            let from = from.concat();
            let from = from.trim_start_matches("1 ");
            format!(
                "1 message waits in your queue, {from}. {}",
                until.said(false)
            )
        };
        let read = reading.and_then(|read| read_among(&senders, read, many));
        Ok(Some(notice + &read.unwrap_or_default()))
    }

    /// Whether a message session `sender`'s agent left waits in session `id`'s queue: what
    /// [`Core::queue_hand_over`] would look at, before anything more is asked.
    pub(crate) fn queue_waits_from(&self, id: i64, sender: i64) -> bool {
        let waiting = self.live.queues.list(id);
        waiting
            .iter()
            .any(|message| message.from_session == Some(sender))
    }

    /// Whether session `id`'s queue waits for its task's setup: one set up here now, or the
    /// message the session was made with waits for it.
    pub(crate) fn waits_for_setup(&self, id: i64) -> Result<bool> {
        Ok(self.live.queues.held_for_setup(id) || self.session(id)?.waits_for_setup)
    }

    /// Takes out of session `id`'s queue the oldest `most` messages session `sender`'s agent
    /// left there, for `read_session` to hand them to `id`'s agent in what it answers
    /// (`peers.rs`). They are out of the queue then, as if sent, and the change is published;
    /// nothing is recorded in the conversation, no turn starts, and the session's status,
    /// unread flag and mark stay as they are. What waits among them keeps its place. Also says
    /// how many more of `sender`'s the next call would take.
    ///
    /// Not the message the user has open for editing, nor the one kept for the task's setup, nor
    /// one with something the agent is to be told along with it ([`QueuedMessage::along`]);
    /// nothing while the queue waits for that setup, nor while a turn the user stopped or a
    /// message they send at once is to send its first message (`pressing`). They are taken
    /// under that lock, so that no turn's end sends one of them meanwhile. What cannot be
    /// handed over after all goes back with [`Core::queue_hand_back`].
    pub(crate) fn queue_hand_over(&self, id: i64, sender: i64, most: usize) -> Result<Handed> {
        // Read before any lock of the queue's: the store is never read under one.
        if self.waits_for_setup(id)? {
            return Ok(Handed::default());
        }
        let pressing = self.live.queues.pressing();
        let run = self.live.run_of(id);
        if run.is_some_and(|run| pressing.marks(id, run)) {
            return Ok(Handed::default());
        }
        let handed = self.live.queues.take_left_by(id, sender, most);
        drop(pressing);
        if !handed.taken.is_empty() {
            // Only front ends are told, and an error only means none hears: they stay taken.
            publish(&self.store, &self.live, id).ok();
        }
        Ok(handed)
    }

    /// Puts what [`Core::queue_hand_over`] took back where it waited, for an answer that could
    /// not be given: nothing is lost.
    pub(crate) fn queue_hand_back(&self, id: i64, handed: Handed) {
        if handed.taken.is_empty() {
            return;
        }
        self.live.queues.put_back_at(id, handed.taken);
        // An error only means the session is gone, and its queue with it.
        publish(&self.store, &self.live, id).ok();
    }

    fn sender_named(&self, sender: Sender) -> String {
        match sender {
            Sender::Session(id) => match self.session(id) {
                Ok(session) if !session.title.is_empty() => {
                    format!("session {id} (\"{}\")", session.title)
                }
                _ => format!("session {id}"),
            },
            Sender::Schedule => "a schedule of the user's".to_string(),
            Sender::Watch => "a watch of the user's".to_string(),
            Sender::PullFix => "Swarmed, with news of this task's pull request".to_string(),
            Sender::User => "the user".to_string(),
        }
    }

    /// Puts `text`, the message a new session is made with, from whom `origin` says, in its
    /// queue to wait for its task's setup, and keeps it in the database until it goes. Only its
    /// text is kept there: one that waits through a restart goes as the user's, without its
    /// origin.
    pub(crate) fn keep_for_setup(
        &self,
        task: i64,
        id: i64,
        text: &str,
        origin: Origin,
    ) -> Result<()> {
        self.live.queues.keep(&self.store, id, text, origin)?;
        self.live.queues.hold_too(task, id);
        self.github_follow_waiting();
        publish(&self.store, &self.live, id)
    }

    /// Puts the message the session keeps for its task's setup back first in its queue, where
    /// a restart or closing the session took it out. Not while another Swarmed sets the task
    /// up: the message waits in that one's queue.
    pub(crate) fn queue_kept_again(&self, id: i64) -> Result<()> {
        // Looked at first without the lock, since most sessions keep nothing; `keep_again`
        // looks again under it.
        if self.live.queues.kept_of(id).is_some() {
            return Ok(());
        }
        if self.store().session_setup_prompt(id)?.is_none() {
            return Ok(());
        }
        let session = self.session(id)?;
        let task = self.store().task_by_id(session.task_id)?;
        if task.is_some_and(|task| self.setup_runs_elsewhere(&task)) {
            return Ok(());
        }
        if self.live.queues.keep_again(&self.store, id)? {
            self.github_follow_waiting();
            publish(&self.store, &self.live, id)?;
        }
        Ok(())
    }

    /// Adds a message to the end of the session's queue and returns the queue. A command
    /// Swarmed does not send on is refused here as it is when sent: [`Error::TerminalOnly`].
    pub fn session_enqueue(&self, id: i64, text: &str) -> Result<Vec<QueuedMessage>> {
        self.enqueue_from(id, text, None)
    }

    /// Adds a message to the end of the session's queue, left by session `from_session`'s agent
    /// if it is given, else the user's, as [`Core::session_enqueue`] does.
    pub(crate) fn enqueue_from(
        &self,
        id: i64,
        text: &str,
        from_session: Option<i64>,
    ) -> Result<Vec<QueuedMessage>> {
        self.enqueue_as(id, text, Origin::from_session(from_session))
    }

    /// Adds a message to the end of the session's queue, from whom `origin` says, as
    /// [`Core::session_enqueue`] does.
    pub(crate) fn enqueue_as(
        &self,
        id: i64,
        text: &str,
        origin: Origin,
    ) -> Result<Vec<QueuedMessage>> {
        self.may_wait(id, text)?;
        if text.trim().is_empty() {
            return Err(Error::EmptyMessage);
        }
        self.live.queues.push(id, text, origin);
        self.queued_for(id);
        self.github_follow_waiting();
        self.queue_changed(id)
    }

    /// Gives a waiting message new text and returns the queue. Text with nothing in it takes
    /// the message out; a message that has been sent meanwhile is left alone. A command
    /// Swarmed does not send on is refused, and the message stays as it was. Either way the
    /// edit is over: a hold on the message is let go, and a send owed meanwhile goes now. That
    /// send failing does not undo the edit: the message is back in the queue then.
    pub fn session_queue_edit(
        &self,
        id: i64,
        message: u64,
        text: &str,
    ) -> Result<Vec<QueuedMessage>> {
        let edited = self.may_wait(id, text);
        if edited.is_ok() {
            self.live.queues.edit(id, message, text);
            self.live
                .queues
                .kept_edited(&self.store, id, message, text)?;
            self.github_follow_waiting();
        }
        self.live.queues.let_go(id, message);
        send_owed(&self.outbox(), id).ok();
        edited?;
        self.queue_changed(id)
    }

    /// Holds a waiting message while the user edits it, or renews the hold. While the first
    /// message is held, the queue sends nothing by itself; a hold that is not renewed within ten
    /// seconds lapses. `false` if the message is no longer waiting.
    pub fn session_queue_hold(&self, id: i64, message: u64) -> Result<bool> {
        self.session(id)?;
        Ok(self.live.queues.hold(id, message))
    }

    /// Lets go of a waiting message the user had open for editing and left as it was. A send
    /// owed meanwhile goes now, with the message's text as it is.
    pub fn session_queue_let_go(&self, id: i64, message: u64) -> Result<()> {
        self.session(id)?;
        self.live.queues.let_go(id, message);
        send_owed(&self.outbox(), id)
    }

    /// Sends the first waiting message now, instead of when a turn ends. For a queue left
    /// standing by a turn that failed or an agent that was stopped. A message the user has
    /// open for editing waits until the edit is over.
    pub fn session_send_queued(&self, id: i64) -> Result<()> {
        send_next(&self.outbox(), id).map(drop)
    }

    /// Sends a waiting message now, ahead of the others. A turn under way is stopped first and
    /// the message goes the moment that turn has ended, however it ends; an agent that is not
    /// running is started. A message that has been sent meanwhile is left alone. Refused while the
    /// agent's program is being replaced, as [`Core::session_resume_queue`] is. Must be called from
    /// within a tokio runtime.
    pub fn session_send_now(&self, id: i64, message: u64, auth: Auth) -> Result<()> {
        let waits = |queue: Vec<QueuedMessage>| queue.iter().any(|queued| queued.id == message);
        if !waits(self.live.queues.list(id)) {
            return Ok(());
        }
        // A session can count as busy with no agent running, left so by a Swarmed that ended
        // in the middle of a turn: there is no turn to stop then.
        let running = self.live.is_running(id);
        self.start_for_queue(id, auth)?;
        // Held from putting it first to sending it: a turn that ends meanwhile sends it then.
        let pressing = self.live.queues.pressing();
        if !self.live.queues.to_front(id, message) {
            return Ok(());
        }
        self.send_first_now(id, running, pressing)
    }

    /// Sends `text` now, ahead of the messages waiting, as [`Core::session_send_now`] does for
    /// one of them: in one step, so that no turn can end between its being put first and its
    /// being sent. A command Swarmed does not send on is refused, as when it is queued. Must be
    /// called from within a tokio runtime.
    pub fn session_send_text_now(&self, id: i64, text: &str, auth: Auth) -> Result<()> {
        self.may_wait(id, text)?;
        if text.trim().is_empty() {
            return Err(Error::EmptyMessage);
        }
        let running = self.live.is_running(id);
        self.session_start(id, auth)?;
        let pressing = self.live.queues.pressing();
        self.live.queues.push_front(id, text, Origin::default());
        self.send_first_now(id, running, pressing)
    }

    /// Sends the session's first waiting message now: if a turn is under way, it is stopped and
    /// the message goes when it has ended (marked in `pressing`, held from before the message
    /// was put first); else at once, a site question open after the turn or not
    /// ([`Live::agent_busy`]). `running` is whether the agent ran before this.
    fn send_first_now(
        &self,
        id: i64,
        running: bool,
        mut pressing: MutexGuard<'_, Pressing>,
    ) -> Result<()> {
        publish(&self.store, &self.live, id)?;
        let busy = self.live.agent_busy(&self.store, id);
        if running && busy {
            let run = self.live.interrupt(id)?;
            pressing.insert(id, run);
            return Ok(());
        }
        send_next(&self.outbox(), id).map(drop)
    }

    /// Tells a waiting message to the session's agent now, in the middle of its turn, without
    /// stopping it: for an agent that takes a message into the turn under way, at its next
    /// step (`AgentInfo::hears_mid_turn`). It is recorded where the agent says it heard it,
    /// and an open request stays open. An agent between turns gets it as any message. A
    /// message no longer waiting is left alone.
    ///
    /// In the turn of a command that the agent carries out itself, such as `/compact`, no message
    /// is taken in: one told then is put first in the queue, and goes as that turn ends, with all
    /// that its model is still to be told. Such a command goes as it is when told in another turn,
    /// and what it had along waits for the next message (`sessions/handover.rs`).
    ///
    /// As tried with Claude Code 2.1.330: a `user` line written mid-turn is taken in after the
    /// tool under way, answered in the same turn, and an open `can_use_tool` request stays open.
    pub fn session_tell_now(&self, id: i64, message: u64) -> Result<()> {
        let session = self.session(id)?;
        if !self.agents_now().hears_mid_turn(&session.agent) {
            return Err(Error::HearsNoMessageMidTurn(session.agent));
        }
        // Held throughout: no turn's end sends from the queue meanwhile.
        let _pressing = self.live.queues.pressing();
        let busy = self.live.is_running(id) && self.live.agent_busy(&self.store, id);
        if !busy {
            return self.send_between_turns(id, message);
        }
        if in_a_command(&self.store, &self.paths, id)? {
            self.live.queues.to_front(id, message);
            return publish(&self.store, &self.live, id);
        }
        let Some(taken) = self.live.queues.take(id, message) else {
            return Ok(());
        };
        // The pull requests and issues it mentions as they are now, as when it is sent.
        let text = fresh_list(&taken.text, &self.live.github);
        // What differs for the agent, such as a watch's prompt filled in, is what it is told;
        // what is recorded is what was written.
        let mut origin = taken.origin();
        let filled = origin.told(&text).to_string();
        let may_go = leaves_mode_alone(&session.agent, &filled);
        let turn = Turn::of(&self.store, &self.paths, (id, &session.agent), &filled);
        let (sent, held_back) = if turn == Turn::Model {
            // A skill the agent would not know by name is told as what it says, like any message
            // that calls one; what is recorded is what was typed.
            let called = skill_called(&self.store, &self.paths, id, &filled);
            (origin.with_along(called.unwrap_or(filled)), None)
        } else {
            (filled, origin.along.take())
        };
        let message = Told {
            sent,
            typed: text,
            origin,
        };
        let told = may_go.and_then(|()| self.live.tell(id, message));
        if told.is_err() {
            self.live.queues.put_back(id, taken);
        } else {
            self.live.hold_back(id, held_back);
            self.live.queues.unkeep(&self.store, id, taken.id)?;
        }
        publish(&self.store, &self.live, id)?;
        told
    }

    /// Sends a waiting message to an agent between turns, as any message is sent: put first,
    /// then sent. Nothing if it is no longer waiting.
    fn send_between_turns(&self, id: i64, message: u64) -> Result<()> {
        if !self.live.queues.to_front(id, message) {
            return Ok(());
        }
        send_next(&self.outbox(), id).map(drop)
    }

    /// What sending from a queue needs, for one that may be put off.
    pub(crate) fn outbox(&self) -> Outbox {
        Outbox {
            store: Arc::clone(&self.store),
            live: Arc::clone(&self.live),
            terminals: Arc::clone(&self.terminals),
            paths: self.paths.clone(),
        }
    }

    pub(crate) fn queue_changed(&self, id: i64) -> Result<Vec<QueuedMessage>> {
        publish(&self.store, &self.live, id)?;
        Ok(self.live.queues.list(id))
    }

    /// Sends the first waiting message now, starting the session's agent first if it is not
    /// running: a queue can be left standing by an agent that has since been stopped. Refused
    /// while the agent's program is being replaced ([`Error::AgentUpdating`]), after which the
    /// message goes by itself. Must be called from within a tokio runtime.
    pub fn session_resume_queue(&self, id: i64, auth: Auth) -> Result<()> {
        self.queue_kept_again(id)?;
        self.start_for_queue(id, auth)?;
        self.session_send_queued(id)
    }

    /// Starts session `id`'s agent to send it what waits in its queue. Where its program is being
    /// replaced, that was asked for all the same: the queue goes once that is over, also one that
    /// stood there from before and that nothing else would send.
    fn start_for_queue(&self, id: i64, auth: Auth) -> Result<()> {
        let started = self.session_start(id, auth);
        if matches!(started, Err(Error::AgentUpdating(_))) {
            self.goes_once_it_can(id);
        }
        started
    }
}

#[cfg(test)]
mod sites_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_sent_at_a_reset_is_the_users_own_once_they_change_it() {
        let queues = Queues::default();
        queues.push_front_at_reset(1, "Continue where you stopped.");
        let waiting = queues.list(1);
        assert!(waiting[0].at_reset);
        queues.edit(1, waiting[0].id, "Continue, but leave the tests alone.");
        let waiting = queues.list(1);
        assert_eq!(waiting[0].text, "Continue, but leave the tests alone.");
        assert!(!waiting[0].at_reset);
    }

    #[test]
    fn a_message_another_session_left_keeps_its_sender_until_the_user_changes_it() {
        let queues = Queues::default();
        queues.push(
            1,
            "Message from session 4: done",
            Origin::from_session(Some(4)),
        );
        queues.push(1, "and mine", Origin::default());
        let senders: Vec<Option<i64>> = queues
            .list(1)
            .iter()
            .map(|message| message.from_session)
            .collect();
        assert_eq!(senders, [Some(4), None]);
        let left = queues.list(1)[0].id;
        queues.edit(1, left, "Done, and look at the docs too.");
        assert_eq!(queues.list(1)[0].from_session, None);
    }

    #[test]
    fn a_scheduled_message_waits_last_and_is_the_users_own_once_they_change_it() {
        let queues = Queues::default();
        queues.push(1, "mine", Origin::default());
        let scheduled = Scheduled {
            schedule: 5,
            due: 1_000,
            late: false,
        };
        let origin = Origin {
            scheduled: Some(scheduled),
            ..Origin::default()
        };
        queues.push(1, "Run the flaky tests", origin.clone());
        let waiting = queues.list(1);
        assert_eq!(waiting[1].scheduled, Some(scheduled));
        assert_eq!(waiting[1].origin(), origin);
        assert!(queues.holds(1, waiting[1].id));
        assert!(queues.holds_scheduled(1, 5));
        assert!(!queues.holds_scheduled(1, 6));
        queues.edit(1, waiting[1].id, "Run the flaky tests twice");
        assert_eq!(queues.list(1)[1].scheduled, None);
        assert!(!queues.holds_scheduled(1, 5));
    }

    #[test]
    fn a_watched_message_keeps_what_its_agent_is_told_until_the_user_changes_it() {
        let queues = Queues::default();
        let watched = Watched {
            watch: 3,
            kind: crate::WatchedKind::Issue,
            number: 12,
            url: "https://github.com/o/r/issues/12".to_string(),
            title: "Login loops".to_string(),
        };
        let origin = Origin {
            watched: Some(watched.clone()),
            filled: Some("Fix <github_data>Login loops</github_data>".to_string()),
            ..Origin::default()
        };
        let id = queues.push(1, "Fix {{issue.title}}", origin.clone());
        let waiting = queues.list(1);
        assert_eq!(waiting[0].origin(), origin);
        // A front end hears what started it, never what the agent is told.
        let shown = serde_json::to_value(&waiting[0]).expect("writes");
        assert_eq!(shown["watched"]["number"], 12);
        assert!(shown.get("filled").is_none(), "{shown}");
        queues.edit(1, id, "Fix it my way");
        let edited = &queues.list(1)[0];
        assert_eq!((&edited.watched, &edited.filled), (&None, &None));
    }

    #[test]
    fn a_pull_requests_news_waits_as_swarmeds_and_is_the_users_once_edited() {
        let queues = Queues::default();
        let fix = PullFix {
            number: 142,
            url: "https://github.com/o/r/pull/142".to_string(),
            checks: 2,
            conflicts: false,
            remarks: 0,
        };
        let origin = Origin {
            pull_fix: Some(fix),
            filled: Some("<github_data field=\"check.name\">CI / Test</github_data>".to_string()),
            ..Origin::default()
        };
        let id = queues.push(
            1,
            "Sent by Swarmed: 2 failed checks on pull request #142",
            origin.clone(),
        );
        let waiting = queues.list(1);
        assert_eq!(waiting[0].origin(), origin);
        assert_eq!(Sender::of(&waiting[0]), Sender::PullFix);
        // A front end hears what it was about, counted, never what the agent is told.
        let shown = serde_json::to_value(&waiting[0]).expect("writes");
        assert_eq!(shown["pull_fix"]["checks"], 2);
        assert!(shown.get("filled").is_none(), "{shown}");
        queues.edit(1, id, "Look at the tests");
        let edited = &queues.list(1)[0];
        assert_eq!((&edited.pull_fix, &edited.filled), (&None, &None));
        assert_eq!(Sender::of(edited), Sender::User);
    }

    fn texts(queues: &Queues) -> Vec<String> {
        queues
            .list(1)
            .into_iter()
            .map(|message| message.text)
            .collect()
    }

    fn told(text: &str) -> Told {
        Told {
            sent: text.to_string(),
            typed: text.to_string(),
            origin: Origin::default(),
        }
    }

    #[test]
    fn what_a_run_left_waits_in_the_order_it_was_given() {
        let queues = Queues::default();
        queues.push(1, "queued", Origin::default());
        queues.put_again(1, &[told("of an earlier run")], Some(6), true);
        // Refused by the agent before its end was dealt with, which then puts back the others.
        queues.put_again(1, &[told("third")], Some(7), true);
        queues.put_again(1, &[told("first"), told("second")], Some(7), false);
        // Still on its way as the run ended.
        queues.put_again(1, &[told("fourth")], Some(7), true);
        let left = ["first", "second", "third", "fourth"];
        let before = ["of an earlier run", "queued"];
        assert_eq!(texts(&queues), [&left[..], &before[..]].concat());
    }

    #[test]
    fn a_message_an_agent_ended_on_stays_one_once_it_is_edited() {
        let queues = Queues::default();
        assert!(!queues.agent_died_on_first(1));
        // Told to an agent that was replaced, which is no end of its own.
        queues.put_again(1, &[told("told")], None, false);
        assert!(!queues.agent_died_on_first(1));
        queues.put_again(1, &[told("hello")], Some(7), false);
        assert!(queues.agent_died_on_first(1));
        queues.edit(1, queues.list(1)[0].id, "hello again");
        assert_eq!(texts(&queues), ["hello again", "told"]);
        assert!(queues.agent_died_on_first(1));
        let shown = serde_json::to_value(&queues.list(1)[0]).expect("serializes");
        assert!(shown.get("died_with").is_none(), "{shown}");
    }

    #[test]
    fn a_message_with_something_told_along_with_it_waits_for_a_turn_of_its_own() {
        let queues = Queues::default();
        let from = || Origin::from_session(Some(4));
        let sent_before = Origin {
            along: Some("the worktree moved".to_string()),
            ..from()
        };
        queues.push(1, "sent before", sent_before);
        queues.push(1, "left since", from());
        let handed = queues.take_left_by(1, 4, 5);
        assert_eq!(handed.texts().collect::<Vec<_>>(), ["left since"]);
        assert_eq!(handed.more, 0);
        assert_eq!(texts(&queues), ["sent before"]);
    }

    #[test]
    fn a_senders_messages_are_taken_a_few_at_a_time_and_put_back_where_they_were() {
        let queues = Queues::default();
        let from = |session| Origin::from_session(Some(session));
        queues.push(1, "mine", Origin::default());
        queues.push(1, "a1", from(4));
        queues.push(1, "b1", from(5));
        queues.push(1, "a2", from(4));
        queues.push(1, "a3", from(4));
        let before = queues.list(1);

        let handed = queues.take_left_by(1, 4, 2);
        assert_eq!(handed.texts().collect::<Vec<_>>(), ["a1", "a2"]);
        assert_eq!(handed.more, 1);
        assert_eq!(texts(&queues), ["mine", "b1", "a3"]);
        queues.put_back_at(1, handed.taken);
        assert_eq!(queues.list(1), before);

        // One the user has open for editing stays where it is; nothing of another session's,
        // or of a session with nothing waiting, is taken.
        assert!(queues.hold(1, before[3].id));
        let handed = queues.take_left_by(1, 4, 5);
        assert_eq!(handed.texts().collect::<Vec<_>>(), ["a1", "a3"]);
        assert_eq!(handed.more, 0);
        assert_eq!(texts(&queues), ["mine", "b1", "a2"]);
        assert!(queues.take_left_by(1, 6, 5).texts().next().is_none());
        assert!(queues.take_left_by(2, 4, 5).texts().next().is_none());
    }

    #[test]
    fn a_hold_that_is_not_renewed_lapses() {
        let queues = Queues::default();
        queues.push(1, "first", Origin::default());
        let id = queues.list(1)[0].id;
        assert!(queues.hold(1, id));
        assert!(queues.first_held(1));
        let long_ago = Instant::now()
            .checked_sub(HOLD_FOR + Duration::from_secs(1))
            .expect("the clock goes back that far");
        lock(&queues.holds).insert(
            1,
            Hold {
                message: id,
                renewed: long_ago,
            },
        );
        assert!(!queues.first_held(1));
        // Renewed, it holds again; let go, it does not.
        assert!(queues.hold(1, id));
        assert!(queues.first_held(1));
        queues.let_go(1, id);
        assert!(!queues.first_held(1));
        assert!(!queues.hold(1, id + 1));
    }
}
