//! What a phone is told while its app is closed or locked (`phone_push.rs`): what waits and which of
//! it, when, where it goes and what becomes of it. Nothing is sent: a push is taken from the core as
//! `swarmed-serve` takes it, decrypted as the phone does (`phone.rs`), and answered by the test. The
//! time is given in, so that no test waits, and so is whether somebody uses the Mac (`mac.rs`).

mod cleared;
mod held;
mod last;
mod mac;
mod phone;
mod registering;
mod said;

use std::sync::Arc;
use std::time::Duration;

use rusqlite::params;
use swarmed_core::agent::{AgentBackend, FakeBackend};
use swarmed_core::{
    CHATS, Core, Error, NewTaskOptions, NoticeKind, NotifyLevel, PhoneHostKey, PhonePush,
    PhonePushAnswer, PhonePushMessage, PhonePushTime, PhoneWay, Session, SessionOptions, Settings,
    hooks,
};
use swarmed_protocol::{Push, PushKey, PushTried, Waiting, WaitingKind, Waits};

use self::mac::Mac;
use self::phone::{PIXEL, Phone, TABLET};
use crate::common::{Fixture, fixture};

/// How long what waits has to before a phone is told, in seconds.
const SETTLES: u64 = 5;

const TAKEN: PhonePushAnswer = answer(201);
const GONE: PhonePushAnswer = answer(410);

const fn answer(status: u16) -> PhonePushAnswer {
    PhonePushAnswer::Status {
        status,
        retry_after: None,
    }
}

/// A core on the data of `fx` with its sessions on this agent, which asks the Mac that stands in.
fn core_on(fx: &Fixture, agent: Arc<dyn AgentBackend>) -> Core {
    let mut core = Core::with_backend(fx.paths.clone(), agent).expect("opens");
    Mac::of(fx).asked_by(&mut core);
    core
}

/// Another core on the data of `fx`: a second Swarmed.
fn beside(fx: &Fixture) -> Core {
    core_on(fx, Arc::new(FakeBackend::default()))
}

fn db(fx: &Fixture) -> rusqlite::Connection {
    rusqlite::Connection::open(fx.paths.db_file()).expect("opens")
}

fn set(core: &Core, change: impl FnOnce(&mut Settings)) {
    let mut settings = core.settings().expect("reads");
    change(&mut settings);
    core.set_settings(&settings).expect("saves");
}

/// Turns each of the three settings that notices on a phone need on or off.
fn turn(core: &Core, [access, phone, push]: [bool; 3]) {
    set(core, |settings| {
        settings.remote_access = access;
        settings.remote_phone = phone;
        settings.remote_push = push;
    });
}

fn turn_on(core: &Core) {
    turn(core, [true; 3]);
}

fn host(core: &Core) -> PhoneHostKey {
    core.phone_host_key_or_new().expect("has one")
}

/// Pairs `phone` and registers it, as its app does, with these kinds off.
fn registered(core: &Core, phone: Phone, off: &[WaitingKind]) -> i64 {
    let id = core.phone_app_add("Phone", &phone.0).expect("pairs").id;
    let under = host(core);
    let standing = core.phone_push_standing(&under, &phone.0).expect("tells");
    assert!(standing.on);
    let signer = standing.key.expect("is on");
    core.phone_push_register(&under, &phone.0, &phone.registration(&signer, off))
        .expect("registers");
    id
}

/// The key that `core` signs its pushes with, as it tells a phone.
fn signer(core: &Core) -> PushKey {
    let standing = core.phone_push_standing(&host(core), &PIXEL.0);
    standing.expect("tells").key.expect("is on")
}

/// A core that keeps house on `fx`, with a repository `demo`, its task `one`, notices on, and
/// [`PIXEL`] registered.
async fn sending(fx: &Fixture) -> Core {
    sending_on(fx, Arc::new(FakeBackend::default())).await
}

/// The same, with its sessions on this agent.
async fn sending_on(fx: &Fixture, agent: Arc<dyn AgentBackend>) -> Core {
    let core = core_on(fx, agent);
    with_a_task(&core, fx).await;
    core.arrive().expect("arrives");
    turn_on(&core);
    registered(&core, PIXEL, &[]);
    core
}

/// Gives `core` the repository `demo` with its task `one`.
async fn with_a_task(core: &Core, fx: &Fixture) {
    core.project_add(&fx.repo, None).await.expect("adds");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
}

