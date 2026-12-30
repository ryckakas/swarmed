//! `swarmed device pair --app`'s own tests: what is said at each stage, what counts as an answer,
//! and whole pairings on a core of the test's own, typed into a terminal of its own. The test plays
//! the Swarmed that answers phones, and the phone.

use std::ffi::OsStr;
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::Mutex;
use std::time::Instant;

use jiff::tz::TimeZone;
use rustix::fs::OFlags;
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use swarmed_core::phone_words::no_way_in;
use swarmed_core::{DeviceKind, KEY_BYTES, PhoneConnection, PhonePairingTimes};
use swarmed_protocol::{PairingCode, PairingWord};
use tempfile::TempDir;
use tokio::sync::oneshot;

use super::*;
use crate::testing::core_on;
use crate::times::local;

// What the command prints of the words it shares with Settings, written out: a change of one there
// that would change it here has to be made here too.

const BEGUN: &str = "The code appears here once a relay answers. Ctrl-C ends this.";

const REMOTE_ACCESS_OFF: &str = "Remote access is off, so no phone can reach this Mac: turn it on \
                                 in Settings → Remote access, or run swarmed serve in another \
                                 terminal, which turns it on.";

const PHONE_APP_OFF: &str = "The phone app was turned off, so no phone can reach this Mac: put \
                             remote_phone = true into settings.toml to go on.";

const NO_HOUSE: &str = "No Swarmed is open to answer the phone: open the app, or run swarmed serve \
                        in another terminal.";

const UNHEARD: &str = "The Swarmed that is open has not noticed this pairing. It is probably an \
                       older version, which cannot pair phones: update it, or quit it and open it \
                       again if it was updated while it ran.";

const CONNECTING: &str = "No relay has answered yet, so no phone can connect: this Mac may be \
                          offline, its network may block relays, or their addresses may be wrong. \
                          It is tried again by itself.";

const TIME_GOES_ON: &str = "The code's time goes on meanwhile.";

const YES_WAITS: &str = "Your yes did not count: you are asked again once phones can reach this \
                         Mac.";

const YES_ASKED_AGAIN: &str = "Your yes did not count, because phones could not reach this Mac at \
                               that moment. So you are asked again.";

const KNOWN_ALREADY: &str = "A phone that is paired with this Mac already only takes over its \
                             relays by the code. Nothing is asked here then: press Ctrl-C.";

const STOPPED: &str = "ended before a new phone was paired. The code pairs nobody any more";

/// How long anything is waited for: the whole suite runs at once.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// A moment to look at the pairing at, in seconds since 1970.
const NOW: i64 = 1_000_000;

const CODE: &str = "SWARMED1-MADEUP";

/// The keys of two phones, made up.
const PHONE: [u8; KEY_BYTES] = [1; KEY_BYTES];
const OTHER: [u8; KEY_BYTES] = [2; KEY_BYTES];

fn relay() -> PhoneConnection {
    PhoneConnection::Relay {
        relay: "https://relay.example./".to_string(),
    }
}

/// A dialogue in a terminal of this size, of which nothing was said yet.
fn dialogue_in(size: fn() -> Option<(usize, usize)>) -> Dialogue {
    let pairing = PhonePairing {
        id: 7,
        code: CODE.to_string(),
        qr: vec!["1".repeat(61); 61],
    };
    let screen = Screen {
        size,
        coloured: false,
    };
    Dialogue::of(pairing, screen)
}

fn dialogue() -> Dialogue {
    dialogue_in(|| Some((80, 60)))
}

const fn waits() -> Stage {
    Stage::Waits { until: NOW + 300 }
}

fn asks() -> Stage {
    Stage::Asks {
        name: "Pixel 9".to_string(),
        number: "0482".to_string(),
        until: NOW + 300,
    }
}

impl Dialogue {
    /// What is said at `stage`, after which it only looks again.
    fn says(&mut self, stage: Stage, now: i64) -> Vec<String> {
        let said = self.at(stage, now);
        assert_eq!(said.next, Next::Look, "{:?}", said.lines);
        said.lines
    }

    /// Why no phone was paired, at a stage that is an end.
    fn over(&mut self, stage: Stage) -> String {
        match self.at(stage, NOW).next {
            Next::Over(why) => why,
            other => panic!("it goes on: {other:?}"),
        }
    }
}

