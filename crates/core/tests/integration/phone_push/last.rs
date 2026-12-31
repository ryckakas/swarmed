//! The last push to a phone that its user revoked (`phone_push/last.rs`): what it says, who sends it,
//! when it is tried again, and all that ends it. What is kept for it is looked at in the store.

use swarmed_core::agent::AgentEvent;
use swarmed_core::{DEVICES_CHANGED, PhoneCaller};
use swarmed_protocol::{PushAddress, PushRegistration};

use super::*;

const DAY: u64 = 24 * 60 * 60;

/// For how long it is tried, in seconds.
pub(super) const WITHIN: u64 = 7 * DAY;

/// What the store has for the last push to each phone that was revoked. Of one that is not to be told
/// any more there is nothing but its key.
pub(super) fn kept(fx: &Fixture) -> Vec<Vec<Option<String>>> {
    let sql = "SELECT CAST(device_id AS TEXT), push_address, push_key, push_secret, push_signer, \
               app_speaks, CAST(push_until AS TEXT) FROM phone_apps_revoked ORDER BY phone_key";
    let db = db(fx);
    let mut statement = db.prepare(sql).expect("reads");
    let rows = statement
        .query_map([], |row| (0..7).map(|at| row.get(at)).collect())
        .expect("reads");
    rows.collect::<rusqlite::Result<_>>().expect("reads")
}

/// Sees that of `phones` revoked phones there is only the key.
#[track_caller]
pub(super) fn only_keys(fx: &Fixture, phones: usize, why: &str) {
    assert_eq!(kept(fx), vec![vec![None; 7]; phones], "{why}");
}

/// The one phone that is on the list.
pub(super) fn the_phone(core: &Core) -> i64 {
    core.paired_devices().expect("lists")[0].id
}

pub(super) fn revoke(core: &Core, id: i64) {
    core.pairing_revoke(id).expect("revokes");
}

/// A core that keeps house and has just revoked the only phone that there is, which got notices.
pub(super) async fn revoked(fx: &Fixture) -> Core {
    let core = sending(fx).await;
    revoke(&core, the_phone(&core));
    core
}

/// The last push, which is due at `now`.
#[track_caller]
pub(super) fn last(core: &Core, now: PhonePushTime) -> PhonePushMessage {
    let message = next(core, now).expect("the last push is due");
    assert_eq!(PIXEL.reads(&message), Push::NotPaired);
    message
}

fn came(core: &Core, message: PhonePushMessage, answer: PhonePushAnswer, now: PhonePushTime) {
    core.phone_push_came(message, answer, now).expect("hears");
}

#[tokio::test]
async fn the_only_phone_is_told_at_once_that_it_was_revoked_and_only_its_key_stays() {
    let fx = fixture();
    let core = sending(&fx).await;
    let (now, under) = (PhonePushTime::now(), host(&core));
    core.phone_app_said(&under, &PIXEL.0, "0.4.41", &[1])
        .expect("notes");
    let one = session(&core, "one");
    stands(&fx, one.id, "waiting", false, 100);
    revoke(&core, the_phone(&core));
    assert_eq!(core.paired_devices().expect("lists"), []);
    assert!(kept(&fx)[0].iter().all(Option::is_some), "all it takes");

    let message = last(&core, now);
    assert_eq!(
        PIXEL.opened(&message).trim_end(),
        r#"{"push":"not_paired","protocol":1}"#
    );
    assert_eq!(message.address().as_str(), PIXEL.address());
    assert_eq!(header(&message, "TTL"), "2419200", "four weeks");
    assert_eq!(header(&message, "Urgency"), "normal");
    assert!(header(&message, "Authorization").starts_with("vapid t="));
    assert!(next(&core, now).is_none(), "one at a time");
    let came = core.phone_push_came(message, TAKEN, now).expect("hears");
    assert_eq!(came, PushTried::Sent);
    only_keys(&fx, 1, "it was told");
    nothing(&core, now);
    // It is still told from one that nobody knows.
    let caller = core.phone_caller(&under, &PIXEL.0).expect("asks");
    assert_eq!(caller, PhoneCaller::Revoked);
}

