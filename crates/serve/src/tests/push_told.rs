//! The loop that sends the pushes (`push/`): from what waits on a host to what a phone reads, with what
//! stands in for Google's push service between the two. What takes minutes is in the core's tests, which
//! give the time in.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rusqlite::params;
use swarmed_core::agent::Auth;
use swarmed_core::{Attached, PhonePush, PhoneWay, SessionStatus};
use swarmed_phone::{PhoneKey, WaitingKind};
use tokio::time::sleep;

use super::phone_world::{Running, World, core_on, run, until};
use super::push_world::{
    Google, Receiver, Says, chat, host_key, listed, registers, stands, telling_with_chats, turn,
    waits,
};
use crate::push::{PushService, follow};

/// Longer than a push needs once another one that was due at the same time has come.
const AS_LONG: Duration = Duration::from_secs(1);

/// A host with a phone that is paired and registered.
struct Told {
    host: World,
    google: Google,
    key: PhoneKey,
    phone: Receiver,
    id: i64,
}

impl Told {
    async fn new() -> Self {
        let told = Self::not_registered().await;
        registers(&told.host.core, &told.key, &told.phone);
        told
    }

    async fn not_registered() -> Self {
        let (host, key) = (telling_with_chats().await, PhoneKey::generate());
        Self {
            id: host.pair(&key),
            host,
            google: Google::new().await,
            key,
            phone: Receiver::new(1),
        }
    }

    /// Runs the loop.
    fn sends(&self) -> Running {
        let core = Arc::downgrade(&self.host.core);
        run(follow(core, self.google.service()))
    }

    /// Whether the list says that notices stand like this for the phone.
    fn stands_at(&self, push: PhonePush) -> bool {
        let devices = self.host.core.paired_devices().expect("lists");
        let mut its_own = devices.iter().filter(|device| device.id == self.id);
        its_own.any(|device| device.push == Some(push))
    }

    /// Takes away whatever keeps the phone from being told.
    fn may_be_told(&self) {
        let core = &self.host.core;
        turn(core, [true; 3]);
        core.phone_app_disconnected(&host_key(core), &self.key.public())
            .expect("notes");
        registers(core, &self.key, &self.phone);
    }
}

#[tokio::test]
async fn a_phone_is_told_in_one_push_what_waits_and_in_the_next_that_it_does_no_more() {
    let told = Told::new().await;
    let asks = waits(&told.host, "asks", "waiting");
    let failed = waits(&told.host, "failed", "errored");
    let finished = waits(&told.host, "finished", "idle");
    let _sends = told.sends();
    let push = told.google.next(0).await;
    assert_eq!(push.header("Urgency"), "high");
    let all = told.phone.waits(&push);
    assert_eq!(
        listed(&all),
        [
            ("asks", WaitingKind::NeedsYou),
            ("failed", WaitingKind::Failed),
            ("finished", WaitingKind::Finished)
        ]
    );

    for goes_on in [asks, failed] {
        stands(&told.host, goes_on, "working");
    }
    let core = &told.host.core;
    core.session_mark_read(finished).expect("is read");
    let push = told.google.next(1).await;
    assert_eq!(push.header("Urgency"), "normal");
    let nothing = told.phone.waits(&push);
    assert_eq!((nothing.waits.len(), nothing.more), (0, 0));
    assert!(nothing.number > all.number);
}

#[tokio::test]
async fn a_list_that_is_too_long_for_a_push_says_how_many_more_wait() {
    const ALL: usize = 40;
    let told = Told::new().await;
    for nth in 0..ALL {
        waits(
            &told.host,
            &format!("{nth}: {}", "again ".repeat(15)),
            "waiting",
        );
    }
    let _sends = told.sends();
    let some = told.phone.waits(&told.google.next(0).await);
    let named = some.waits.len();
    assert!((1..ALL).contains(&named), "{named}");
    assert_eq!(named + some.more, ALL);
}

/// All that goes to `log`, whoever says it.
struct Logged(Mutex<Vec<String>>);

static LOGGED: Logged = Logged(Mutex::new(Vec::new()));

impl log::Log for Logged {
    fn enabled(&self, _metadata: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        let mut logged = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        logged.push(format!("{} {}", record.target(), record.args()));
    }

    fn flush(&self) {}
}

/// Waits until chat `id` stands at `status`.
async fn until_at(told: &Told, id: i64, status: SessionStatus) {
    let session = || told.host.core.session(id).expect("reads");
    until("the agent", || (session().status == status).then_some(())).await;
}

