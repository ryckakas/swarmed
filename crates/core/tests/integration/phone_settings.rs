//! The phone app as Settings shows it (`phone_settings.rs`): how it stands, and a pairing that a
//! window has open. The test plays the Swarmed that answers phones, the phone and the window.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use swarmed_core::agent::FakeBackend;
use swarmed_core::{
    Core, KEY_BYTES, PHONE_RELAYS, PhoneConnection, PhoneHostKey, PhonePairing, PhonePairingSeen,
    PhonePairingShown as Shown, PhonePairingSink, PhonePairingStage as Stage, PhonePairingTimes,
};
use swarmed_protocol::{PairingCode, PairingWord as Word};

use crate::common::{Fixture, fixture};

/// The key of a phone that is not paired, made up.
const PHONE: [u8; KEY_BYTES] = [1; KEY_BYTES];

/// Two windows.
const MAIN: &str = "main";
const OTHER: &str = "session-7";

/// How long anything is waited for: the whole suite runs at once.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// Longer than from one look to the next. A busy computer looks less often in that time, which
/// makes no test fail.
const SOME_LOOKS: Duration = Duration::from_millis(300);

/// A Swarmed that keeps house with remote access and the phone app on.
struct Host {
    fx: Fixture,
    core: Arc<Core>,
}

/// A core on the data of `fx`: called twice, two Swarmeds on one data directory.
fn core_on(fx: &Fixture) -> Core {
    Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens")
}

/// The times Swarmed has, but for looks that nobody has to wait a second for.
fn times() -> PhonePairingTimes {
    PhonePairingTimes {
        look_every: Duration::from_millis(50),
        ..PhonePairingTimes::default()
    }
}

fn host() -> Host {
    host_with(times())
}

/// Waits until `there`, which has to be so soon.
fn wait_until(what: &str, there: impl Fn() -> bool) {
    let deadline = Instant::now() + WAIT_LIMIT;
    while !there() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn host_with(times: PhonePairingTimes) -> Host {
    let fx = fixture();
    let mut core = core_on(&fx);
    core.set_phone_pairing_times(times);
    core.arrive().expect("arrives");
    set(&core, true, true);
    let core = Arc::new(core);
    Host { fx, core }
}

/// Turns the settings that decide on to `access` and `phone`.
fn set(core: &Core, access: bool, phone: bool) {
    let mut settings = core.settings().expect("reads");
    settings.remote_access = access;
    settings.remote_phone = phone;
    core.set_settings(&settings).expect("saves");
}

/// The relay the way in stands at.
const RELAY: &str = "https://relay.example./";

fn relay() -> PhoneConnection {
    PhoneConnection::Relay {
        relay: RELAY.to_string(),
    }
}

/// Names `relays` in the settings, as the user does in the file.
fn name_relays(core: &Core, relays: &[&str]) {
    let mut settings = core.settings().expect("reads");
    settings.remote_relays = relays.iter().map(ToString::to_string).collect();
    core.set_settings(&settings).expect("saves");
}

/// Now, in seconds since 1970.
fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    i64::try_from(since.expect("is after 1970").as_secs()).expect("fits")
}

/// What a window hears of its pairing.
struct Heard {
    to_come: Receiver<PhonePairingSeen>,
    /// What came so far.
    so_far: RefCell<Vec<PhonePairingSeen>>,
}

/// A sink, and what it hears.
fn ear() -> (PhonePairingSink, Heard) {
    let (says, heard) = channel();
    let sink = move |seen| {
        says.send(seen).ok();
    };
    (Box::new(sink), Heard::by(heard))
}

/// A sink that says as it hears the end, which takes it until the sender given back goes.
fn slow_to_hear_the_end() -> (PhonePairingSink, Receiver<()>, Sender<()>) {
    let (begins, begun) = channel();
    let (goes_on, held_up) = channel::<()>();
    let sink = move |seen: PhonePairingSeen| {
        if seen.stage != Shown::Over {
            return;
        }
        begins.send(()).ok();
        held_up.recv().ok();
    };
    (Box::new(sink), begun, goes_on)
}