#[tokio::test]
async fn whoever_revokes_the_one_that_keeps_house_tells_also_if_it_began_only_later() {
    let fx = fixture();
    let core = sending(&fx).await;
    let phone = the_phone(&core);
    // As `swarmed device revoke` does it, in a process that is gone again.
    let command = beside(&fx);
    revoke(&command, phone);
    nothing(&command, PhonePushTime::now());
    drop(command);
    let message = last(&core, PhonePushTime::now());
    came(&core, message, answer(500), PhonePushTime::now());

    // What the one before could not hand over is for the next, which knows of no failure.
    drop(core);
    let core = beside(&fx);
    nothing(&core, PhonePushTime::now());
    core.arrive().expect("arrives");
    let now = PhonePushTime::now();
    let message = last(&core, now);
    came(&core, message, TAKEN, now);
    only_keys(&fx, 1, "it was told");
}

#[tokio::test]
async fn each_revoked_phone_is_told_and_one_that_stays_hears_what_waits() {
    let fx = fixture();
    let core = sending(&fx).await;
    let now = PhonePushTime::now();
    let (gone, stays) = (Phone([3; 32]), Phone([4; 32]));
    registered(&core, TABLET, &[]);
    let id = registered(&core, gone, &[]);
    registered(&core, stays, &[]);
    revoke(&core, the_phone(&core));
    revoke(&core, id);
    let one = session(&core, "one");
    stands(&fx, one.id, "waiting", false, 100);

    let messages = [next(&core, now), next(&core, now)].map(|one| one.expect("one for each"));
    assert!(next(&core, now).is_none());
    for (phone, message) in [PIXEL, gone].into_iter().zip(&messages) {
        assert_eq!(phone.reads(message), Push::NotPaired);
        assert_eq!(message.address().as_str(), phone.address());
    }
    // Neither answer is waited for by those that are paired, nor does a failure put them off.
    let [first, second] = messages;
    came(&core, first, answer(500), now);
    let later = seconds(now, SETTLES);
    for phone in [TABLET, stays] {
        let message = next(&core, later).expect("is told what waits");
        assert_eq!(waits(phone, &message).waits.len(), 1);
    }
    came(&core, second, TAKEN, later);
    let kept: Vec<bool> = kept(&fx).iter().map(|row| row[1].is_some()).collect();
    assert_eq!(kept, [true, false], "each by itself");
}

/// Has the only phone revoked once `before` was done, and sees that nothing was kept to tell it.
async fn not_told_after(why: &str, before: impl FnOnce(&Fixture, &Core)) {
    let fx = fixture();
    let core = sending(&fx).await;
    let phone = the_phone(&core);
    before(&fx, &core);
    revoke(&core, phone);
    only_keys(&fx, 1, why);
    // Nor is it told once nothing is in the way any more.
    std::fs::write(fx.paths.settings(), "").expect("writes");
    turn_on(&core);
    nothing(&core, PhonePushTime::now());
}

#[tokio::test]
async fn nothing_is_kept_of_a_phone_that_got_no_notices_as_it_was_revoked() {
    for off in 0..3 {
        let switches = [0, 1, 2].map(|setting| setting != off);
        not_told_after("a switch was off", |_, core| turn(core, switches)).await;
    }
    not_told_after("the settings cannot be read", |fx, _| {
        std::fs::write(fx.paths.settings(), [0xff, 0xfe]).expect("writes");
    })
    .await;
    not_told_after("it wanted none", |_, core| {
        core.phone_push_end(&host(core), &PIXEL.0).expect("ends");
    })
    .await;
    not_told_after("its address was gone", |_, core| {
        let sample = core.phone_push_sample(&host(core), &PIXEL.0, PhonePushTime::now());
        came(
            core,
            sample.expect("goes"),
            GONE,
            seconds(PhonePushTime::now(), 1),
        );
    })
    .await;
    not_told_after("its address was for another key", |fx, core| {
        std::fs::remove_file(fx.paths.phone_push_key()).expect("is there");
        signer(core);
    })
    .await;
    not_told_after("there was no key", |fx, _| {
        std::fs::remove_file(fx.paths.phone_push_key()).expect("is there");
    })
    .await;
}

#[tokio::test]
async fn a_phone_that_unpaired_itself_leaves_nothing_and_is_told_nothing() {
    let fx = fixture();
    let core = sending(&fx).await;
    core.phone_app_unpair(&host(&core), &PIXEL.0)
        .expect("unpairs");
    only_keys(&fx, 0, "it knows");
    nothing(&core, PhonePushTime::now());
}