#[test]
fn the_code_is_printed_once_with_what_it_is_for_though_it_waits_again() {
    let mut dialogue = dialogue();
    let lines = dialogue.says(waits(), NOW);
    let (qr, below) = lines.split_at(35);
    assert!(
        qr.iter().all(|line| line.chars().count() == 69),
        "61 modules and the light around them"
    );
    assert_eq!(
        below,
        [
            "Scan the QR code with the app, or give it this text:",
            CODE,
            "The code is for your own phone alone: show it to nobody. It can be used once, within \
             5 minutes.",
            KNOWN_ALREADY,
        ]
    );
    // Nor when the way in was gone for a while.
    assert_eq!(dialogue.says(waits(), NOW + 1), Vec::<String>::new());
    let off = || Stage::NotServed(PhoneUnserved::NoHouse);
    assert_eq!(dialogue.says(off(), NOW + 2), [NO_HOUSE, TIME_GOES_ON]);
    assert_eq!(
        dialogue.says(waits(), NOW + 60),
        ["Phones can reach this Mac again. The code above can be used for 4 minutes."]
    );
    assert_eq!(dialogue.says(waits(), NOW + 61), Vec::<String>::new());
    // It may happen again, and is said again then.
    assert_eq!(dialogue.says(off(), NOW + 70), [NO_HOUSE, TIME_GOES_ON]);
}

#[test]
fn a_terminal_too_small_for_the_qr_code_is_told_so_and_has_the_text() {
    let lines = dialogue_in(|| Some((68, 60))).says(waits(), NOW);
    assert_eq!(
        lines[..2],
        [
            "The QR code needs 69 columns and this terminal has 68, so it is left out. Give the \
             app this text instead:",
            CODE
        ]
    );
    // Just wide enough, and too low to show all of it at once.
    let lines = dialogue_in(|| Some((69, 24))).says(waits(), NOW);
    assert_eq!(
        lines[35],
        "The QR code is 35 lines high: make this window higher to see all of it."
    );
    assert_eq!(lines[37], CODE);
    // Down a pipe there is no size to go by.
    let lines = dialogue_in(|| None).says(waits(), NOW);
    assert_eq!(lines[36], CODE);
}

#[test]
fn what_stands_in_the_way_is_said_once_for_each_thing() {
    let unserved = [
        (PhoneUnserved::RemoteAccessOff, REMOTE_ACCESS_OFF),
        (PhoneUnserved::PhoneAppOff, PHONE_APP_OFF),
        (PhoneUnserved::NoHouse, NO_HOUSE),
    ];
    let mut dialogue = dialogue();
    for (why, said) in unserved {
        assert_eq!(dialogue.says(Stage::NotServed(why), NOW), [said]);
        for later in 1..100 {
            let lines = dialogue.says(Stage::NotServed(why), NOW + later);
            assert_eq!(lines, Vec::<String>::new(), "{why:?}");
        }
    }
    assert!(REMOTE_ACCESS_OFF.contains("Settings → Remote access"));
    assert!(REMOTE_ACCESS_OFF.contains("run swarmed serve"));
    assert!(PHONE_APP_OFF.contains("remote_phone = true"));
    assert!(NO_HOUSE.contains("open the app, or run swarmed serve"));
}

fn no_relay(why: &str) -> Stage {
    Stage::NoRelay(PhoneConnection::NoRelay {
        since: NOW,
        why: why.to_string(),
    })
}

#[test]
fn no_relay_is_said_after_a_while_and_then_why() {
    let nothing = Vec::<String>::new();
    let mut dialogue = dialogue();
    // The one that is open may be a moment late, and then it is only connecting.
    assert_eq!(dialogue.says(Stage::Unheard, NOW), nothing);
    assert_eq!(dialogue.says(Stage::Unheard, NOW + 9), nothing);
    let connecting = || Stage::NoRelay(PhoneConnection::Connecting);
    assert_eq!(dialogue.says(connecting(), NOW + 10), nothing);
    assert_eq!(dialogue.says(connecting(), NOW + 19), nothing);
    assert_eq!(dialogue.says(connecting(), NOW + 20), [CONNECTING]);
    assert_eq!(dialogue.says(connecting(), NOW + 21), nothing);
    // Why comes later, and may change.
    let at = local(NOW, TimeZone::system());
    for why in ["this Mac may be offline", "the relay could not be reached"] {
        let said = format!(
            "No relay has answered since {at}, so no phone can connect: {why}. It is tried again \
             by itself."
        );
        assert_eq!(dialogue.says(no_relay(why), NOW + 22), [said]);
        assert_eq!(dialogue.says(no_relay(why), NOW + 23), nothing);
    }
}