impl Heard {
    const fn by(to_come: Receiver<PhonePairingSeen>) -> Self {
        Self {
            to_come,
            so_far: RefCell::new(Vec::new()),
        }
    }

    fn next(&self) -> PhonePairingSeen {
        let seen = self.to_come.recv_timeout(WAIT_LIMIT).expect("is told");
        self.so_far.borrow_mut().push(seen.clone());
        seen
    }

    /// Sees that nothing is told for `time`.
    fn nothing_for(&self, time: Duration) {
        assert_eq!(
            self.to_come.recv_timeout(time),
            Err(RecvTimeoutError::Timeout)
        );
    }

    /// The last thing told, which is next, and nothing after it.
    fn last(&self) -> PhonePairingSeen {
        let last = self.next();
        // The sink goes once there is nothing more to tell.
        let after = self.to_come.recv_timeout(WAIT_LIMIT);
        assert_eq!(after, Err(RecvTimeoutError::Disconnected), "{last:?}");
        last
    }

    /// The last thing told, whatever comes before it.
    fn in_the_end(&self) -> PhonePairingSeen {
        let mut last = self.next();
        loop {
            match self.to_come.recv_timeout(WAIT_LIMIT) {
                Ok(seen) => last = seen,
                Err(RecvTimeoutError::Disconnected) => return last,
                Err(RecvTimeoutError::Timeout) => panic!("goes on after {last:?}"),
            }
        }
    }

    /// Why the pairing is over, which is the last thing told.
    fn over(&self) -> String {
        let last = self.last();
        assert_eq!(last.stage, Shown::Over, "{last:?}");
        last.said
    }
}

impl Host {
    /// Opens a pairing in the window `owner`.
    fn open(&self, owner: &str) -> (PhonePairing, Heard) {
        self.open_in(owner, || false)
    }

    /// Opens a pairing in the window `owner`, which says by `is_away` whether it is still there.
    fn open_in(&self, owner: &str, is_away: impl FnOnce() -> bool) -> (PhonePairing, Heard) {
        let (sink, heard) = ear();
        let pairing = self.core.phone_pairing_open(owner, sink, is_away);
        (pairing.expect("opens"), heard)
    }

    /// Opens a pairing in the window `owner`, whose code waits for a phone.
    fn waiting(&self, owner: &str) -> (PhonePairing, Heard) {
        let (pairing, heard) = self.open(owner);
        assert_eq!(heard.next().stage, Shown::Connecting);
        self.relay_answers();
        let seen = heard.next();
        assert!(matches!(seen.stage, Shown::Waits { .. }), "{seen:?}");
        (pairing, heard)
    }

    /// Opens a pairing in the window `owner`, in which a phone asks, and gives the phone's number.
    fn asking(&self, owner: &str) -> (PhonePairing, Heard, String) {
        let (pairing, heard) = self.waiting(owner);
        assert_eq!(self.claim(&pairing), Word::CallAgain);
        let number = self.number();
        // The look may have come between the two calls of the phone.
        let mut seen = heard.next();
        if matches!(seen.stage, Shown::Scanned { .. }) {
            seen = heard.next();
        }
        assert!(matches!(seen.stage, Shown::Asks { .. }), "{seen:?}");
        (pairing, heard, number)
    }

    /// A start in the window `owner` that is under way until the sender given back goes: it ends a
    /// pairing of another window, which takes that long to hear so.
    fn start_under_way(
        &self,
        owner: &'static str,
    ) -> (Sender<()>, JoinHandle<(PhonePairing, Heard)>) {
        let (sink, begun, goes_on) = slow_to_hear_the_end();
        let opened = self.core.phone_pairing_open(OTHER, sink, || false);
        opened.expect("opens");
        let core = Arc::clone(&self.core);
        let start = std::thread::spawn(move || {
            let (sink, heard) = ear();
            let pairing = core.phone_pairing_open(owner, sink, || false);
            (pairing.expect("opens"), heard)
        });
        begun.recv_timeout(WAIT_LIMIT).expect("is under way");
        (goes_on, start)
    }