#[tokio::test]
async fn nothing_that_is_said_in_a_session_is_in_a_push_or_logged() {
    /// In all that is said, and in no title.
    const MARK: &str = "xyzzy";
    log::set_logger(&LOGGED).expect("is the only one here");
    log::set_max_level(log::LevelFilter::Trace);
    let told = Told::new().await;
    for (title, says, comes_to) in [
        ("runs", format!("run: {MARK} --all"), SessionStatus::Waiting),
        (
            "calls",
            format!("call: {MARK}_tool"),
            SessionStatus::Waiting,
        ),
        ("asks", format!("asks: {MARK}?"), SessionStatus::Waiting),
        ("answers", format!("a word, {MARK}"), SessionStatus::Idle),
        ("fails", "crash".to_owned(), SessionStatus::Errored),
    ] {
        let id = chat(&told.host.core, title);
        let sent =
            told.host
                .core
                .session_message(id, &says, &Attached::default(), Auth::Subscription);
        sent.expect("sends");
        until_at(&told, id, comes_to).await;
    }
    let _sends = told.sends();
    let push = told.google.next(0).await;
    assert_eq!(told.phone.waits(&push).waits.len(), 5);
    let said = String::from_utf8(told.phone.opens(&push.body)).expect("is text");
    let beside = format!("{} {:?}", push.asked, push.headers);
    // The tool that is asked for, and what the agent that failed said of it.
    for word in [MARK, "Bash", "--all", "a word", "overloaded", "tool"] {
        assert!(!said.contains(word), "{word}: {said}");
        assert!(!beside.contains(word), "{word}: {beside}");
    }
    let logged = LOGGED.0.lock().unwrap_or_else(PoisonError::into_inner);
    assert!(logged.is_empty(), "{logged:?}");
}

/// Side by side, since each has to wait for as long as a push would take.
#[tokio::test]
async fn nothing_is_sent_while_none_may_be_and_what_still_waits_is_once_one_may() {
    let sent = Told::new().await;
    let off = [
        ("remote access is off", [false, true, true]),
        ("the phone app is off", [true, false, true]),
        ("notices are off", [true, true, false]),
    ];
    let mut without = Vec::new();
    for (why, on) in off {
        let told = Told::new().await;
        turn(&told.host.core, on);
        without.push((why, told));
    }
    let connected = Told::new().await;
    let under = host_key(&connected.host.core);
    let key = connected.key.public();
    let core = &connected.host.core;
    core.phone_app_connected(&under, &key, PhoneWay::Relay)
        .expect("notes");
    let not_registered = Told::not_registered().await;
    let revoked = Told::new().await;
    let core = &revoked.host.core;
    core.pairing_revoke(revoked.id).expect("revokes");
    without.extend([
        ("the phone is connected", connected),
        ("no phone is registered", not_registered),
        ("the phone was revoked", revoked),
    ]);

    for told in without.iter().map(|(_, told)| told).chain([&sent]) {
        waits(&told.host, "asks", "waiting");
    }
    let mut sends: Vec<Running> = without.iter().map(|(_, told)| told.sends()).collect();
    // The one that keeps house does not send here, so that only the second could.
    let beside = Told::new().await;
    waits(&beside.host, "asks", "waiting");
    let second = Arc::new(core_on(&beside.host.paths));
    second.arrive().expect("arrives");
    assert!(!second.house_here());
    let service = beside.google.service();
    sends.push(run(follow(Arc::downgrade(&second), service)));
    sends.push(sent.sends());

    sent.google.next(0).await;
    sleep(AS_LONG).await;
    for (why, told) in &without {
        told.google.is_left_alone(why);
    }
    beside.google.is_left_alone("another Swarmed keeps house");

    // It was not for nothing that they waited, but for the one that is not paired any more.
    without.retain(|(why, _)| *why != "the phone was revoked");
    for (_, told) in &without {
        told.may_be_told();
    }
    for (why, told) in &without {
        let waits = told.phone.waits(&told.google.next(0).await);
        assert_eq!(listed(&waits), [("asks", WaitingKind::NeedsYou)], "{why}");
        assert!(!waits.waits[0].quiet, "{why}");
    }
}

