//! A press is done only once (#855): what a device pressed is remembered by the name it gave it
//! (`swarmed-protocol`'s `press.rs`), so that the same press again starts nothing, and a device
//! that lost its link can ask what came of it.
//!
//! - **One memory for both ways in,** and for one run: made as Swarmed begins to follow whether it
//!   is to let devices in, with a random name of its own that `GET /api` tells as `run`. It is in
//!   memory alone. Kept in the store, each press would be a write, and it could still not say
//!   whether a command that a quit cut off had taken effect. So the next Swarmed has another run,
//!   and starts nothing that names this one.
//! - **Looking a key up and marking it is one step under one lock,** for a press and for asking
//!   after one alike. That makes "not done" a promise: whoever comes second finds the first's mark,
//!   so a press is either marked as begun before it is asked after, or finds its key void.
//! - **A key counts as used once its command is about to run.** What is refused before that, as a
//!   body too large is, leaves it unused. What the command itself refuses is what came of it.
//! - **The command runs in a task of its own,** so that its answer is kept though whoever pressed
//!   is gone. Whoever sends the same press meanwhile, or asks after it, waits for that answer.
//! - **The same key is the same press only with the same command and arguments.** A hash of those
//!   is compared: the arguments may hold anything the user wrote, and are never kept.
//! - **What was answered while shells were served is not given out once they are not:** it may hold
//!   what a terminal printed, or a screen of Claude Code's (`kept.rs`).
//! - **Each device has keys of its own.** One cannot learn of another's presses, nor take its keys.
//!   A device that was revoked is forgotten ([`forget`]).
//! - **Only so much, and only for so long** ([`Limits`]). An answer goes long before its key: the
//!   key alone is enough never to do the press twice. The time stands still while the Mac sleeps,
//!   as [`Instant`] does, so that a device finds its press after the night.
//! - **Nothing of a press is logged,** and nothing here can be printed with its key.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bytes::Bytes;
use hyper::StatusCode;
use serde::Serialize;
use sha2::{Digest, Sha256};
use swarmed_protocol::{CameOf, NotStarted, PRESS_KEY_LENGTH, Press, Refused};
use tokio::sync::watch;
use tokio::time::MissedTickBehavior;

use crate::caller::Caller;
use crate::desk::Desk;
use crate::events::{PING_EVERY, devices_changed};
use crate::next_look;
use crate::table::{Answer, Refusal};
use crate::views::random_id;

/// How much is remembered of one device's presses, and for how long.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    /// How many keys, void ones too: past that, the one whose press ended first is forgotten.
    pub(crate) keys: usize,
    /// How long a key is remembered after its press ended.
    pub(crate) key_for: Duration,
    /// The largest answer that is kept, in bytes.
    pub(crate) answer: usize,
    /// How many bytes of answers are kept in all: past that, the oldest go.
    pub(crate) answers: usize,
    /// How long an answer is kept.
    pub(crate) answer_for: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            keys: 4096,
            key_for: Duration::from_hours(24),
            answer: 64 * 1024,
            answers: 1024 * 1024,
            answer_for: Duration::from_mins(10),
        }
    }
}

/// What a call is answered, the same whichever way it came: a status by HTTP's numbers, and a body
/// of JSON.
#[derive(Clone)]
pub(crate) struct Outcome {
    pub(crate) status: StatusCode,
    pub(crate) body: Bytes,
}

impl Outcome {
    /// `said` as JSON, with `status`.
    pub(crate) fn of(status: StatusCode, said: &impl Serialize) -> Self {
        let body = serde_json::to_vec(said).unwrap_or_else(|_| b"null".to_vec());
        Self {
            status,
            body: Bytes::from(body),
        }
    }

    fn refused(status: StatusCode, error: String, press: Option<NotStarted>) -> Self {
        Self::of(status, &Refused { error, press })
    }
}