    fn relay_answers(&self) {
        self.core.phone_pairing_stands(&relay()).expect("says");
    }

    fn key(&self) -> PhoneHostKey {
        let key = self.core.phone_host_key().expect("reads");
        key.expect("is there")
    }

    /// What the phone hears that claims the code of `pairing`.
    fn claim(&self, pairing: &PhonePairing) -> Word {
        let secret = PairingCode::read(&pairing.code).expect("is a code").secret;
        let code_key = ed25519_dalek::SigningKey::from_bytes(&secret).verifying_key();
        let word =
            self.core
                .phone_pairing_claim(&self.key(), &code_key.to_bytes(), "Pixel 9", &PHONE);
        word.expect("can be told")
    }

    /// The number the phone hears that calls with its own key.
    fn number(&self) -> String {
        match self.core.phone_pairing_called(&self.key(), &PHONE) {
            Ok(Word::Number { number, .. }) => number,
            other => panic!("no number: {other:?}"),
        }
    }

    fn answer(&self, owner: &str, id: i64, yes: bool) -> Option<String> {
        let said = self.core.phone_pairing_answer_from(owner, id, yes);
        said.expect("answers")
    }

    fn close(&self, owner: &str, id: Option<i64>) {
        self.core.phone_pairing_close(owner, id).expect("ends");
    }

    fn look(&self, pairing: &PhonePairing) -> Stage {
        self.core.phone_pairing_look(pairing.id).expect("looks")
    }

    fn paired(&self) -> usize {
        self.core.paired_devices().expect("lists").len()
    }
}

#[test]
fn each_stage_is_told_once_and_in_order_until_the_phone_is_paired() {
    let host = host();
    let (pairing, heard) = host.open(MAIN);
    let first = heard.next();
    assert_eq!((first.id, first.stage), (pairing.id, Shown::Connecting));
    heard.nothing_for(SOME_LOOKS);

    host.relay_answers();
    let seen = heard.next();
    assert!(matches!(seen.stage, Shown::Waits { .. }), "{seen:?}");
    for part in [
        "The code is for your own phone alone: show it to nobody.",
        "paired with this Mac already only takes over its relays",
    ] {
        assert!(seen.said.contains(part), "{seen:?}");
    }
    heard.nothing_for(SOME_LOOKS);

    assert_eq!(host.claim(&pairing), Word::CallAgain);
    let seen = heard.next();
    let named = |stage: &Shown| matches!(stage, Shown::Scanned { name, .. } if name == "Pixel 9");
    assert!(named(&seen.stage), "{seen:?}");

    let number = host.number();
    let seen = heard.next();
    let Shown::Asks {
        name,
        number: shown,
        until,
    } = seen.stage
    else {
        panic!("no question: {seen:?}");
    };
    assert_eq!((name.as_str(), &shown), ("Pixel 9", &number));
    assert!(until > now());
    heard.nothing_for(SOME_LOOKS);
    assert_eq!(host.paired(), 0);

    assert_eq!(host.answer(MAIN, pairing.id, true), None);
    let name = "Pixel 9".to_string();
    assert_eq!(heard.last().stage, Shown::Paired { name });
    assert_eq!(host.paired(), 1);
}

#[test]
fn no_relay_is_spoken_of_only_after_a_while_and_a_relay_that_comes_then_counts() {
    let swarmed = PhonePairingTimes::default();
    assert_eq!(
        (swarmed.patience, swarmed.look_every),
        (10, Duration::from_secs(1))
    );
    let host = host_with(PhonePairingTimes {
        patience: 3,
        ..times()
    });
    let opened = Instant::now();
    let (_pairing, heard) = host.open(MAIN);
    assert_eq!(heard.next().stage, Shown::Connecting);
    let connecting = PhoneConnection::Connecting;
    host.core.phone_pairing_stands(&connecting).expect("says");
    let seen = heard.next();
    // Whole seconds are compared, so one of the three may have been a short one.
    assert!(opened.elapsed() > Duration::from_secs(2), "{seen:?}");
    assert_eq!(seen.stage, Shown::NoWayIn);
    assert!(
        seen.said.contains("It is tried again by itself"),
        "{seen:?}"
    );
    host.relay_answers();
    let seen = heard.next();
    assert!(matches!(seen.stage, Shown::Waits { .. }), "{seen:?}");
}