#[test]
fn an_older_swarmed_is_guessed_after_a_while_and_a_short_loss_of_the_relay_is_not_spoken_of() {
    let nothing = Vec::<String>::new();
    let mut dialogue = dialogue();
    assert_eq!(dialogue.says(Stage::Unheard, NOW), nothing);
    assert_eq!(dialogue.says(Stage::Unheard, NOW + 10), [UNHEARD]);
    assert!(UNHEARD.contains("older version"));
    // A relay lost for less than that is not spoken of, once the code is there.
    dialogue.says(waits(), NOW + 11);
    assert_eq!(dialogue.says(no_relay("gone"), NOW + 12), nothing);
    assert_eq!(dialogue.says(waits(), NOW + 21), nothing);
    assert_eq!(dialogue.says(no_relay("gone"), NOW + 22), nothing);
    let lines = dialogue.says(no_relay("gone"), NOW + 32);
    assert_eq!(lines[1..], [TIME_GOES_ON]);
}

#[test]
fn why_no_phone_can_connect_is_said_for_every_way_it_stands() {
    let at = local(NOW, TimeZone::system());
    let relay_address = "https://relay.example./".to_string();
    let why = || "the reason".to_string();
    for clear in [PhoneConnection::Off, PhoneConnection::Connecting, relay()] {
        assert_eq!(no_way_in(&clear), None);
    }
    for (stands, said) in [
        (
            PhoneConnection::NoRelay {
                since: NOW,
                why: why(),
            },
            format!(
                "No relay has answered since {at}, so no phone can connect: the reason. It is \
                 tried again by itself."
            ),
        ),
        (
            PhoneConnection::RelayRefuses {
                since: NOW,
                relay: relay_address,
            },
            format!(
                "The relay https://relay.example./ has refused this version of Swarmed since {at}, \
                 so no phone can connect: update Swarmed. It is tried again by itself."
            ),
        ),
        (
            PhoneConnection::HostKey(why()),
            "No phone can connect: the reason.".to_string(),
        ),
        (
            PhoneConnection::CouldNotOpen(why()),
            "No phone can connect: the reason. It is tried again every few seconds.".to_string(),
        ),
    ] {
        assert_eq!(no_way_in(&stands), Some(said));
    }
}

#[test]
fn the_question_shows_the_number_first_and_says_when_no_is_right() {
    let mut dialogue = dialogue();
    dialogue.says(waits(), NOW);
    let scanned = || Stage::Scanned {
        name: "Pixel 9\u{1b}[2J".to_string(),
        until: NOW + 300,
    };
    assert_eq!(
        dialogue.says(scanned(), NOW),
        [
            "A phone has scanned the code. A number to compare appears here in a moment. The phone \
             calls itself: Pixel 9[2J"
        ]
    );
    assert_eq!(dialogue.says(scanned(), NOW), Vec::<String>::new());
    assert!(!dialogue.asks(), "it has no number yet");

    let said = dialogue.at(asks(), NOW);
    assert_eq!(said.next, Next::Hear);
    assert_eq!(
        said.lines,
        [
            "",
            "A phone asks to be paired. Its number is 0482.",
            "It calls itself: Pixel 9",
            "Anyone can choose that name, so go by the number alone. It has to be on your own \
             phone right now.",
            "If your phone shows another number, or none, answer no: then somebody else has used \
             the code.",
            "Is 0482 on your phone? Type yes and press Enter within 5 minutes. Enter alone, or \
             anything else, is a no. [y/N]",
        ]
    );
    // Asked once, and heard from then on.
    assert_eq!(dialogue.says(asks(), NOW + 1), Vec::<String>::new());
    assert!(dialogue.asks());
}

#[test]
fn a_question_goes_when_phones_are_not_answered_any_more_and_comes_back_whole() {
    let mut dialogue = dialogue();
    dialogue.says(waits(), NOW);
    let question = dialogue.at(asks(), NOW).lines;
    let off = || Stage::NotServed(PhoneUnserved::PhoneAppOff);
    assert_eq!(
        dialogue.says(off(), NOW + 1),
        [PHONE_APP_OFF, QUESTION_GONE]
    );
    assert!(!dialogue.asks());
    assert_eq!(dialogue.says(off(), NOW + 2), Vec::<String>::new());
    let again = dialogue.at(asks(), NOW + 3);
    assert_eq!(again.lines, question);
    // What was typed before it was asked again counts for nothing.
    assert_eq!(again.next, Next::Hear);
}