/// A session called `title` in task `one`.
fn session(core: &Core, title: &str) -> Session {
    let options = SessionOptions {
        title: Some(title.to_string()),
        ..SessionOptions::default()
    };
    core.session_new("demo", "one", &options).expect("creates")
}

/// Has session `id` stand at `status` since `at`, with an answer nobody has read if `unread`.
fn stands(fx: &Fixture, id: i64, status: &str, unread: bool, at: i64) {
    let sql = "UPDATE sessions SET status = ?2, unread = ?3, status_since = ?4, \
               status_changed_at = ?4 WHERE id = ?1";
    db(fx)
        .execute(sql, params![id, status, unread, at])
        .expect("writes");
}

/// The next push at `now`, if one is due.
fn next(core: &Core, now: PhonePushTime) -> Option<PhonePushMessage> {
    core.phone_push_next(now).expect("looks").message
}

fn seconds(now: PhonePushTime, seconds: u64) -> PhonePushTime {
    now.after(Duration::from_secs(seconds))
}

/// The push that is due once what waits from `now` on has done so for long enough, and when.
#[track_caller]
fn told(core: &Core, now: PhonePushTime) -> (PhonePushMessage, PhonePushTime) {
    assert!(next(core, now).is_none(), "nothing is told at once");
    let now = seconds(now, SETTLES);
    (next(core, now).expect("a push is due"), now)
}

/// Holds that nothing is told, however long that is asked.
#[track_caller]
fn nothing(core: &Core, now: PhonePushTime) {
    for second in [0, SETTLES, 2 * SETTLES, 3600] {
        let next = core.phone_push_next(seconds(now, second)).expect("looks");
        assert!(next.message.is_none(), "after {second} seconds");
    }
}

fn header<'a>(message: &'a PhonePushMessage, name: &str) -> &'a str {
    let found = message.headers().find(|(called, _)| *called == name);
    found.expect("has it").1
}

/// All that `message` says waits.
fn waits(phone: Phone, message: &PhonePushMessage) -> Waits {
    match phone.reads(message) {
        Push::Waits(waits) => waits,
        other => panic!("{other:?}"),
    }
}

/// The titles and kinds of what `message` says waits.
fn listed(message: &PhonePushMessage) -> Vec<(String, WaitingKind)> {
    let waits = waits(PIXEL, message);
    assert_eq!(waits.more, 0);
    let named = |one: Waiting| (one.title, one.kind);
    waits.waits.into_iter().map(named).collect()
}

/// Has the push service take `message`, and nothing more to be told.
#[track_caller]
fn taken(core: &Core, message: PhonePushMessage, now: PhonePushTime) {
    let came = core.phone_push_came(message, TAKEN, now).expect("hears");
    assert_eq!(came, PushTried::Sent);
    nothing(core, now);
}

/// How notices stand for each phone on the list.
fn pushes(core: &Core) -> Vec<Option<PhonePush>> {
    let devices = core.paired_devices().expect("lists");
    devices.iter().map(|device| device.push).collect()
}

#[tokio::test]
async fn a_phone_is_told_what_waits_once_it_has_for_five_seconds() {
    let fx = fixture();
    let core = sending(&fx).await;
    let now = PhonePushTime::now();
    nothing(&core, now);
    let asks = session(&core, "Fix the login");
    stands(&fx, asks.id, "waiting", false, 1_800_000_000);

    let first = core.phone_push_next(now).expect("looks");
    assert!(first.message.is_none());
    assert!(first.ask_again.is_some(), "it says when");
    assert!(next(&core, seconds(now, 4)).is_none());
    let now = seconds(now, 5);
    let message = next(&core, now).expect("a push is due");
    // One at a time: nothing more until it is known what became of this one.
    assert!(next(&core, now).is_none());

    assert_eq!(format!("{message:?}"), "PhonePushMessage(..)");
    assert_eq!(message.address().as_str(), PIXEL.address());
    let headers: Vec<&str> = message.headers().map(|(name, _)| name).collect();
    assert_eq!(
        headers,
        [
            "TTL",
            "Urgency",
            "Content-Encoding",
            "Content-Type",
            "Authorization"
        ]
    );
    assert_eq!(header(&message, "TTL"), "86400");
    assert_eq!(header(&message, "Urgency"), "high");
    assert_eq!(header(&message, "Content-Encoding"), "aes128gcm");
    let signed = header(&message, "Authorization");
    let key = core.phone_push_standing(&host(&core), &PIXEL.0);
    let key = key.expect("tells").key.expect("is on").written();
    assert!(signed.starts_with("vapid t="), "how it is signed");
    assert!(
        signed.ends_with(&format!(", k={key}")),
        "by the key it told"
    );

    let waits = waits(PIXEL, &message);
    assert_eq!(
        waits.waits,
        [Waiting {
            session: asks.id,
            title: "Fix the login".to_string(),
            repository: Some("demo".to_string()),
            task: "one".to_string(),
            kind: WaitingKind::NeedsYou,
            since: 1_800_000_000,
            quiet: false,
        }]
    );
    taken(&core, message, now);
}