#[test]
fn a_relay_that_refuses_and_a_switch_that_is_off_are_said_at_once() {
    let host = host();
    set(&host.core, true, false);
    let (_pairing, heard) = host.open(MAIN);
    let seen = heard.next();
    assert_eq!(seen.stage, Shown::NoWayIn);
    assert!(seen.said.starts_with("The phone app was turned off"));
    set(&host.core, false, true);
    let seen = heard.next();
    assert_eq!(seen.stage, Shown::NoWayIn);
    assert!(seen.said.starts_with("Remote access is off"), "{seen:?}");
    // Set right, it goes on by itself.
    set(&host.core, true, true);
    assert_eq!(heard.next().stage, Shown::Connecting);
    let refuses = PhoneConnection::RelayRefuses {
        since: now(),
        relay: "https://relay.example./".to_string(),
    };
    host.core.phone_pairing_stands(&refuses).expect("says");
    let seen = heard.next();
    assert_eq!(seen.stage, Shown::NoWayIn);
    assert!(seen.said.contains("update Swarmed"), "{seen:?}");
}

#[test]
fn the_codes_five_minutes_begin_only_once_a_relay_answers() {
    let host = host();
    let (_pairing, heard) = host.open(MAIN);
    assert_eq!(heard.next().stage, Shown::Connecting);
    heard.nothing_for(SOME_LOOKS);
    let answered = now();
    host.relay_answers();
    let seen = heard.next();
    let Shown::Waits { until } = seen.stage else {
        panic!("no code: {seen:?}");
    };
    assert!(until >= answered + 5 * 60, "{until} {answered}");
}

/// Its page's timers sleep while a window is hidden, and it may take long to hear something.
#[test]
fn a_pairing_stays_open_though_its_window_neither_asks_for_it_nor_hears() {
    // Renewed once half of it has gone, so that a computer busy for some seconds ends it not.
    let host = host_with(PhonePairingTimes {
        lease: 8,
        ..times()
    });
    let (says, heard) = channel();
    let (begins, begun) = channel();
    let (goes_on, held_up) = channel::<()>();
    let sink = move |seen| {
        // The first thing told takes until the test says so.
        begins.send(()).ok();
        held_up.recv().ok();
        says.send(seen).ok();
    };
    let opened = host.core.phone_pairing_open(MAIN, Box::new(sink), || false);
    let pairing = opened.expect("opens");
    // Else the first look may find the relay there, and nothing is said of connecting.
    begun.recv_timeout(WAIT_LIMIT).expect("is told");
    host.relay_answers();
    std::thread::sleep(Duration::from_secs(10));
    let stage = host.look(&pairing);
    assert!(matches!(stage, Stage::Waits { .. }), "{stage:?}");
    assert_eq!(heard.try_recv().ok(), None);
    // What it missed comes in order.
    drop(goes_on);
    let heard = Heard::by(heard);
    assert_eq!(heard.next().stage, Shown::Connecting);
    assert!(matches!(heard.next().stage, Shown::Waits { .. }));
}

#[test]
fn an_open_pairing_goes_with_its_swarmed() {
    let host = host();
    let (_pairing, heard) = host.waiting(MAIN);
    let core = host.core;
    // The thread that looks holds it for as long as each look takes.
    wait_until("only looks hold the core", || Arc::strong_count(&core) == 1);
    drop(core);
    let after = heard.to_come.recv_timeout(WAIT_LIMIT);
    assert_eq!(after, Err(RecvTimeoutError::Disconnected));
}