#[test]
fn a_yes_that_did_not_count_is_asked_for_again_and_never_called_late() {
    let unanswered = || Stage::Unanswered {
        name: "Pixel 9".to_string(),
    };
    for (why, said) in [
        (PhoneUnserved::RemoteAccessOff, REMOTE_ACCESS_OFF),
        (PhoneUnserved::PhoneAppOff, PHONE_APP_OFF),
        (PhoneUnserved::NoHouse, NO_HOUSE),
    ] {
        let mut dialogue = dialogue();
        let question = dialogue.at(asks(), NOW).lines;
        dialogue.answered(true);
        assert_eq!(
            dialogue.says(Stage::NotServed(why), NOW + 1),
            [said, YES_WAITS]
        );
        assert_eq!(
            dialogue.says(Stage::NotServed(why), NOW + 2),
            Vec::<String>::new()
        );
        let again = dialogue.at(asks(), NOW + 3);
        assert_eq!((again.lines, again.next), (question, Next::Hear));

        // Its time may run out before phones are answered again.
        dialogue.answered(true);
        dialogue.says(Stage::NotServed(why), NOW + 4);
        let over = dialogue.over(unanswered());
        assert!(!over.contains("too late"), "{over}");
    }
    // They may be answered again by the very next look.
    let mut dialogue = dialogue();
    let question = dialogue.at(asks(), NOW).lines;
    dialogue.answered(true);
    let again = dialogue.at(asks(), NOW + 1);
    assert_eq!(again.lines[0], YES_ASKED_AGAIN);
    assert_eq!(again.lines[1..], question);
    assert_eq!(again.next, Next::Hear);
}

#[test]
fn a_look_that_fails_is_said_once_and_leaves_the_question_open() {
    let error = || swarmed_core::Error::DeviceNotPaired(3);
    let mut dialogue = dialogue();
    dialogue.at(asks(), NOW);
    let said = dialogue.unread(&error());
    assert_eq!(said.next, Next::Look);
    assert!(
        said.lines[0].starts_with("How the pairing stands cannot be read"),
        "{said:?}"
    );
    assert_eq!(dialogue.unread(&error()).lines, Vec::<String>::new());
    assert!(dialogue.asks());
}

#[test]
fn every_end_has_a_wording_of_its_own() {
    let name = || "Pixel\u{7} 9".to_string();
    let ends = [
        (
            Stage::Refused,
            "no phone was paired: you said no, so the phone was refused. The code is used up. Run \
             swarmed device pair --app for a new code.",
        ),
        (
            Stage::Expired,
            "no phone was paired: no phone used the code in time. Run swarmed device pair --app for \
             a new code.",
        ),
        (
            Stage::Unanswered { name: name() },
            "no phone was paired: a phone scanned the code, and nobody said yes in time. Run \
             swarmed device pair --app for a new code. The phone called itself: Pixel 9",
        ),
        (
            Stage::Replaced,
            "no phone was paired: another pairing was started, which ended this one: only the \
             newest code counts",
        ),
        (
            Stage::RelaysChanged,
            "no phone was paired: the list of relays was changed, and the code names the old ones. \
             Run swarmed device pair --app for a new code.",
        ),
        (
            Stage::Ended,
            "no phone was paired: the pairing is over. This Mac probably slept, or this command \
             was paused, for about half a minute or longer. It can also be that this Mac's host key \
             is gone. Run swarmed device pair --app for a new code.",
        ),
    ];
    for (end, said) in ends {
        let mut dialogue = dialogue();
        dialogue.says(waits(), NOW);
        assert_eq!(dialogue.over(end.clone()), said);
        // After a yes that no longer counted, the same reason stands behind it.
        dialogue.answered(true);
        let (none, why) = said.split_once(": ").expect("has a reason");
        assert_eq!(
            dialogue.over(end),
            format!("{none}: your yes came too late: {why}")
        );
    }
    let device = PairedDevice {
        id: 12,
        name: name(),
        kind: DeviceKind::PhoneApp,
        paired_at: NOW,
        last_seen_at: None,
        connected: None,
        app: None,
        push: None,
    };
    let said = dialogue().at(Stage::Paired(device.clone()), NOW);
    assert_eq!(said.next, Next::Paired(device.clone()));
    assert_eq!(
        paired(&device),
        "Paired, as device 12: Pixel 9\nIf you lose the phone, run swarmed device revoke 12 at once."
    );
}