#[tokio::test]
async fn what_waits_no_more_is_taken_away_and_one_answered_in_time_was_never_told() {
    let fx = fixture();
    let core = sending(&fx).await;
    let now = PhonePushTime::now();
    let (first, second) = (session(&core, "first"), session(&core, "second"));
    stands(&fx, first.id, "waiting", false, 100);
    assert!(next(&core, now).is_none());
    stands(&fx, first.id, "working", false, 101);
    nothing(&core, seconds(now, 4));

    // Two that come one after the other make one push.
    stands(&fx, first.id, "waiting", false, 200);
    assert!(next(&core, now).is_none());
    stands(&fx, second.id, "waiting", false, 202);
    let now = seconds(now, SETTLES);
    let message = next(&core, now).expect("a push is due");
    let titles = |message| listed(message).into_iter().map(|(title, _)| title);
    assert_eq!(titles(&message).collect::<Vec<_>>(), ["second", "first"]);
    let before = waits(PIXEL, &message).number;
    taken(&core, message, now);

    for (left, id) in [(1, first.id), (0, second.id)] {
        stands(&fx, id, "working", false, 300);
        let (message, now) = told(&core, now);
        let waits = waits(PIXEL, &message);
        assert_eq!((waits.waits.len(), waits.more), (left, 0));
        assert!(waits.number > before);
        assert_eq!(
            header(&message, "Urgency"),
            "normal",
            "nothing in it is new"
        );
        taken(&core, message, now);
    }
}