#[tokio::test]
async fn whatever_ends_it_voids_the_code_and_is_the_last_thing_told() {
    let host = host();
    let closed = "The pairing was ended before a new phone was paired. The code pairs nobody any \
                  more.";
    // By its id, and by none.
    for by_id in [true, false] {
        let (pairing, heard) = host.waiting(MAIN);
        host.close(MAIN, by_id.then_some(pairing.id));
        assert_eq!(heard.over(), closed);
        assert_eq!(host.claim(&pairing), Word::Ended);
        assert_eq!(host.look(&pairing), Stage::Ended);
    }
    // By another, in the same window or in another.
    for owner in [MAIN, OTHER] {
        let (pairing, heard) = host.waiting(MAIN);
        let (newer, _newer_heard) = host.open(owner);
        let why = heard.over();
        assert!(why.contains("another pairing was started"), "{why}");
        assert_eq!(host.claim(&pairing), Word::Ended);
        assert_eq!(host.look(&newer), Stage::Unheard);
        host.close(owner, None);
    }
    // While it asks, a no is what the phone hears of it, and nobody is paired.
    let (pairing, heard, _) = host.asking(MAIN);
    host.close(MAIN, None);
    assert_eq!(heard.over(), closed);
    assert_eq!(host.claim(&pairing), Word::Ended);
    // As its window goes, but not as another does.
    let (pairing, heard) = host.waiting(MAIN);
    host.core.phone_pairing_window_gone(OTHER);
    heard.nothing_for(SOME_LOOKS);
    host.core.phone_pairing_window_gone(MAIN);
    assert_eq!(heard.over(), closed);
    assert_eq!(host.claim(&pairing), Word::Ended);
    // As Swarmed quits.
    let (pairing, heard) = host.waiting(OTHER);
    host.core.leave().await;
    assert_eq!(heard.over(), closed);
    assert_eq!(host.claim(&pairing), Word::Ended);
    assert_eq!(host.paired(), 0);
}

/// A start asks the system for the computer's name and writes the store, and a window goes on the
/// app's main thread.
#[test]
fn a_window_that_goes_during_a_start_waits_for_nothing_and_what_it_started_ends() {
    let host = host();
    let (goes_on, start) = host.start_under_way(MAIN);
    let core = Arc::clone(&host.core);
    let goes = std::thread::spawn(move || core.phone_pairing_window_gone(MAIN));
    wait_until("the window waits for the start", || goes.is_finished());
    assert!(!start.is_finished(), "the start is under way");
    drop(goes_on);
    let (pairing, heard) = start.join().expect("starts");
    let last = heard.in_the_end();
    assert_eq!(last.stage, Shown::Over, "{last:?}");
    assert!(last.said.contains("was ended before"), "{last:?}");
    assert_eq!(host.claim(&pairing), Word::Ended);
}

/// The page of a window that is put away is still there, and shows the dialog when it comes back.
#[test]
fn a_window_put_away_before_its_start_returned_has_its_code_voided_and_hears_so() {
    let host = host();
    // Before the start began, when there was nothing to end.
    host.core.phone_pairing_window_gone(MAIN);
    let before = host.open_in(MAIN, || true);
    // Right after the start found it shown.
    let core = Arc::clone(&host.core);
    let after = host.open_in(MAIN, move || {
        core.phone_pairing_window_gone(MAIN);
        false
    });
    for (pairing, heard) in [before, after] {
        let last = heard.in_the_end();
        assert_eq!(last.stage, Shown::Over, "{last:?}");
        assert!(last.said.contains("pairs nobody any more"), "{last:?}");
        assert_eq!(host.look(&pairing), Stage::Ended);
        assert_eq!(host.claim(&pairing), Word::Ended);
    }
}

#[test]
fn a_window_gone_before_its_start_returned_keeps_no_way_in_open() {
    // How long a phone can still be told that the code is void, and the way in stays open for that.
    let host = host_with(PhonePairingTimes {
        known: 1,
        ..times()
    });
    let wanted = |core: &Core| core.phone_endpoint_wanted().expect("asks");
    let core = Arc::clone(&host.core);
    let (pairing, heard) = host.open_in(MAIN, move || {
        // Even a relay may have answered by now, which gives the code its five minutes.
        core.phone_pairing_stands(&relay()).expect("says");
        assert!(wanted(&core));
        true
    });
    assert_eq!(heard.in_the_end().stage, Shown::Over);
    assert_eq!(host.look(&pairing), Stage::Ended);
    wait_until("the way in is still wanted", || !wanted(&host.core));
}