#[test]
fn only_a_yes_is_a_yes() {
    for yes in ["y\n", "yes\n", " Yes \r\n", "Y\n"] {
        assert!(is_yes(Some(yes)), "{yes:?}");
    }
    for no in [
        "\n",
        "",
        " \n",
        "n\n",
        "no\n",
        "yep\n",
        "yy\n",
        "\u{1b}[Ay\n",
        "0482\n",
    ] {
        assert!(!is_yes(Some(no)), "{no:?}");
    }
    assert!(!is_yes(None));
}

#[test]
fn how_long_is_said_in_minutes_and_the_last_one_in_seconds() {
    for (seconds, said) in [
        (300, "5 minutes"),
        (299, "5 minutes"),
        (240, "4 minutes"),
        (61, "2 minutes"),
        (60, "1 minute"),
        (59, "59 seconds"),
        (1, "1 second"),
        (0, "1 second"),
    ] {
        assert_eq!(lasting(seconds), said, "{seconds}");
    }
}

/// A terminal of the test's own.
struct Keyboard {
    keys: File,
}

/// A keyboard, and the terminal that has what is typed on it.
fn keyboard() -> (Keyboard, File) {
    // Never this process's own terminal, whose Ctrl-C it would have.
    let keys = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).expect("opens");
    grantpt(&keys).expect("grants");
    unlockpt(&keys).expect("unlocks");
    let name = ptsname(&keys, Vec::new()).expect("has a name");
    let no_ctty = i32::try_from(OFlags::NOCTTY.bits()).expect("fits");
    let terminal = File::options()
        .read(true)
        .write(true)
        .custom_flags(no_ctty)
        .open(OsStr::from_bytes(name.to_bytes()))
        .expect("opens");
    let keys = File::from(keys);
    (Keyboard { keys }, terminal)
}

impl Keyboard {
    fn types(&mut self, text: &str) {
        self.keys.write_all(text.as_bytes()).expect("types");
    }

    /// Types `text`, and waits until the terminal has it, which its echo says.
    fn has_typed(&mut self, text: &str) {
        self.types(text);
        let echo = text.replace('\n', "\r\n");
        let mut seen = Vec::new();
        while !String::from_utf8_lossy(&seen).ends_with(&echo) {
            let mut some = [0; 64];
            let read = self.keys.read(&mut some).expect("echoes");
            seen.extend_from_slice(&some[..read]);
        }
    }
}

#[tokio::test]
async fn what_was_typed_before_the_question_is_thrown_away_half_a_line_too() {
    let (mut keyboard, terminal) = keyboard();
    let mut typed = Typed::on(terminal);
    keyboard.has_typed("y\nyes\ny");
    typed.forget().expect("throws it away");
    keyboard.types("\n");
    assert_eq!(typed.line().await.as_deref(), Some("\n"), "Enter alone");
    keyboard.types("yes\n");
    assert_eq!(typed.line().await.as_deref(), Some("yes\n"));

    // Asked once more, by a thread that reads already.
    keyboard.has_typed("yes\n");
    tokio::time::sleep(Duration::from_millis(100)).await;
    keyboard.has_typed("ye");
    typed.forget().expect("throws it away");
    keyboard.types("n\n");
    assert_eq!(typed.line().await.as_deref(), Some("n\n"));
    // Input that ends is no line, and stays ended.
    keyboard.types("\u{4}");
    assert_eq!(typed.line().await, None);
    typed.forget().expect("throws it away");
    assert_eq!(typed.line().await, None);
}

/// The user's data, and the Swarmed that answers phones on it.
struct Host {
    core: Core,
    _dir: TempDir,
}

/// One with remote access on and the phone app off, as it is before the first pairing.
fn host() -> Host {
    host_with(PhonePairingTimes::default())
}

fn host_with(times: PhonePairingTimes) -> Host {
    let dir = TempDir::new().expect("temp dir");
    let mut core = core_on(&dir.path().canonicalize().expect("temp dir resolves"));
    core.set_phone_pairing_times(times);
    core.arrive_without_window().expect("arrives");
    let host = Host { core, _dir: dir };
    host.set(|settings| settings.remote_access = true);
    host
}

impl Host {
    fn set(&self, change: impl FnOnce(&mut Settings)) {
        let mut settings = self.core.settings().expect("reads");
        change(&mut settings);
        self.core.set_settings(&settings).expect("saves");
    }

    fn devices(&self) -> Vec<PairedDevice> {
        self.core.paired_devices().expect("lists")
    }