#[tokio::test]
async fn it_is_told_by_kind_and_then_the_newest_first_and_wakes_the_phone_for_two_kinds() {
    let fx = fixture();
    let core = sending(&fx).await;
    let now = PhonePushTime::now();
    core.task_new(CHATS, "ideas", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("creates");
    let answered = session(&core, "answered");
    stands(&fx, answered.id, "idle", true, 500);
    let (message, now) = told(&core, now);
    assert_eq!(
        listed(&message),
        [("answered".to_string(), WaitingKind::Finished)]
    );
    assert_eq!(header(&message, "Urgency"), "normal");
    taken(&core, message, now);

    let failed = session(&core, "failed");
    stands(&fx, failed.id, "errored", true, 100);
    let (message, now) = told(&core, now);
    assert_eq!(header(&message, "Urgency"), "high");
    taken(&core, message, now);

    let (earlier, later) = (session(&core, "earlier"), session(&core, "later"));
    stands(&fx, earlier.id, "waiting", false, 200);
    stands(&fx, later.id, "waiting", true, 300);
    let chat = core.session_new(CHATS, "ideas", &SessionOptions::default());
    let chat = chat.expect("creates").id;
    stands(&fx, chat, "waiting", false, 250);
    let (message, _) = told(&core, now);
    let all = listed(&message);
    let kinds: Vec<(&str, WaitingKind)> = all
        .iter()
        .map(|(title, kind)| (title.as_str(), *kind))
        .collect();
    assert_eq!(
        kinds,
        [
            ("later", WaitingKind::NeedsYou),
            ("", WaitingKind::NeedsYou),
            ("earlier", WaitingKind::NeedsYou),
            ("failed", WaitingKind::Failed),
            ("answered", WaitingKind::Finished),
        ]
    );
    // A chat has a name and no repository.
    let chat = &waits(PIXEL, &message).waits[1];
    assert_eq!(
        (chat.repository.as_deref(), chat.task.as_str()),
        (None, "ideas")
    );
}

/// All that keeps a notice of `kind` from making a sound, each alone.
fn silences(kind: NoticeKind) -> [Settings; 3] {
    let level = |level| Settings {
        notify: [(kind.key().to_string(), level)].into(),
        ..Settings::default()
    };
    let off = Settings {
        notifications: false,
        ..Settings::default()
    };
    [level(NotifyLevel::Off), level(NotifyLevel::Quiet), off]
}

/// Holds that a session at `status` is told unless its `kind` of notice makes no sound.
async fn told_with_a_sound_alone(status: &str, kind: NoticeKind) {
    let fx = fixture();
    let core = sending(&fx).await;
    let now = PhonePushTime::now();
    let one = session(&core, "one");
    stands(&fx, one.id, status, true, 100);
    for silence in silences(kind) {
        core.set_settings(&silence).expect("saves");
        turn_on(&core);
        nothing(&core, now);
    }
    core.set_settings(&Settings::default()).expect("saves");
    turn_on(&core);
    core.project_mute("demo", true).expect("mutes");
    nothing(&core, now);
    core.project_mute("demo", false).expect("mutes no more");
    assert_eq!(listed(&told(&core, now).0).len(), 1, "{status}");
}

#[tokio::test]
async fn what_makes_no_sound_on_the_mac_is_not_told() {
    told_with_a_sound_alone("waiting", NoticeKind::NeedsYou).await;
    told_with_a_sound_alone("errored", NoticeKind::Failed).await;
    told_with_a_sound_alone("idle", NoticeKind::Finished).await;
}

#[tokio::test]
async fn a_snoozed_one_an_architects_and_a_workers_answer_are_not_told() {
    let fx = fixture();
    let core = sending(&fx).await;
    let now = PhonePushTime::now();
    let (lead, worker) = (session(&core, "lead"), session(&core, "worker"));
    core.session_set_parent(worker.id, Some(lead.id))
        .expect("works for it");
    let db = db(&fx);
    let write = |sql: &str| db.execute(sql, [worker.id]).expect("writes");

    // Finished, it reports to the session that started it. Asking, it asks the user.
    write("UPDATE sessions SET spawned = 1 WHERE id = ?1");
    stands(&fx, worker.id, "idle", true, 100);
    nothing(&core, now);
    stands(&fx, worker.id, "waiting", false, 100);
    // Unless an architect has what it asks.
    write("UPDATE sessions SET waits_on = 1 WHERE id = ?1");
    nothing(&core, now);
    write("UPDATE sessions SET waits_on = NULL WHERE id = ?1");
    let until = now_in_seconds() + 60;
    core.session_snooze(worker.id, Some(until))
        .expect("snoozes");
    let next_one = core.phone_push_next(now).expect("looks");
    assert!(next_one.message.is_none());
    assert!(next_one.ask_again.is_some(), "it is told once it wakes");
    assert!(next(&core, seconds(now, 30)).is_none());

    let (message, now) = told(&core, seconds(now, 61));
    assert_eq!(
        listed(&message),
        [("worker".to_string(), WaitingKind::NeedsYou)]
    );
    taken(&core, message, now);
}

fn now_in_seconds() -> i64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    i64::try_from(since.expect("after 1970").as_secs()).expect("fits")
}

#[tokio::test]
async fn each_phone_is_told_without_the_kinds_that_are_off_on_it() {
    let fx = fixture();
    let core = sending(&fx).await;
    registered(&core, TABLET, &[WaitingKind::Failed, WaitingKind::Finished]);
    let now = PhonePushTime::now();
    let (asks, failed) = (session(&core, "asks"), session(&core, "failed"));
    stands(&fx, asks.id, "waiting", false, 100);
    stands(&fx, failed.id, "errored", true, 100);
    assert!(next(&core, now).is_none());
    let now = seconds(now, SETTLES);
    let messages = [next(&core, now), next(&core, now)].map(|one| one.expect("one for each"));
    assert!(next(&core, now).is_none());
    let [pixel, tablet] = &messages;
    assert_eq!(waits(PIXEL, pixel).waits.len(), 2);
    let only = waits(TABLET, tablet).waits;
    assert_eq!((only.len(), only[0].session), (1, asks.id));

    // Turned off on the phone, what it shows of that kind is taken away.
    for message in messages {
        core.phone_push_came(message, TAKEN, now).expect("hears");
    }
    let off = PIXEL.registration(&signer(&core), &[WaitingKind::NeedsYou]);
    core.phone_push_register(&host(&core), &PIXEL.0, &off)
        .expect("registers");
    let (message, _) = told(&core, now);
    assert_eq!(
        listed(&message),
        [("failed".to_string(), WaitingKind::Failed)]
    );
}