#[test]
fn a_code_nobody_used_and_a_no_end_it_and_say_so() {
    let host = host_with(PhonePairingTimes { code: 1, ..times() });
    let (_pairing, heard) = host.waiting(MAIN);
    let why = heard.over();
    assert!(why.contains("no phone used the code in time"), "{why}");

    let host = self::host();
    let (pairing, heard, _) = host.asking(MAIN);
    assert_eq!(host.answer(MAIN, pairing.id, false), None);
    let why = heard.over();
    assert!(why.contains("you said no"), "{why}");
    assert_eq!(host.paired(), 0);
}

#[test]
fn a_question_nobody_answered_ends_it_and_a_yes_after_that_counts_for_nothing() {
    // Long enough for a busy computer to come to the question before its time is up.
    let host = host_with(PhonePairingTimes {
        answer: 5,
        ..times()
    });
    let (pairing, heard, _) = host.asking(MAIN);
    let why = heard.over();
    assert!(why.contains("nobody said yes in time"), "{why}");
    // It is not open there any more, and a yes that comes now pairs nobody.
    let late = host.answer(MAIN, pairing.id, true).expect("did not count");
    assert!(late.contains("did not count"), "{late}");
    assert_eq!(host.paired(), 0);
}

#[test]
fn another_window_or_an_earlier_pairing_changes_nothing() {
    let host = host();
    let (earlier, _) = host.waiting(MAIN);
    let (pairing, heard, _) = host.asking(MAIN);
    for (owner, id) in [
        (OTHER, pairing.id),
        (MAIN, earlier.id),
        (MAIN, pairing.id + 1),
    ] {
        for yes in [true, false] {
            let said = host.answer(owner, id, yes).expect("did not count");
            assert!(said.contains("not open here"), "{said}");
        }
        host.close(owner, Some(id));
    }
    host.close(OTHER, None);
    heard.nothing_for(SOME_LOOKS);
    let stage = host.look(&pairing);
    assert!(matches!(stage, Stage::Asks { .. }), "{stage:?}");
    assert_eq!(host.paired(), 0);
    // The window that has it open goes on.
    assert_eq!(host.answer(MAIN, pairing.id, true), None);
    assert_eq!(host.paired(), 1);
}

#[test]
fn a_yes_before_a_phone_shows_a_number_pairs_nobody_and_says_so() {
    let host = host();
    let (pairing, heard) = host.waiting(MAIN);
    let early = host.answer(MAIN, pairing.id, true).expect("did not count");
    assert!(early.contains("no phone shows a number"), "{early}");
    heard.nothing_for(SOME_LOOKS);
    assert_eq!(host.paired(), 0);
}

#[test]
fn a_yes_while_phones_are_not_answered_is_told_why_and_has_to_be_given_again() {
    let host = host();
    let (pairing, heard, _) = host.asking(MAIN);
    set(&host.core, true, false);
    let off = host.answer(MAIN, pairing.id, true).expect("did not count");
    assert!(off.starts_with("The phone app was turned off"), "{off}");
    assert!(off.contains("Your yes did not count"), "{off}");
    let seen = heard.next();
    assert_eq!(seen.stage, Shown::NoWayIn);
    assert!(seen.said.contains("asked again"), "{seen:?}");

    set(&host.core, true, true);
    let seen = heard.next();
    assert!(matches!(seen.stage, Shown::Asks { .. }), "{seen:?}");
    assert_eq!(host.paired(), 0, "the yes from before counts for nothing");
    assert_eq!(host.answer(MAIN, pairing.id, true), None);
    assert_eq!(host.paired(), 1);
}

#[test]
fn a_window_closed_right_after_the_yes_hears_that_a_phone_was_paired() {
    let host = host();
    let (pairing, heard, _) = host.asking(MAIN);
    assert_eq!(host.answer(MAIN, pairing.id, true), None);
    host.close(MAIN, None);
    let last = heard.last();
    assert!(matches!(last.stage, Shown::Paired { .. }), "{last:?}");
    assert_eq!(host.paired(), 1);
}