impl From<Answer> for Outcome {
    fn from(answer: Answer) -> Self {
        match answer {
            Ok(result) => Self::of(StatusCode::OK, &result),
            Err(refused) => refused.into(),
        }
    }
}

impl From<Refusal> for Outcome {
    fn from(refused: Refusal) -> Self {
        Self::refused(refused.status, refused.message, None)
    }
}

/// `409`: nothing was started.
impl From<NotStarted> for Outcome {
    fn from(why: NotStarted) -> Self {
        let said = match why {
            NotStarted::Void => {
                "This came too late, after you were told that it was not done, so it was not \
                 done now either. Do it again if you still want it."
            }
            NotStarted::AnotherRun => {
                "Swarmed was started again on the Mac since this was sent, so nothing was done \
                 now. Look whether it was done before you do it again."
            }
            NotStarted::AnswerGone => {
                "This was done already. What the Mac answered then is no longer kept."
            }
            NotStarted::NotThis => {
                "Nothing was done: the name of this press was used before, for something else."
            }
        };
        Self::refused(StatusCode::CONFLICT, said.to_owned(), Some(why))
    }
}

/// Why a press that names itself wrongly is refused, `400`: with no key or no run, or with a key no
/// host takes.
pub(crate) fn unreadable() -> Refusal {
    let (from, to) = (PRESS_KEY_LENGTH.start(), PRESS_KEY_LENGTH.end());
    Refusal {
        status: StatusCode::BAD_REQUEST,
        message: format!(
            "A press needs one key of {from} to {to} letters, digits and signs, and the one run \
             it is meant for."
        ),
    }
}

/// Brings the answer of a press to whoever waits for it, once it is there.
type Came = watch::Receiver<Option<Outcome>>;

/// A SHA-256 of a command and its arguments.
type What = [u8; 32];

/// What every device pressed in this run.
pub(crate) struct Presses {
    /// The random name of this run. None if the system gave no random bytes: then no press can name
    /// it, and none is started.
    run: Option<String>,
    limits: Limits,
    devices: Mutex<HashMap<i64, Kept>>,
}

/// What is remembered of one device's presses.
#[derive(Default)]
struct Kept {
    keys: HashMap<String, Key>,
    /// The keys whose press ended, and the void ones, in that order: when, and which.
    ended: VecDeque<(Instant, String)>,
    /// Those of them whose answer is kept still, in the same order, each with its size.
    answered: VecDeque<(Instant, String, usize)>,
    /// How large those answers are together.
    bytes: usize,
}

/// What became of one key.
enum Key {
    /// The device was told that its press was not done.
    Void,
    /// Its command was started.
    Used {
        what: What,
        /// Whether shells were served to the device then.
        shell: bool,
        /// What it answered, or is still to answer; none once that is no longer kept.
        came: Option<Came>,
    },
}

/// What a press finds under its key.
enum Found {
    /// Nothing: it is marked as begun, and is to be run, and what comes of it said here.
    New(watch::Sender<Option<Outcome>>, Came),
    /// That it was begun before.
    Begun(Came),
    /// That it is not to be started.
    Not(NotStarted),
    /// No room for one more, since so many run still.
    Full,
}

/// What asking after a press finds.
enum Known {
    Said(CameOf),
    /// It was begun, and this brings what came of it.
    Begun(Came),
}

impl Presses {
    pub(crate) fn new(limits: Limits) -> Self {
        Self {
            run: random_id(),
            limits,
            devices: Mutex::default(),
        }
    }

    /// The name of this run, which a press has to give.
    pub(crate) fn run(&self) -> Option<&str> {
        self.run.as_deref()
    }