/// The three settings that notices on a phone need, by their names in the file.
pub(super) const SWITCHES: [&str; 3] = ["remote_access", "remote_phone", "remote_push"];

/// Turns one of them off as the user does by hand, or as an older Swarmed does: no core here hears of it.
pub(super) fn off_by_hand(fx: &Fixture, switch: &str) {
    let settings = std::fs::read_to_string(fx.paths.settings()).expect("reads");
    let on = format!("{switch} = true");
    assert!(settings.contains(&on));
    let off = settings.replace(&on, &format!("{switch} = false"));
    std::fs::write(fx.paths.settings(), off).expect("writes");
}

/// Whoever else deletes it is in `cleared.rs`.
#[tokio::test]
async fn a_switch_that_is_turned_off_ends_it_for_good() {
    for switch in SWITCHES {
        let fx = fixture();
        let core = revoked(&fx).await;
        let now = PhonePushTime::now();
        off_by_hand(&fx, switch);
        assert!(kept(&fx)[0][1].is_some());
        // It ends as the house looks.
        assert!(next(&core, now).is_none());
        only_keys(&fx, 1, switch);
        turn_on(&core);
        nothing(&core, now);
    }
    // Without the file every switch is off.
    let fx = fixture();
    let core = revoked(&fx).await;
    std::fs::remove_file(fx.paths.settings()).expect("is there");
    assert!(next(&core, PhonePushTime::now()).is_none());
    only_keys(&fx, 1, "no switch is on");
}

/// They are at their default then, as if they were off, and nobody turned them off.
#[tokio::test]
async fn settings_that_cannot_be_read_send_nothing_and_end_nothing() {
    let fx = fixture();
    let core = revoked(&fx).await;
    let (now, file) = (PhonePushTime::now(), fx.paths.settings());
    let sound = std::fs::read_to_string(&file).expect("reads");
    let on = "remote_push = true";
    assert!(sound.contains(on));
    let before = kept(&fx);
    for broken in [
        b"\xff\xfe".to_vec(),
        format!("{sound}\nremote_push =").into_bytes(),
        sound.replace(on, "remote_push = \"on\"").into_bytes(),
        sound.replace(on, "remote_push = 1").into_bytes(),
    ] {
        std::fs::write(&file, &broken).expect("writes");
        nothing(&core, now);
        assert_eq!(kept(&fx), before, "{}", String::from_utf8_lossy(&broken));
    }
    // Its time runs on meanwhile.
    std::fs::write(&file, &sound).expect("writes");
    let message = last(&core, now);
    came(&core, message, answer(500), now);
    std::fs::write(&file, b"\xff\xfe").expect("writes");
    nothing(&core, seconds(now, WITHIN + 1));
    only_keys(&fx, 1, "its time is up");
}

/// The seconds after `start` at which a push goes out, each with this answer, if it is looked every five
/// seconds until `until`.
fn tries(
    core: &Core,
    start: PhonePushTime,
    until: u64,
    mut says: impl FnMut(usize) -> PhonePushAnswer,
) -> Vec<u64> {
    let mut at = Vec::new();
    for second in (0..until).step_by(5) {
        let now = seconds(start, second);
        let Some(message) = next(core, now) else {
            continue;
        };
        came(core, message, says(at.len()), now);
        at.push(second);
    }
    at
}

const fn later(after: u64) -> PhonePushAnswer {
    PhonePushAnswer::Status {
        status: 429,
        retry_after: Some(Duration::from_secs(after)),
    }
}

#[tokio::test]
async fn it_is_tried_again_until_it_was_taken() {
    let fx = fixture();
    let core = revoked(&fx).await;
    let start = PhonePushTime::now();
    let look = |second| {
        let looked = core.phone_push_next(seconds(start, second));
        looked.expect("looks").ask_again.is_some()
    };
    let answers = [
        PhonePushAnswer::None,
        answer(500),
        later(300),
        later(1),
        TAKEN,
    ];
    let tried = tries(&core, start, 3600, |nth| answers[nth]);
    // After 10 and 20 seconds, then as long as Google said, then after 80 since that is longer.
    assert_eq!(tried, [0, 10, 30, 330, 410]);
    only_keys(&fx, 1, "it was told");
    assert!(!look(3600), "nothing is to come");
}