/// Everything a whole pairing tells a window and the rest of this Swarmed, and what is printed of
/// it, with the pairing.
fn all_that_is_told() -> (PhonePairing, Vec<String>) {
    let host = host();
    let mut bus = host.core.subscribe();
    let (pairing, heard, _) = host.asking(MAIN);
    assert_eq!(host.answer(MAIN, pairing.id, true), None);
    heard.last();
    let mut told = vec![
        format!("{pairing:?}"),
        format!("{:?}", host.core.phone_status()),
    ];
    for seen in heard.so_far.take() {
        told.push(format!("{seen:?}"));
        told.push(serde_json::to_string(&seen).expect("writes"));
    }
    told.extend(std::iter::from_fn(|| bus.try_recv().ok()).map(|event| format!("{event:?}")));
    (pairing, told)
}

#[test]
fn the_code_is_in_nothing_that_is_told_or_printed() {
    let (pairing, told) = all_that_is_told();
    let stages = ["connecting", "waits", "asks", "paired"];
    for stage in stages.map(|stage| format!("\"stage\":\"{stage}\"")) {
        assert!(told.iter().any(|said| said.contains(&stage)), "{stage}");
    }
    let secrets = [pairing.code.as_str(), "SWARMED1", pairing.qr[10].as_str()];
    for said in told {
        assert!(
            !secrets.iter().any(|secret| said.contains(secret)),
            "{said}"
        );
    }
}

/// The one place the window has it from, by the names it reads.
#[test]
fn the_reply_to_the_start_holds_the_code_and_nothing_else_but_its_qr_code_and_id() {
    let host = host();
    let (pairing, _heard) = host.open(MAIN);
    let reply = serde_json::to_value(&pairing).expect("writes");
    let whole = serde_json::json!({
        "id": pairing.id, "code": pairing.code, "qr": pairing.qr,
    });
    assert_eq!(reply, whole);
    assert!(pairing.code.starts_with("SWARMED1-"));
}

#[test]
fn nothing_is_shown_by_default() {
    let fx = fixture();
    let core = core_on(&fx);
    core.arrive().expect("arrives");
    let status = core.phone_status();
    assert!(!status.shown);
    assert_eq!(status.connection, PhoneConnection::Off);
    let written = serde_json::to_value(&status).expect("writes");
    assert_eq!(written["shown"], false);
    assert_eq!(written["connection"], "off");
    // Remote access alone, for browsers, shows nothing of it either.
    set(&core, true, false);
    assert!(!core.phone_status().shown);
    assert_eq!(core.phone_host_key().expect("reads"), None);
}

#[test]
fn how_the_phone_app_stands_is_said_for_every_way_it_can() {
    let host = host();
    let core = &host.core;
    name_relays(core, &[RELAY]);
    let said = |stands: PhoneConnection| {
        core.phone_connection_set(stands.clone());
        let status = core.phone_status();
        assert!(status.shown);
        assert_eq!(status.connection, stands);
        status.said
    };
    let closed = said(PhoneConnection::Off);
    assert!(
        closed.contains("closed until a phone is paired"),
        "{closed}"
    );
    let why = || "the reason".to_string();
    let address = || "https://relay.example./".to_string();
    let since = now();
    for (stands, parts) in [
        (PhoneConnection::Connecting, ["is being opened", "a relay"]),
        (
            relay(),
            ["Phones reach this Mac", "https://relay.example./"],
        ),
        (
            PhoneConnection::NoRelay { since, why: why() },
            [
                "No relay has answered since ",
                "the reason. It is tried again by itself.",
            ],
        ),
        (
            PhoneConnection::RelayRefuses {
                since,
                relay: address(),
            },
            [
                "has refused this version of Swarmed since ",
                "update Swarmed",
            ],
        ),
        (
            PhoneConnection::HostKey(why()),
            ["No phone can connect", "the reason"],
        ),
        (
            PhoneConnection::CouldNotOpen(why()),
            ["the reason", "It is tried again every few seconds."],
        ),
    ] {
        let said = said(stands);
        assert!(parts.iter().all(|part| said.contains(part)), "{said}");
    }

    // Wanted and not open yet, it is about to be.
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    let soon = said(PhoneConnection::Off);
    assert!(soon.contains("is being opened"), "{soon}");
    // Off, it is still shown for the phone that is paired.
    set(core, true, false);
    let off = said(PhoneConnection::Off);
    assert!(off.starts_with("The phone app is off"), "{off}");
    set(core, false, true);
    let off = said(PhoneConnection::Off);
    assert!(off.starts_with("Remote access is off"), "{off}");
    set(core, true, true);

    // One that arrived second answers no phone, until the first has gone.
    let second = core_on(&host.fx);
    second.arrive().expect("arrives");
    let elsewhere = second.phone_status().said;
    assert!(elsewhere.starts_with("Another Swarmed"), "{elsewhere}");
    drop(host.core);
    let soon = second.phone_status().said;
    assert!(soon.contains("within a few seconds"), "{soon}");
}