/// The database is a file, and somebody may have written into it.
#[tokio::test]
async fn an_address_of_another_host_in_the_database_is_never_called_on() {
    let told = Told::not_registered().await;
    let store = rusqlite::Connection::open(told.host.paths.db_file()).expect("opens");
    let sql = "UPDATE phone_apps SET push_address = ?2 WHERE id = ?1";
    let another = told.google.address;
    for (number, address) in (2_u8..).zip([
        format!("https://{another}/wp/a"),
        format!("http://{another}/wp/a"),
        format!("https://fcm.googleapis.com:{}/wp/a", another.port()),
        "http://fcm.googleapis.com/wp/a".to_owned(),
        "https://push.test/wp/a".to_owned(),
        "https://fcm.googleapis.com@push.test/wp/a".to_owned(),
        "https://user@fcm.googleapis.com/wp/a".to_owned(),
        "https://fcm.googleapis.com.push.test/wp/a".to_owned(),
        "https://FCM.googleapis.com/wp/a".to_owned(),
        "no address".to_owned(),
    ]) {
        let key = PhoneKey::generate();
        let id = told.host.pair(&key);
        registers(&told.host.core, &key, &Receiver::new(number));
        let changed = store.execute(sql, params![id, address]).expect("writes");
        assert_eq!(changed, 1);
    }
    waits(&told.host, "asks", "waiting");
    let _sends = told.sends();
    until("each of them to be taken out", || {
        let mut devices = told.host.core.paired_devices().expect("lists").into_iter();
        devices
            .all(|device| device.id == told.id || device.push == Some(PhonePush::Lost))
            .then_some(())
    })
    .await;
    told.google.is_left_alone("no address was Google's");
}

/// Side by side, since each is tried again only after ten seconds.
#[tokio::test]
async fn a_push_that_was_not_taken_is_tried_again_and_the_phone_stays_registered() {
    let after = |status, seconds: u64| Says::With(status, "retry-after", seconds.to_string());
    let mut cases = Vec::new();
    for (says, least) in [
        (Says::HangsUp, 10),
        (Says::Status(403), 10),
        (after(500, 12), 12),
    ] {
        let told = Told::new().await;
        waits(&told.host, "asks", "waiting");
        told.google.says([says.clone(), Says::Status(201)]);
        let sends = told.sends();
        cases.push((says, Duration::from_secs(least), told, sends));
    }
    for (says, least, told, _sends) in cases {
        let first = told.google.next(0).await;
        let second = told.google.next(1).await;
        let apart = second.at.duration_since(first.at);
        assert!(apart >= least, "{says:?}: after {apart:?}");
        assert!(told.stands_at(PhonePush::On), "{says:?}");
        let [first, second] = [first, second].map(|came| told.phone.waits(&came));
        assert_eq!(first.waits, second.waits, "{says:?}");
        assert!(second.number > first.number, "{says:?}");
    }
}

#[tokio::test]
async fn an_address_that_is_gone_is_called_on_no_more_until_the_phone_registers_again() {
    let told = Told::new().await;
    let one = waits(&told.host, "first", "waiting");
    told.google.says([Says::Status(410)]);
    let _sends = told.sends();
    told.google.next(0).await;
    until("the address to be lost", || {
        told.stands_at(PhonePush::Lost).then_some(())
    })
    .await;
    stands(&told.host, one, "errored");
    sleep(AS_LONG).await;
    assert_eq!(told.google.came().len(), 1);

    registers(&told.host.core, &told.key, &told.phone);
    assert!(told.stands_at(PhonePush::On));
    let waits = told.phone.waits(&told.google.next(1).await);
    assert_eq!(listed(&waits), [("first", WaitingKind::Failed)]);
}

#[tokio::test]
async fn each_push_waits_for_its_own_answer_alone_and_ends_as_swarmed_leaves() {
    let told = Told::new().await;
    let (another, its_own) = (PhoneKey::generate(), Receiver::new(2));
    told.host.pair(&another);
    registers(&told.host.core, &another, &its_own);
    waits(&told.host, "asks", "waiting");
    told.google.says([Says::Waits, Says::Waits]);
    let sends = told.sends();
    for phone in [&told.phone, &its_own] {
        let push = told.google.next_for(phone, 0).await;
        assert_eq!(phone.waits(&push).waits.len(), 1);
    }
    assert!(!sends.has_ended());
    told.host.core.leave().await;
    until("the loop to end", || sends.has_ended().then_some(())).await;
}

#[tokio::test]
async fn it_holds_no_core_while_it_waits() {
    let told = Told::new().await;
    let sends = run(follow(
        Arc::downgrade(&told.host.core),
        PushService::default(),
    ));
    sleep(Duration::from_millis(500)).await;
    assert!(!sends.has_ended());
    drop(told);
    until("the loop to end", || sends.has_ended().then_some(())).await;
}

#[tokio::test]
async fn it_goes_on_after_the_store_could_not_be_read() {
    let told = Told::new().await;
    waits(&told.host, "asks", "waiting");
    told.host.store_readable(false);
    let _sends = told.sends();
    sleep(AS_LONG).await;
    told.host.store_readable(true);
    assert_eq!(told.phone.waits(&told.google.next(0).await).waits.len(), 1);
}