#[tokio::test]
async fn a_connected_phone_is_told_nothing_and_what_still_waits_once_it_has_gone() {
    let fx = fixture();
    let core = sending(&fx).await;
    let (now, under) = (PhonePushTime::now(), host(&core));
    let one = session(&core, "one");
    core.phone_app_connected(&under, &PIXEL.0, PhoneWay::Relay)
        .expect("notes");
    stands(&fx, one.id, "waiting", false, 100);
    let look = core.phone_push_next(now).expect("looks");
    assert!(look.message.is_none());
    assert!(
        look.ask_again.is_some(),
        "the note of it counts for a while"
    );
    assert!(next(&core, seconds(now, 60)).is_none());

    core.phone_app_disconnected(&under, &PIXEL.0)
        .expect("notes");
    let (message, now) = told(&core, seconds(now, 61));
    let waits = waits(PIXEL, &message);
    assert!(!waits.waits[0].quiet, "nobody looked at the app");
    assert_eq!(header(&message, "Urgency"), "high");
    taken(&core, message, now);
}

#[tokio::test]
async fn what_the_user_has_seen_in_the_app_is_told_without_a_sound_for_as_long_as_it_waits() {
    let fx = fixture();
    let core = sending(&fx).await;
    let (now, under) = (PhonePushTime::now(), host(&core));
    let (seen, new) = (session(&core, "seen"), session(&core, "new"));
    stands(&fx, seen.id, "waiting", false, 100);
    core.phone_app_connected(&under, &PIXEL.0, PhoneWay::Direct)
        .expect("notes");
    core.phone_push_seen(&under, &PIXEL.0, now).expect("hears");
    // Also with a look before the note that it is connected goes.
    assert!(next(&core, now).is_none());
    core.phone_app_disconnected(&under, &PIXEL.0)
        .expect("notes");
    let quiet = |message: &PhonePushMessage| -> Vec<(i64, bool)> {
        let waits = waits(PIXEL, message).waits;
        waits.iter().map(|one| (one.session, one.quiet)).collect()
    };

    let (message, now) = told(&core, now);
    assert_eq!(quiet(&message), [(seen.id, true)]);
    assert_eq!(header(&message, "Urgency"), "normal");
    taken(&core, message, now);

    stands(&fx, new.id, "waiting", false, 200);
    let (message, now) = told(&core, now);
    assert_eq!(quiet(&message), [(new.id, false), (seen.id, true)]);
    assert_eq!(header(&message, "Urgency"), "high");
    taken(&core, message, now);

    // Answered, and asking again: nobody has seen that.
    stands(&fx, seen.id, "waiting", false, 300);
    let (message, _) = told(&core, now);
    assert_eq!(quiet(&message), [(seen.id, false), (new.id, false)]);
    assert_eq!(header(&message, "Urgency"), "high");
}

#[tokio::test]
async fn looking_at_a_session_on_the_mac_makes_no_second_push_and_asking_again_does() {
    let fx = fixture();
    let core = sending(&fx).await;
    let now = PhonePushTime::now();
    for status in ["waiting", "errored"] {
        let one = session(&core, status);
        stands(&fx, one.id, status, true, 100);
        let (message, now) = told(&core, now);
        taken(&core, message, now);
        // It moves since when the session stands as it does, and not since when it waits.
        core.session_mark_read(one.id).expect("marks");
        assert_ne!(core.session(one.id).expect("reads").status_since, Some(100));
        nothing(&core, now);

        stands(&fx, one.id, "working", false, 200);
        stands(&fx, one.id, status, true, 300);
        let (message, now) = told(&core, now);
        assert_eq!(header(&message, "Urgency"), "high", "{status}");
        taken(&core, message, now);
    }
}