#[test]
fn the_relays_are_listed_with_a_mark_at_the_one_in_use() {
    let host = host();
    let core = &host.core;
    let listed = || {
        let status = core.phone_status();
        let relays = status.relays.into_iter();
        let relays: Vec<_> = relays.map(|relay| (relay.address, relay.in_use)).collect();
        (relays, status.relays_named)
    };
    let default = |used: Option<&str>| {
        let relay = |relay: &str| (relay.to_string(), used == Some(relay));
        (PHONE_RELAYS.map(relay).to_vec(), false)
    };
    assert_eq!(listed(), default(None));
    core.phone_connection_set(PhoneConnection::Relay {
        relay: PHONE_RELAYS[2].to_string(),
    });
    assert_eq!(listed(), default(Some(PHONE_RELAYS[2])));

    name_relays(core, &["https://home.example", RELAY, "http://no.example"]);
    let own = |used: bool| {
        let relays = [("https://home.example/", false), (RELAY, used)];
        (
            relays
                .map(|(relay, used)| (relay.to_string(), used))
                .to_vec(),
            true,
        )
    };
    assert_eq!(listed(), own(false));
    core.phone_connection_set(relay());
    assert_eq!(listed(), own(true));
    // Settings may say an address, and what is printed of the status does not.
    let status = core.phone_status();
    assert!(!format!("{:?}", status.relays).contains("example"));
    assert!(status.settings_file.ends_with("settings.toml"));
}

#[test]
fn a_relay_that_is_not_in_the_list_and_a_list_of_no_use_are_said() {
    let host = host();
    let core = &host.core;
    core.phone_connection_set(relay());
    let said = |named: &[&str]| {
        name_relays(core, named);
        core.phone_status().said
    };
    for list in [&["https://home.example"][..], &[]] {
        let still = said(list);
        assert!(
            still.contains(RELAY) && still.contains("until one of the relays in the list answers"),
            "{still}"
        );
    }
    let before = said(&["http://no.example"]);
    assert!(
        before.contains(RELAY) && before.contains("as before"),
        "{before}"
    );
    for stands in [PhoneConnection::Off, PhoneConnection::Connecting] {
        core.phone_connection_set(stands);
        let none = said(&["http://no.example"]);
        assert!(
            none.starts_with("No phone can connect: none of the addresses in remote_relays"),
            "{none}"
        );
        assert_eq!(core.phone_status().relays, []);
        assert!(core.phone_status().relays_named);
    }
}

#[test]
fn a_window_hears_that_the_relays_changed_under_its_code() {
    let host = host();
    let (_pairing, heard) = host.open(MAIN);
    host.core.phone_pairing_relays_changed().expect("ends");
    let end = heard.in_the_end();
    assert_eq!(end.stage, Shown::Over);
    assert!(
        end.said.contains("the list of relays was changed") && end.said.contains("Start again"),
        "{}",
        end.said
    );
}