#[tokio::test]
async fn it_says_when_it_is_tried_again_and_one_whose_answer_never_came_is_too() {
    let fx = fixture();
    let core = revoked(&fx).await;
    let now = PhonePushTime::now();
    drop(last(&core, now));
    let look = core.phone_push_next(seconds(now, 59)).expect("looks");
    assert!(look.message.is_none() && look.ask_again.is_some());
    assert!(next(&core, seconds(now, 60)).is_none(), "it failed");
    let message = last(&core, seconds(now, 70));
    came(&core, message, TAKEN, seconds(now, 70));
    only_keys(&fx, 1, "it was told");
}

#[tokio::test]
async fn an_address_that_is_gone_or_refused_for_ten_minutes_ends_it() {
    for gone in [404, 410] {
        let fx = fixture();
        let core = revoked(&fx).await;
        assert_eq!(
            tries(&core, PhonePushTime::now(), 3600, |_| answer(gone)),
            [0]
        );
        only_keys(&fx, 1, "the address is gone");
    }
    let fx = fixture();
    let core = revoked(&fx).await;
    let tried = tries(&core, PhonePushTime::now(), 3600, |_| answer(403));
    assert_eq!(tried, [0, 10, 30, 70, 150, 310, 630]);
    only_keys(&fx, 1, "the address is refused");
}

#[tokio::test]
async fn after_seven_days_nothing_is_kept_and_nor_is_it_by_a_clock_that_was_wrong() {
    let fx = fixture();
    let core = revoked(&fx).await;
    let now = PhonePushTime::now();
    // A minute before, since the test itself takes a moment.
    let message = last(&core, seconds(now, WITHIN - 60));
    came(&core, message, answer(500), seconds(now, WITHIN - 60));
    assert!(kept(&fx)[0].iter().any(Option::is_some));
    assert!(next(&core, seconds(now, WITHIN + 1)).is_none());
    only_keys(&fx, 1, "its time is up");

    let until = now_in_seconds() + i64::try_from(WITHIN).expect("fits");
    for (until, why) in [
        (Some(until + 60 * 60 * 2), "the clock was ahead"),
        (Some(until + 60 * 60 * 24 * 365), "it was a year ahead"),
        (Some(i64::MAX), "nobody wrote that"),
        (Some(i64::MIN), "nor that"),
        (Some(0), "it is long over"),
        (None, "nobody knows until when"),
    ] {
        let fx = fixture();
        let core = revoked(&fx).await;
        let sql = "UPDATE phone_apps_revoked SET push_until = ?1";
        db(&fx).execute(sql, [until]).expect("writes");
        nothing(&core, PhonePushTime::now());
        only_keys(&fx, 1, why);
    }
}

/// A look takes its time first, and only then finds what another process wrote a moment later. And a clock
/// that is set right goes back by some minutes.
#[tokio::test]
async fn one_that_was_revoked_a_little_later_than_now_is_told() {
    for ahead in [30, 60 * 59] {
        let fx = fixture();
        let core = revoked(&fx).await;
        let sql = "UPDATE phone_apps_revoked SET push_until = push_until + ?1";
        db(&fx).execute(sql, [ahead]).expect("writes");
        last(&core, PhonePushTime::now());
    }
}

#[tokio::test]
async fn another_signing_key_ends_it_and_one_that_is_away_does_not() {
    let fx = fixture();
    let core = revoked(&fx).await;
    let (now, before) = (PhonePushTime::now(), kept(&fx));
    let (file, away) = (fx.paths.phone_push_key(), fx.paths.data_dir.join("away"));
    std::fs::rename(&file, &away).expect("takes it away");
    nothing(&core, now);
    std::fs::write(&file, "no key").expect("writes");
    let unusable = core.phone_push_next(now);
    assert!(matches!(unusable, Err(Error::PushKeyUnusable { .. })));
    assert_eq!(kept(&fx), before);
    std::fs::rename(&away, &file).expect("puts it back");
    let message = last(&core, now);
    came(&core, message, answer(500), now);

    std::fs::remove_file(&file).expect("is there");
    signer(&core);
    nothing(&core, seconds(now, 60));
    only_keys(&fx, 1, "the address is for another key");
}