    /// What the phone with this key hears that claims the code.
    fn claim(&self, code: &str, phone: &[u8; KEY_BYTES]) -> PairingWord {
        let secret = PairingCode::read(code).expect("is a code").secret;
        let code_key = ed25519_dalek::SigningKey::from_bytes(&secret).verifying_key();
        let under = self
            .core
            .phone_host_key()
            .expect("reads")
            .expect("is there");
        let word = self
            .core
            .phone_pairing_claim(&under, &code_key.to_bytes(), "Pixel 9", phone);
        word.expect("can be told")
    }

    /// The number the phone with this key hears that calls with it.
    fn number(&self, phone: &[u8; KEY_BYTES]) -> String {
        let under = self
            .core
            .phone_host_key()
            .expect("reads")
            .expect("is there");
        match self.core.phone_pairing_called(&under, phone) {
            Ok(PairingWord::Number { number, .. }) => number,
            other => panic!("no number: {other:?}"),
        }
    }
}

/// What the command printed so far.
#[derive(Default)]
struct Told(Mutex<Vec<String>>);

impl Told {
    fn lines(&self) -> Vec<String> {
        self.0.lock().expect("told").clone()
    }

    fn tell(&self, line: &str) {
        self.0.lock().expect("told").push(line.to_string());
    }