#[tokio::test]
async fn nothing_is_told_with_a_setting_off_or_no_phone_registered_and_no_key_is_made() {
    let fx = fixture();
    let core = beside(&fx);
    with_a_task(&core, &fx).await;
    core.arrive().expect("arrives");
    let one = session(&core, "one");
    stands(&fx, one.id, "waiting", false, 100);
    core.phone_app_add("Phone", &PIXEL.0).expect("pairs");
    let (now, under) = (PhonePushTime::now(), host(&core));
    for on in 0..7_u8 {
        turn(&core, [1, 2, 4].map(|setting| on & setting != 0));
        let standing = core.phone_push_standing(&under, &PIXEL.0).expect("tells");
        assert!(!standing.on && standing.key.is_none() && !standing.registered);
        let any = PIXEL.registration(&PushKey::new([4; 65]), &[]);
        let refused = core.phone_push_register(&under, &PIXEL.0, &any);
        assert!(matches!(refused, Err(Error::PhonePushOff)), "{on:03b}");
        assert!(core.phone_push_sample(&under, &PIXEL.0, now).is_err());
        nothing(&core, now);
    }
    turn_on(&core);
    nothing(&core, now);
    assert!(!fx.paths.phone_push_key().exists());

    // With all three on, a registered phone is told, until any of them is off.
    registered(&core, PIXEL, &[]);
    let (message, now) = told(&core, now);
    core.phone_push_came(message, answer(500), now)
        .expect("hears");
    for off in 0..3 {
        turn(&core, [0, 1, 2].map(|setting| setting != off));
        assert!(next(&core, seconds(now, 60)).is_none());
        assert_eq!(pushes(&core), [None], "nothing is said of it meanwhile");
        turn_on(&core);
        // What it registered was kept.
        assert_eq!(pushes(&core), [Some(PhonePush::On)]);
    }
    let (message, _) = told(&core, seconds(now, 60));
    assert_eq!(listed(&message).len(), 1);
}

#[tokio::test]
async fn of_two_swarmeds_the_one_that_keeps_house_tells_and_the_number_goes_on() {
    let fx = fixture();
    let first = sending(&fx).await;
    let second = beside(&fx);
    second.arrive().expect("arrives");
    let now = PhonePushTime::now();
    let one = session(&first, "one");
    // Not one that asks: that is put back to idle by whoever takes the house.
    stands(&fx, one.id, "idle", true, 100);
    nothing(&second, now);
    let under = host(&second);
    assert!(second.phone_push_sample(&under, &PIXEL.0, now).is_err());
    let (message, now) = told(&first, now);
    let number = waits(PIXEL, &message).number;
    taken(&first, message, now);

    drop(first);
    second.arrive().expect("arrives again");
    // What the first told is not told again.
    nothing(&second, now);
    stands(&fx, one.id, "idle", false, 200);
    // Also by a clock that was set back.
    let (message, _) = told(&second, PhonePushTime::now());
    assert!(waits(PIXEL, &message).number > number);
}

#[tokio::test]
async fn a_number_grows_with_the_clock_and_never_falls_back() {
    let fx = fixture();
    let core = sending(&fx).await;
    let now = PhonePushTime::now();
    let one = session(&core, "one");
    stands(&fx, one.id, "waiting", false, 100);
    let (message, now) = told(&core, now);
    let number = waits(PIXEL, &message).number;
    assert!((number / 1000 - now_in_seconds()).abs() < 60, "{number}");
    // Tried again, it is another push.
    core.phone_push_came(message, answer(500), now)
        .expect("hears");
    let ahead = number + 1_000_000_000;
    let sql = "UPDATE phone_apps SET push_number = ?1";
    db(&fx).execute(sql, [ahead]).expect("writes");
    let message = next(&core, seconds(now, 10)).expect("is tried again");
    assert_eq!(waits(PIXEL, &message).number, ahead + 1);
}

#[tokio::test]
async fn a_phone_that_is_revoked_while_a_push_waits_is_told_nothing_of_what_waits() {
    let fx = fixture();
    let core = sending(&fx).await;
    let now = PhonePushTime::now();
    let one = session(&core, "one");
    stands(&fx, one.id, "waiting", false, 100);
    assert!(next(&core, now).is_none());
    let phone = core.paired_devices().expect("lists")[0].id;
    core.pairing_revoke(phone).expect("revokes");
    let message = next(&core, seconds(now, SETTLES)).expect("is told that");
    assert_eq!(PIXEL.reads(&message), Push::NotPaired);
    taken(&core, message, now);
    let kept = "SELECT COUNT(*) FROM phone_apps";
    let kept: i64 = db(&fx)
        .query_row(kept, [], |row| row.get(0))
        .expect("counts");
    assert_eq!(kept, 0, "its address went with it");
}