#[tokio::test]
async fn another_host_key_takes_it_away_and_one_that_is_away_does_not() {
    let fx = fixture();
    let core = revoked(&fx).await;
    let (now, before) = (PhonePushTime::now(), kept(&fx));
    let (file, away) = (fx.paths.phone_host_key(), fx.paths.data_dir.join("away"));
    std::fs::rename(&file, &away).expect("takes it away");
    nothing(&core, now);
    assert_eq!(kept(&fx), before);
    std::fs::rename(&away, &file).expect("puts it back");
    let message = last(&core, now);

    std::fs::remove_file(&file).expect("is there");
    host(&core);
    only_keys(&fx, 0, "no phone knows this host");
    came(&core, message, TAKEN, now);
    nothing(&core, now);
    only_keys(&fx, 0, "nor does what came of it bring one back");
}

#[tokio::test]
async fn a_phone_that_is_paired_anew_first_is_not_told() {
    let fx = fixture();
    let core = revoked(&fx).await;
    let now = PhonePushTime::now();
    registered(&core, PIXEL, &[]);
    only_keys(&fx, 0, "it is paired");
    nothing(&core, now);
    // It hears what waits like any other.
    let one = session(&core, "one");
    stands(&fx, one.id, "waiting", false, 100);
    let (message, now) = told(&core, now);
    assert_eq!(listed(&message).len(), 1);
    taken(&core, message, now);
}

/// Pairs [`PIXEL`] anew, which gets its pushes at another address than before.
fn paired_anew(core: &Core) -> i64 {
    let id = core.phone_app_add("Phone", &PIXEL.0).expect("pairs").id;
    let to = PushRegistration {
        address: PushAddress::new(format!("{}-2", PIXEL.address())),
        ..PIXEL.registration(&signer(core), &[])
    };
    core.phone_push_register(&host(core), &PIXEL.0, &to)
        .expect("registers");
    id
}

#[tokio::test]
async fn what_comes_of_it_changes_nothing_once_the_phone_is_paired_anew() {
    for outcome in [TAKEN, GONE, answer(500), PhonePushAnswer::None] {
        let fx = fixture();
        let core = revoked(&fx).await;
        let now = PhonePushTime::now();
        let under_way = last(&core, now);
        let id = paired_anew(&core);
        came(&core, under_way, outcome, now);
        assert_eq!(pushes(&core), [Some(PhonePush::On)], "{outcome:?}");
        only_keys(&fx, 0, "it is paired");
        nothing(&core, now);

        // Revoked again, it is another phone: nothing that came before counts for this one.
        revoke(&core, id);
        let message = last(&core, now);
        assert!(message.address().as_str().ends_with("-2"));
        came(&core, message, TAKEN, now);
        only_keys(&fx, 1, "it was told");
    }
}

#[tokio::test]
async fn an_answer_from_before_a_second_revoke_does_not_end_the_second_push() {
    for outcome in [TAKEN, GONE] {
        let fx = fixture();
        let core = revoked(&fx).await;
        let now = PhonePushTime::now();
        let first = last(&core, now);
        let id = paired_anew(&core);
        revoke(&core, id);
        came(&core, first, outcome, now);
        assert!(kept(&fx)[0].iter().any(Option::is_some), "{outcome:?}");
        assert!(last(&core, now).address().as_str().ends_with("-2"));
    }
}

#[tokio::test]
async fn it_does_not_wait_for_a_push_that_was_under_way_as_the_phone_was_revoked() {
    for outcome in [TAKEN, GONE, answer(500), PhonePushAnswer::None] {
        let fx = fixture();
        let core = sending(&fx).await;
        let one = session(&core, "one");
        stands(&fx, one.id, "waiting", false, 100);
        let (under_way, now) = told(&core, PhonePushTime::now());
        revoke(&core, the_phone(&core));
        let message = last(&core, now);
        came(&core, under_way, outcome, now);
        assert!(next(&core, now).is_none(), "it is under way itself");
        assert!(kept(&fx)[0].iter().any(Option::is_some), "{outcome:?}");
        came(&core, message, TAKEN, now);
        only_keys(&fx, 1, "it was told");
        nothing(&core, now);
    }
}