    /// Waits for the `count`th line that starts with `start`.
    async fn nth(&self, count: usize, start: &str) -> String {
        let until = Instant::now() + WAIT_LIMIT;
        let found = || {
            let lines = self.lines().into_iter();
            lines.filter(|line| line.starts_with(start)).nth(count - 1)
        };
        while found().is_none() {
            assert!(Instant::now() < until, "{start}: {:?}", self.lines());
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        found().expect("was said")
    }

    async fn first(&self, start: &str) -> String {
        self.nth(1, start).await
    }

    /// Has a relay answer the pairing that has begun, and gives the code printed then.
    async fn code(&self, host: &Host) -> String {
        self.first(BEGUN).await;
        host.core.phone_pairing_stands(&relay()).expect("says");
        self.first("SWARMED1-").await
    }

    /// Has a phone scan the code, and waits until the user is asked about it. Gives its number.
    async fn asked(&self, host: &Host, code: &str) -> String {
        assert_eq!(host.claim(code, &PHONE), PairingWord::CallAgain);
        let number = host.number(&PHONE);
        self.first(&format!("Is {number} on your phone?")).await;
        number
    }
}

/// Runs the command in `terminal` until `stop`.
async fn command(host: &Host, terminal: File, told: &Told, stop: oneshot::Receiver<()>) -> String {
    let terminal = Terminal {
        input: terminal,
        screen: Screen {
            size: || Some((80, 60)),
            coloured: false,
        },
        look_every: Duration::from_millis(20),
    };
    let stop = async { drop(stop.await) };
    match pair(&host.core, terminal, stop, |line| told.tell(line)).await {
        Ok(()) => "paired".to_string(),
        Err(why) => why.to_string(),
    }
}

#[tokio::test]
async fn a_yes_under_the_question_pairs_the_phone() {
    let (host, told) = (host(), Told::default());
    let (mut keyboard, terminal) = keyboard();
    let (_stop, stopped) = oneshot::channel();
    let phone = async {
        let code = told.code(&host).await;
        let number = told.asked(&host, &code).await;
        assert_eq!(host.devices(), []);
        keyboard.types("yes\n");
        (code, number)
    };
    let (ended, (code, number)) = tokio::join!(command(&host, terminal, &told, stopped), phone);
    assert_eq!(ended, "paired");
    let devices = host.devices();
    let [device] = devices.as_slice() else {
        panic!("not one: {devices:?}");
    };
    assert_eq!(
        (device.name.as_str(), device.kind),
        ("Pixel 9", DeviceKind::PhoneApp)
    );

    let lines = told.lines();
    assert_eq!(lines[..3], [NOT_RELEASED, SWITCHED_ON, BEGUN]);
    assert!(host.core.settings().expect("reads").remote_phone);
    assert_eq!(lines.iter().filter(|line| **line == code).count(), 1);
    let question = format!("A phone asks to be paired. Its number is {number}.");
    assert!(lines.contains(&question), "{lines:?}");
    assert_eq!(lines.last(), Some(&paired(device)));
}

#[tokio::test]
async fn a_yes_typed_early_is_none_and_enter_alone_is_a_no() {
    let (host, told) = (host(), Told::default());
    let (mut keyboard, terminal) = keyboard();
    let (_stop, stopped) = oneshot::channel();
    // While the code waits, and half a line right before the question.
    keyboard.has_typed("yes\n");
    let phone = async {
        let code = told.code(&host).await;
        keyboard.has_typed("y\ny");
        told.asked(&host, &code).await;
        // It is heard from a moment after the last line of the question on.
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(host.devices(), []);
        keyboard.types("\n");
        code
    };
    let (ended, code) = tokio::join!(command(&host, terminal, &told, stopped), phone);
    assert!(
        ended.starts_with("no phone was paired: you said no"),
        "{ended}"
    );
    assert_eq!(host.devices(), []);
    assert_eq!(host.claim(&code, &PHONE), PairingWord::Refused);
}

#[tokio::test]
async fn the_end_of_input_is_no_yes() {
    let (host, told) = (host(), Told::default());
    let (mut keyboard, terminal) = keyboard();
    let (_stop, stopped) = oneshot::channel();
    let phone = async {
        let code = told.code(&host).await;
        told.asked(&host, &code).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        keyboard.types("\u{4}");
    };
    let (ended, ()) = tokio::join!(command(&host, terminal, &told, stopped), phone);
    assert!(
        ended.starts_with("no phone was paired: you said no"),
        "{ended}"
    );
    assert_eq!(host.devices(), []);
}

#[tokio::test]
async fn a_question_whose_time_is_over_ends_by_itself() {
    let host = host_with(PhonePairingTimes {
        answer: 1,
        ..PhonePairingTimes::default()
    });
    let told = Told::default();
    let (_keyboard, terminal) = keyboard();
    let (_stop, stopped) = oneshot::channel();
    let phone = async {
        let code = told.code(&host).await;
        host.claim(&code, &PHONE);
    };
    let (ended, ()) = tokio::join!(command(&host, terminal, &told, stopped), phone);
    let why = "no phone was paired: a phone scanned the code, and nobody said yes in time.";
    assert!(ended.starts_with(why), "{ended}");
}

#[tokio::test]
async fn a_newer_pairing_ends_the_question() {
    let (host, told) = (host(), Told::default());
    let (_keyboard, terminal) = keyboard();
    let (_stop, stopped) = oneshot::channel();
    let phone = async {
        let code = told.code(&host).await;
        told.asked(&host, &code).await;
        host.core.phone_pairing_start().expect("starts").id
    };
    let (ended, newer) = tokio::join!(command(&host, terminal, &told, stopped), phone);
    assert!(ended.contains("another pairing was started"), "{ended}");
    // Which is not ended with it.
    let stage = host.core.phone_pairing_look(newer).expect("looks");
    assert_eq!(stage, Stage::Unheard);
}

#[tokio::test]
async fn a_yes_while_phones_are_not_answered_counts_for_nothing_and_one_asked_again_does() {
    let (host, told) = (host(), Told::default());
    let (mut keyboard, terminal) = keyboard();
    let (_stop, stopped) = oneshot::channel();
    let phone = async {
        let code = told.code(&host).await;
        let number = told.asked(&host, &code).await;
        host.set(|settings| settings.remote_phone = false);
        told.first(QUESTION_GONE).await;
        keyboard.has_typed("yes\n");
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(host.devices(), []);
        host.set(|settings| settings.remote_phone = true);
        told.nth(2, &format!("Is {number} on your phone?")).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(host.devices(), []);
        keyboard.types("y\n");
    };
    let (ended, ()) = tokio::join!(command(&host, terminal, &told, stopped), phone);
    assert_eq!(ended, "paired");
}

/// The moment before the command has noticed: a question is still on the screen.
#[test]
fn a_yes_right_after_phones_are_not_answered_any_more_pairs_nobody_until_it_is_given_again() {
    type Switch = fn(&mut Settings) -> &mut bool;
    let switches: [Switch; 2] = [
        |settings| &mut settings.remote_phone,
        |settings| &mut settings.remote_access,
    ];
    for switch in switches {
        let host = host();
        host.set(|settings| settings.remote_phone = true);
        let pairing = host.core.phone_pairing_start().expect("starts");
        let (id, code) = (pairing.id, pairing.code.clone());
        let look = || host.core.phone_pairing_look(id).expect("looks");
        host.core.phone_pairing_stands(&relay()).expect("says");
        let mut dialogue = Dialogue::of(pairing, dialogue().screen);
        dialogue.says(look(), NOW);
        assert_eq!(host.claim(&code, &PHONE), PairingWord::CallAgain);
        host.number(&PHONE);
        assert_eq!(dialogue.at(look(), NOW).next, Next::Hear);

        host.set(|settings| *switch(settings) = false);
        let answer = answered(&host.core, &mut dialogue, true).expect("answers");
        assert_eq!((answer, host.devices()), (None, Vec::new()));
        assert_eq!(dialogue.says(look(), NOW)[1..], [YES_WAITS]);

        host.set(|settings| *switch(settings) = true);
        assert_eq!(dialogue.at(look(), NOW).next, Next::Hear);
        let answer = answered(&host.core, &mut dialogue, true).expect("answers");
        assert_eq!(Vec::from_iter(answer), host.devices());
        assert_eq!(host.devices().len(), 1);
    }
}

#[tokio::test]
async fn a_command_that_was_paused_or_slept_says_so_and_that_a_new_code_is_needed() {
    let host = host_with(PhonePairingTimes {
        lease: 4,
        ..PhonePairingTimes::default()
    });
    let told = Told::default();
    let (_keyboard, terminal) = keyboard();
    let (_stop, stopped) = oneshot::channel();
    let phone = async {
        let code = told.code(&host).await;
        // Nothing here runs meanwhile, the command neither: it has this thread too.
        std::thread::sleep(Duration::from_millis(4100));
        code
    };
    let (ended, code) = tokio::join!(command(&host, terminal, &told, stopped), phone);
    assert!(ended.contains("This Mac probably slept"), "{ended}");
    assert!(ended.ends_with(ANEW), "{ended}");
    assert_eq!(host.claim(&code, &PHONE), PairingWord::Ended);
}

#[tokio::test]
async fn ending_the_command_voids_the_code_and_says_so() {
    let (host, told) = (host(), Told::default());
    let (_keyboard, terminal) = keyboard();
    let (stop, stopped) = oneshot::channel();
    let user = async {
        let code = told.code(&host).await;
        stop.send(()).expect("stops");
        code
    };
    let (ended, code) = tokio::join!(command(&host, terminal, &told, stopped), user);
    assert_eq!(ended, STOPPED);
    assert_eq!(host.claim(&code, &PHONE), PairingWord::Ended);
    assert_eq!(host.devices(), []);
}

#[tokio::test]
async fn ending_the_command_while_it_asks_pairs_nobody() {
    let (host, told) = (host(), Told::default());
    let (mut keyboard, terminal) = keyboard();
    let (stop, stopped) = oneshot::channel();
    let user = async {
        let code = told.code(&host).await;
        told.asked(&host, &code).await;
        // Before an answer typed at the same moment.
        stop.send(()).expect("stops");
        keyboard.types("yes\n");
        code
    };
    let (ended, code) = tokio::join!(command(&host, terminal, &told, stopped), user);
    assert_eq!(ended, STOPPED);
    assert_eq!(host.claim(&code, &PHONE), PairingWord::Ended);
    // The first has used it up, also after the end.
    assert_eq!(host.claim(&code, &OTHER), PairingWord::Used);
    assert_eq!(host.devices(), []);
}

#[tokio::test]
async fn without_a_terminal_to_ask_in_it_is_refused_before_anything_is_changed() {
    let (host, told) = (host(), Told::default());
    let (_stop, stopped) = oneshot::channel();
    let nowhere = File::open("/dev/null").expect("opens");
    assert_eq!(command(&host, nowhere, &told, stopped).await, NO_TERMINAL);
    assert_eq!(told.lines(), Vec::<String>::new());
    assert!(!host.core.settings().expect("reads").remote_phone);
    // A pairing makes the host key first of all.
    assert_eq!(host.core.phone_host_key().expect("reads"), None);
}

#[tokio::test]
async fn remote_access_is_left_as_it_is_and_the_phone_app_is_turned_on_once() {
    let (host, told) = (host(), Told::default());
    host.set(|settings| {
        settings.remote_access = false;
        settings.remote_phone = true;
    });
    let (_keyboard, terminal) = keyboard();
    let (stop, stopped) = oneshot::channel();
    let user = async {
        told.first(REMOTE_ACCESS_OFF).await;
        stop.send(()).expect("stops");
    };
    let (ended, ()) = tokio::join!(command(&host, terminal, &told, stopped), user);
    assert_eq!(ended, STOPPED);
    assert_eq!(told.lines(), [NOT_RELEASED, BEGUN, REMOTE_ACCESS_OFF]);
    assert!(!host.core.settings().expect("reads").remote_access);
}