    /// What comes of `caller`'s `press`, which is the command `command` with the arguments `body`:
    /// `work` runs if the press is new, and never otherwise. The key must be one a host takes
    /// ([`Press::key_fits`]).
    pub(crate) async fn once(
        self: &Arc<Self>,
        caller: Caller,
        press: &Press,
        (command, body): (&'static str, &[u8]),
        work: impl Future<Output = Answer> + Send + 'static,
    ) -> Outcome {
        let came = match self.pressed(caller, press, hashed(command, body), Instant::now()) {
            Found::New(says, came) => {
                let presses = Arc::clone(self);
                tokio::spawn(presses.ran(caller, press.key.clone(), command, work, says));
                came
            }
            Found::Begun(came) => came,
            Found::Not(why) => return why.into(),
            Found::Full => return full().into(),
        };
        let outcome = arrived(came).await;
        outcome.unwrap_or_else(|| Refusal::failed(command).into())
    }

    /// Runs `work`, the press of `key`, to its end, and then says to all who wait what it answered.
    async fn ran(
        self: Arc<Self>,
        caller: Caller,
        key: String,
        command: &'static str,
        work: impl Future<Output = Answer> + Send + 'static,
        says: watch::Sender<Option<Outcome>>,
    ) {
        // In a task of its own once more, so that a panic is an answer too.
        let answer = tokio::spawn(work).await;
        let outcome = Outcome::from(answer.unwrap_or_else(|_| Err(Refusal::failed(command))));
        // First marked, then said: whoever was told finds it as ended.
        self.ended(caller, &key, outcome.body.len(), Instant::now());
        says.send_replace(Some(outcome));
    }

    /// What came of `caller`'s `press`, once it has ended if it runs still. If it was not begun, it
    /// never will be. The key must be one a host takes, as for [`Presses::once`].
    pub(crate) async fn came_of(&self, caller: Caller, press: &Press) -> CameOf {
        let came = match self.asked(caller, press, Instant::now()) {
            Known::Said(said) => return said,
            Known::Begun(came) => came,
        };
        match arrived(came).await {
            Some(outcome) => CameOf::Done {
                status: outcome.status.as_u16(),
                answer: serde_json::from_slice(&outcome.body).unwrap_or_default(),
            },
            None => CameOf::AnotherRun,
        }
    }

    /// Looks a press up, and marks it as begun if it is new.
    fn pressed(&self, caller: Caller, press: &Press, what: What, now: Instant) -> Found {
        if !self.is_run(&press.run) {
            return Found::Not(NotStarted::AnotherRun);
        }
        let shell = caller.shells();
        let mut devices = self.lock();
        let kept = devices.entry(caller.device()).or_default();
        kept.aged(&self.limits, now);
        match kept.keys.get(&press.key) {
            Some(Key::Void) => return Found::Not(NotStarted::Void),
            Some(Key::Used { what: used, .. }) if *used != what => {
                return Found::Not(NotStarted::NotThis);
            }
            Some(used) => {
                let gone = Found::Not(NotStarted::AnswerGone);
                return used.answer(shell).map_or(gone, Found::Begun);
            }
            None => {}
        }
        if !kept.has_room(self.limits.keys) {
            return Found::Full;
        }
        let (says, came) = watch::channel(None);
        let used = Key::Used {
            what,
            shell,
            came: Some(came.clone()),
        };
        kept.keys.insert(press.key.clone(), used);
        Found::New(says, came)
    }

    /// Looks up a press that is asked after, and makes its key void if it is new.
    fn asked(&self, caller: Caller, press: &Press, now: Instant) -> Known {
        if !self.is_run(&press.run) {
            return Known::Said(CameOf::AnotherRun);
        }
        let mut devices = self.lock();
        let kept = devices.entry(caller.device()).or_default();
        kept.aged(&self.limits, now);
        match kept.keys.get(&press.key) {
            Some(Key::Void) => return Known::Said(CameOf::NotDone),
            Some(used) => {
                let gone = Known::Said(CameOf::AnswerGone);
                return used.answer(caller.shells()).map_or(gone, Known::Begun);
            }
            None => {}
        }
        if !kept.has_room(self.limits.keys) {
            // "Not done" could not be promised, since the key could not be kept as void.
            return Known::Said(CameOf::AnotherRun);
        }
        kept.keys.insert(press.key.clone(), Key::Void);
        kept.ended.push_back((now, press.key.clone()));
        Known::Said(CameOf::NotDone)
    }

    /// Marks the press of `key` as ended, with an answer of `size` bytes.
    fn ended(&self, caller: Caller, key: &str, size: usize, now: Instant) {
        // None once the device was revoked while the press ran.
        if let Some(kept) = self.lock().get_mut(&caller.device()) {
            kept.ended(key, size, &self.limits, now);
        }
    }

    /// Forgets what is past its time. Says of which devices anything is remembered still.
    fn aged(&self, now: Instant) -> HashSet<i64> {
        let mut devices = self.lock();
        for kept in devices.values_mut() {
            kept.aged(&self.limits, now);
        }
        devices.retain(|_, kept| !kept.keys.is_empty());
        devices.keys().copied().collect()
    }

    /// Forgets all that `revoked` devices pressed.
    fn dropped(&self, revoked: &HashSet<i64>) {
        self.lock().retain(|device, _| !revoked.contains(device));
    }

    /// Of how many devices anything is remembered.
    #[cfg(test)]
    pub(crate) fn devices(&self) -> usize {
        self.lock().len()
    }

    fn is_run(&self, run: &str) -> bool {
        self.run() == Some(run)
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<i64, Kept>> {
        self.devices.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Key {
    /// What brings its answer, if that is still kept and may go to a device to which shells are
    /// served as `shell` says.
    fn answer(&self, shell: bool) -> Option<Came> {
        match self {
            Self::Used {
                shell: served,
                came,
                ..
            } if shell || !served => came.clone(),
            _ => None,
        }
    }
}

impl Kept {
    /// Forgets the keys and the answers that are past their time.
    fn aged(&mut self, limits: &Limits, now: Instant) {
        let past = |at: Instant, kept_for| now.saturating_duration_since(at) >= kept_for;
        while matches!(self.ended.front(), Some((at, _)) if past(*at, limits.key_for)) {
            self.oldest_forgotten();
        }
        while matches!(self.answered.front(), Some((at, ..)) if past(*at, limits.answer_for)) {
            self.oldest_answer_gone();
        }
    }

    /// Makes room for one more key among `most`, if it can: a press that runs is never forgotten.
    fn has_room(&mut self, most: usize) -> bool {
        while self.keys.len() >= most && self.oldest_forgotten() {}
        self.keys.len() < most
    }

    /// Marks the press of `key` as ended. Its answer of `size` bytes is kept if it is not too
    /// large, and the oldest answers go to make room for it.
    fn ended(&mut self, key: &str, size: usize, limits: &Limits, now: Instant) {
        self.ended.push_back((now, key.to_owned()));
        if size > limits.answer {
            self.answer_gone(key);
            return;
        }
        self.answered.push_back((now, key.to_owned(), size));
        self.bytes += size;
        while self.bytes > limits.answers {
            self.oldest_answer_gone();
        }
    }

    /// Forgets the key whose press ended first, with its answer. Says whether there was one.
    fn oldest_forgotten(&mut self) -> bool {
        let Some((_, key)) = self.ended.pop_front() else {
            return false;
        };
        // Both are in the order the presses ended: an answer of the oldest is the oldest answer.
        if matches!(self.answered.front(), Some((_, answered, _)) if *answered == key) {
            self.oldest_answer_gone();
        }
        self.keys.remove(&key);
        true
    }

    /// Forgets the oldest answer, but not its key.
    fn oldest_answer_gone(&mut self) {
        if let Some((_, key, size)) = self.answered.pop_front() {
            self.bytes -= size;
            self.answer_gone(&key);
        }
    }

    fn answer_gone(&mut self, key: &str) {
        if let Some(Key::Used { came, .. }) = self.keys.get_mut(key) {
            *came = None;
        }
    }
}

/// `503`: as many presses of the device run as are remembered. The key stays unused.
fn full() -> Refusal {
    Refusal {
        status: StatusCode::SERVICE_UNAVAILABLE,
        message: "Too much of what you did here is still being done on the Mac. Wait for it, then \
                  do this again."
            .to_owned(),
    }
}

/// The hash of `command` with the arguments `body`.
fn hashed(command: &str, body: &[u8]) -> What {
    let mut hash = Sha256::new();
    hash.update(command);
    // No command's name has this byte, so no name and body together are like another's.
    hash.update([0]);
    hash.update(body);
    hash.finalize().into()
}

/// What `came` brings, once it is there. None if it never will be, since the runtime is ending.
async fn arrived(mut came: Came) -> Option<Outcome> {
    came.wait_for(Option::is_some).await.ok()?.clone()
}

/// Forgets, for as long as the core is there, what is past its time and what revoked devices
/// pressed.
///
/// It looks as soon as the paired devices change here, and every [`PING_EVERY`] for one revoked by
/// another Swarmed on the data, as event streams do.
pub(crate) async fn forget(desk: &Desk) {
    let Some(mut heard) = desk.core().upgrade().map(|core| core.subscribe()) else {
        return;
    };
    let mut looks = tokio::time::interval(PING_EVERY);
    looks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    while next_look(&mut looks, &mut heard, devices_changed).await {
        let mut gone = desk.presses().aged(Instant::now());
        if gone.is_empty() {
            continue;
        }
        let Some(core) = desk.core().upgrade() else {
            return;
        };
        // Read after what is remembered was, so that one paired meanwhile is not taken for gone.
        let paired = tokio::task::spawn_blocking(move || core.paired_devices()).await;
        let Ok(Ok(paired)) = paired else { continue };
        for device in paired {
            gone.remove(&device.id);
        }
        desk.presses().dropped(&gone);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use serde_json::json;
    use tokio::sync::oneshot;

    use super::*;

    const PHONE: Caller = Caller::Phone { device: 1 };

    fn presses(limits: Limits) -> Arc<Presses> {
        Arc::new(Presses::new(limits))
    }

    /// The press `key` of `presses`' run.
    fn press(presses: &Presses, key: &str) -> Press {
        Press {
            key: key.to_owned(),
            run: presses.run().expect("a run").to_owned(),
        }
    }

    /// Presses `key`, as one command alone, and gives what it found in a word.
    fn pressed(presses: &Presses, key: &str, now: Instant) -> &'static str {
        match presses.pressed(PHONE, &press(presses, key), [0; 32], now) {
            Found::New(..) => "new",
            Found::Begun(_) => "begun",
            Found::Not(NotStarted::Void) => "void",
            Found::Not(NotStarted::AnswerGone) => "answer gone",
            Found::Not(_) => "another",
            Found::Full => "full",
        }
    }

    /// What asking after `key` finds, in a word.
    fn asked(presses: &Presses, key: &str, now: Instant) -> &'static str {
        match presses.asked(PHONE, &press(presses, key), now) {
            Known::Said(CameOf::NotDone) => "not done",
            Known::Said(CameOf::AnswerGone) => "answer gone",
            Known::Said(_) => "cannot say",
            Known::Begun(_) => "begun",
        }
    }

    /// Presses `key` and ends it at once, with an answer of `size` bytes.
    fn done(presses: &Presses, key: &str, size: usize, now: Instant) {
        assert_eq!(pressed(presses, key, now), "new", "{key}");
        presses.ended(PHONE, key, size, now);
    }

    /// A command that ends once it is let go.
    async fn done_after(let_go: oneshot::Receiver<()>) -> Answer {
        let_go.await.ok();
        Ok(json!("done"))
    }

    async fn panics() -> Answer {
        tokio::task::yield_now().await;
        panic!("as a test wants it")
    }

    #[test]
    fn past_as_many_keys_as_are_kept_the_one_ended_first_is_forgotten_and_none_that_runs() {
        let keys = Limits {
            keys: 3,
            ..Limits::default()
        };
        let (presses, now) = (presses(keys), Instant::now());
        assert_eq!(pressed(&presses, "runs", now), "new");
        done(&presses, "done", 1, now);
        assert_eq!(asked(&presses, "void", now), "not done");
        // One more: "done" ended first.
        assert_eq!(pressed(&presses, "runs too", now), "new");
        assert_eq!(pressed(&presses, "runs", now), "begun");
        assert_eq!(pressed(&presses, "void", now), "void");
        // Then the void one goes, and then none can.
        assert_eq!(pressed(&presses, "runs as well", now), "new");
        assert_eq!(pressed(&presses, "done", now), "full");
        assert_eq!(asked(&presses, "void", now), "cannot say");
        // Neither was marked: with room again, both are new.
        presses.ended(PHONE, "runs", 1, now);
        assert_eq!(pressed(&presses, "done", now), "new");
    }

    #[test]
    fn an_answer_is_kept_for_a_while_and_its_key_for_much_longer() {
        let limits = Limits::default();
        let (presses, start) = (presses(limits), Instant::now());
        done(&presses, "done", 1, start);
        assert_eq!(asked(&presses, "void", start), "not done");
        assert_eq!(pressed(&presses, "runs", start), "new");

        let nearly = start + limits.answer_for * 9 / 10;
        assert_eq!(asked(&presses, "done", nearly), "begun");
        let answer_ends = start + limits.answer_for;
        assert_eq!(asked(&presses, "done", answer_ends), "answer gone");
        assert_eq!(pressed(&presses, "done", answer_ends), "answer gone");

        let nearly = start + limits.key_for * 9 / 10;
        assert_eq!(asked(&presses, "done", nearly), "answer gone");
        assert_eq!(pressed(&presses, "void", nearly), "void");
        let key_ends = start + limits.key_for;
        // What runs still has not ended, so it has not begun to grow old.
        assert_eq!(presses.aged(key_ends), HashSet::from([1]));
        assert_eq!(pressed(&presses, "runs", key_ends), "begun");
        assert_eq!(pressed(&presses, "done", key_ends), "new");
        assert_eq!(pressed(&presses, "void", key_ends), "new");
    }

    #[test]
    fn past_as_many_bytes_as_are_kept_the_oldest_answers_go() {
        let limits = Limits {
            keys: 4,
            answer: 6,
            answers: 10,
            ..Limits::default()
        };
        let (presses, now) = (presses(limits), Instant::now());
        done(&presses, "one", 5, now);
        done(&presses, "two", 5, now);
        done(&presses, "large", 7, now);
        assert_eq!(asked(&presses, "large", now), "answer gone");
        assert_eq!(asked(&presses, "one", now), "begun");
        done(&presses, "three", 6, now);
        for (key, found) in [("one", "gone"), ("two", "gone"), ("three", "begun")] {
            assert!(asked(&presses, key, now).ends_with(found), "{key}");
        }
        // A key forgotten takes its answer with it, and what is counted is what is kept.
        for key in ["four", "five", "six", "seven"] {
            done(&presses, key, 1, now);
        }
        let bytes = presses.lock().get(&1).map(|kept| kept.bytes);
        assert_eq!(bytes, Some(4));
        assert!(presses.aged(now + limits.key_for).is_empty());
        assert_eq!(presses.devices(), 0);
    }

    #[test]
    fn a_device_revoked_while_its_press_runs_leaves_nothing_behind() {
        let (presses, now) = (presses(Limits::default()), Instant::now());
        assert_eq!(pressed(&presses, "runs", now), "new");
        presses.dropped(&HashSet::from([1]));
        presses.ended(PHONE, "runs", 1, now);
        assert_eq!(presses.devices(), 0);
    }

    #[test]
    fn without_a_name_for_the_run_nothing_is_started() {
        let presses = Presses {
            run: None,
            limits: Limits::default(),
            devices: Mutex::default(),
        };
        for run in ["", "null"] {
            let press = Press {
                key: "k".repeat(16),
                run: run.to_owned(),
            };
            let found = presses.pressed(PHONE, &press, [0; 32], Instant::now());
            assert!(matches!(found, Found::Not(NotStarted::AnotherRun)));
            let known = presses.asked(PHONE, &press, Instant::now());
            assert!(matches!(known, Known::Said(CameOf::AnotherRun)));
        }
        assert_eq!(presses.devices(), 0);
    }

    #[test]
    fn a_name_and_what_follows_it_are_never_taken_for_another_name() {
        assert_eq!(hashed("view_put", b"{}"), hashed("view_put", b"{}"));
        assert_ne!(hashed("view_put", b"{}"), hashed("view_pu", b"t{}"));
    }

    #[tokio::test]
    async fn a_press_whose_sender_gave_up_waiting_goes_on() {
        let presses = presses(Limits::default());
        let named = press(&presses, "gave up");
        let (go, gone) = oneshot::channel::<()>();
        let once = presses.once(PHONE, &named, ("work", b""), done_after(gone));
        let waited = tokio::time::timeout(Duration::from_millis(20), once).await;
        assert!(waited.is_err());
        go.send(()).expect("the press still runs");
        let came = presses.came_of(PHONE, &named).await;
        let answer = json!("done");
        assert_eq!(
            came,
            CameOf::Done {
                status: 200,
                answer
            }
        );
    }

    /// Counts that it ran.
    async fn counted(times: Arc<AtomicUsize>) -> Answer {
        tokio::task::yield_now().await;
        times.fetch_add(1, Ordering::SeqCst);
        Ok(json!("done"))
    }

    /// Presses `key` and asks after it at once: whether it ran, and what was said of it.
    async fn raced(presses: &Arc<Presses>, key: String) -> (usize, StatusCode, CameOf) {
        let named = press(presses, &key);
        let times = Arc::new(AtomicUsize::new(0));
        let (asking, asked) = (Arc::clone(presses), named.clone());
        let asking = tokio::spawn(async move { asking.came_of(PHONE, &asked).await });
        let work = counted(Arc::clone(&times));
        let outcome = presses.once(PHONE, &named, ("work", b""), work).await;
        let came = asking.await.expect("is told");
        (times.load(Ordering::SeqCst), outcome.status, came)
    }

    #[test]
    fn a_press_asked_after_as_it_arrives_is_either_done_or_told_to_be_not_done() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .build()
            .expect("a runtime");
        let presses = presses(Limits::default());
        let done = CameOf::Done {
            status: 200,
            answer: json!("done"),
        };
        for round in 0..500 {
            let raced = runtime.block_on(raced(&presses, format!("round {round}")));
            let ran = (1, StatusCode::OK, done.clone());
            let void = (0, StatusCode::CONFLICT, CameOf::NotDone);
            assert!(raced == ran || raced == void, "{round}: {raced:?}");
        }
    }

    #[tokio::test]
    async fn a_press_that_panics_was_done_and_failed() {
        let presses = presses(Limits::default());
        let named = press(&presses, "panics");
        let outcome = presses.once(PHONE, &named, ("work", b""), panics()).await;
        assert_eq!(outcome.status, StatusCode::INTERNAL_SERVER_ERROR);
        let (_never, gone) = oneshot::channel();
        let again = presses.once(PHONE, &named, ("work", b""), done_after(gone));
        let again = again.await;
        assert_eq!((again.status, again.body), (outcome.status, outcome.body));
    }
}