#[tokio::test]
async fn what_was_put_into_the_store_by_hand_is_never_sent_to_and_goes() {
    for (column, bad) in [
        ("push_address", Some("https://example.com/wp/a")),
        ("push_address", Some("https://fcm.googleapis.com:8443/wp/a")),
        ("push_key", Some("AAAA")),
        ("push_key", None),
        ("push_secret", Some("AAAA")),
        ("push_secret", None),
        ("push_signer", None),
    ] {
        let fx = fixture();
        let core = revoked(&fx).await;
        let sql = format!("UPDATE phone_apps_revoked SET {column} = ?1");
        db(&fx).execute(&sql, [bad]).expect("writes");
        nothing(&core, PhonePushTime::now());
        only_keys(&fx, 1, column);
    }
    // An app whose numbers nobody can read, or that shares none, is told in this Swarmed's own.
    for speaks in [None, Some("no list"), Some("[90]")] {
        let fx = fixture();
        let core = revoked(&fx).await;
        let sql = "UPDATE phone_apps_revoked SET app_speaks = ?1";
        db(&fx).execute(sql, [speaks]).expect("writes");
        last(&core, PhonePushTime::now());
    }
}

/// A look comes every few seconds for as long as Swarmed runs. Whoever writes meanwhile has the lock that
/// only one can have.
#[tokio::test]
async fn a_look_that_finds_nothing_to_send_never_writes() {
    let fx = fixture();
    let core = sending(&fx).await;
    let now = PhonePushTime::now();
    let writes = db(&fx);
    let looks = |what: &str| {
        writes.execute_batch("BEGIN IMMEDIATE").expect("begins");
        let looked = core.phone_push_next(now).expect("looks");
        assert!(looked.message.is_none(), "{what}");
        writes.execute_batch("ROLLBACK").expect("ends");
    };
    looks("nobody was revoked");
    revoke(&core, the_phone(&core));
    let message = last(&core, now);
    looks("it is under way");
    came(&core, message, answer(500), now);
    looks("it is tried again later");
    let message = last(&core, seconds(now, 10));
    came(&core, message, TAKEN, now);
    looks("it was told");
    turn(&core, [false; 3]);
    looks("notices are off");
}

/// Else it would be sent again at every look, for as long as the disk is full.
#[tokio::test]
async fn one_that_was_taken_is_not_sent_again_if_that_could_not_be_written() {
    let fx = fixture();
    let core = revoked(&fx).await;
    let now = PhonePushTime::now();
    let message = last(&core, now);
    let refuses = "CREATE TRIGGER refuses BEFORE UPDATE ON phone_apps_revoked \
                   BEGIN SELECT RAISE(ABORT, 'the disk is full'); END";
    db(&fx).execute_batch(refuses).expect("writes");
    assert!(core.phone_push_came(message, TAKEN, now).is_err());
    for second in [0, 60, 3600] {
        assert!(core.phone_push_next(seconds(now, second)).is_err());
    }
    let takes = "DROP TRIGGER refuses";
    db(&fx).execute_batch(takes).expect("writes");
    nothing(&core, now);
    only_keys(&fx, 1, "it was told");
}

#[tokio::test]
async fn nothing_of_where_it_goes_is_in_an_event_an_error_or_a_debug() {
    let fx = fixture();
    let core = sending(&fx).await;
    let phone = the_phone(&core);
    let mut bus = core.subscribe();
    revoke(&core, phone);
    let secrets: Vec<String> = kept(&fx)[0][1..5].iter().flatten().cloned().collect();
    assert_eq!(secrets.len(), 4);
    let now = PhonePushTime::now();
    let message = last(&core, now);
    let mut said = vec![format!("{message:?} {core:?}")];
    came(&core, message, answer(500), now);
    let refuses = "CREATE TRIGGER refuses BEFORE UPDATE ON phone_apps_revoked \
                   BEGIN SELECT RAISE(ABORT, 'the disk is full'); END";
    db(&fx).execute_batch(refuses).expect("writes");
    let message = last(&core, seconds(now, 10));
    let failed = core.phone_push_came(message, GONE, now);
    let looked = core.phone_push_next(now);
    for error in [failed.map(drop), looked.map(drop)] {
        let error = error.expect_err("cannot be written");
        said.push(format!("{error} {error:?}"));
    }
    let mut changed = 0;
    while let Ok(event) = bus.try_recv() {
        said.push(format!("{event:?}"));
        said.push(serde_json::to_string(&event.event).expect("JSON"));
        let of_devices = |kind: &String| kind == DEVICES_CHANGED;
        changed += usize::from(
            matches!(&event.event, AgentEvent::ConfigChanged { kind } if of_devices(kind)),
        );
    }
    assert_eq!(changed, 1, "that it was revoked, and nothing after that");
    let said = said.join("\n");
    for secret in secrets {
        assert!(!said.contains(&secret), "{said}");
    }
}
