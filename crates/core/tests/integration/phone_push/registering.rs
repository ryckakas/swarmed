//! How a phone registers, what is refused, and when its address is of no use any more.

use swarmed_core::agent::AgentEvent;
use swarmed_core::{DEVICES_CHANGED, SessionEvent};
use swarmed_protocol::{PushAddress, PushRegistration};
use tokio::sync::broadcast::Receiver;

use super::*;

/// How often front ends were told by `bus` to read the list of devices again.
fn told_of_devices(bus: &mut Receiver<SessionEvent>) -> usize {
    let changed = |event: &SessionEvent| matches!(&event.event, AgentEvent::ConfigChanged { kind } if kind == DEVICES_CHANGED);
    std::iter::from_fn(|| bus.try_recv().ok())
        .filter(changed)
        .count()
}

/// Everything that is stored of the phones, as it stands in the file.
fn row(fx: &Fixture) -> Vec<Option<String>> {
    let sql = "SELECT push_address, push_key, push_secret, push_off, push_signer, push_told \
               FROM phone_apps";
    let db = db(fx);
    db.query_row(sql, [], |row| (0..6).map(|at| row.get(at)).collect())
        .expect("reads")
}

#[tokio::test]
async fn front_ends_hear_when_notices_begin_and_end_and_not_when_the_same_is_said_again() {
    let fx = fixture();
    let core = sending(&fx).await;
    let under = host(&core);
    let mut bus = core.subscribe();
    let standing = || core.phone_push_standing(&under, &PIXEL.0).expect("tells");
    assert!(standing().registered);
    core.phone_push_register(
        &under,
        &PIXEL.0,
        &PIXEL.registration(&signer(&core), &[WaitingKind::Failed]),
    )
    .expect("registers");
    assert_eq!(told_of_devices(&mut bus), 0);

    core.phone_push_end(&under, &PIXEL.0).expect("ends");
    assert_eq!(told_of_devices(&mut bus), 1);
    assert_eq!(row(&fx), vec![None; 6]);
    assert_eq!(pushes(&core), [None]);
    assert!(standing().on && !standing().registered);
    core.phone_push_end(&under, &PIXEL.0).expect("is no error");
    assert_eq!(told_of_devices(&mut bus), 0);

    core.phone_push_register(&under, &PIXEL.0, &PIXEL.registration(&signer(&core), &[]))
        .expect("registers");
    assert_eq!(told_of_devices(&mut bus), 1);
    assert_eq!(pushes(&core), [Some(PhonePush::On)]);
    // A phone turns them off on itself also while they are off here.
    set(&core, |settings| settings.remote_push = false);
    core.phone_push_end(&under, &PIXEL.0).expect("ends");
    assert_eq!(row(&fx), vec![None; 6]);

    // One that is not paired is noted nowhere.
    turn_on(&core);
    core.phone_push_register(&under, &TABLET.0, &TABLET.registration(&signer(&core), &[]))
        .expect("is no error");
    core.phone_push_end(&under, &TABLET.0).expect("is no error");
    assert_eq!(row(&fx), vec![None; 6]);
    assert!(
        core.phone_push_standing(&under, &TABLET.0)
            .is_ok_and(|one| !one.registered)
    );
}

#[tokio::test]
async fn front_ends_hear_when_a_switch_changes_what_the_list_says_of_a_phone() {
    let fx = fixture();
    let core = sending(&fx).await;
    let under = host(&core);
    let mut bus = core.subscribe();
    // By what the three switches are turned to one after the other, how often that is said.
    let mut turned = |switches: [bool; 3]| {
        turn(&core, switches);
        told_of_devices(&mut bus)
    };
    for off in 0..3 {
        let one_off = [0, 1, 2].map(|switch| switch != off);
        assert_eq!(turned(one_off), 1, "{off} turned off");
        assert_eq!(turned([false; 3]), 0, "they were off already");
        assert_eq!(turned([true; 3]), 1);
        assert_eq!(turned([true; 3]), 0, "nothing was turned");
    }
    // One whose notices stopped has something said of it too, and one that wants none has not.
    let lost = "UPDATE phone_apps SET push_address = NULL, push_lost = 1";
    db(&fx).execute(lost, []).expect("writes");
    assert_eq!(turned([true, true, false]), 1);
    assert_eq!(turned([true; 3]), 1);
    core.phone_push_end(&under, &PIXEL.0).expect("ends");
    assert_eq!(turned([true; 3]), 1, "that it ended");
    assert_eq!(turned([true, true, false]), 0);
    assert_eq!(turned([true; 3]), 0);
}

#[tokio::test]
async fn an_address_elsewhere_and_a_key_that_is_none_are_refused_and_change_nothing() {
    let fx = fixture();
    let core = sending(&fx).await;
    let (under, before) = (host(&core), row(&fx));
    let good = PIXEL.registration(&signer(&core), &[]);
    let elsewhere = [
        "http://fcm.googleapis.com/wp/a",
        "https://fcm.googleapis.com.example.com/wp/a",
        "https://fcm.googleapis.com@example.com/wp/a",
        "https://127.0.0.1/wp/a",
    ]
    .map(|address| PushRegistration {
        address: PushAddress::new(address),
        ..good.clone()
    });
    let mut moved = *good.key.bytes();
    moved[64] ^= 1;
    let no_key = PushRegistration {
        key: PushKey::new(moved),
        ..good.clone()
    };
    for bad in elsewhere.into_iter().chain([no_key]) {
        let refused = core.phone_push_register(&under, &PIXEL.0, &bad);
        let refused = refused.expect_err("is refused");
        assert!(matches!(refused, Error::PhonePushNotTaken(_)), "{refused}");
        assert!(!refused.to_string().contains(bad.address.as_str()));
        assert_eq!(row(&fx), before);
    }
}

#[tokio::test]
async fn an_address_put_into_the_store_by_hand_is_never_sent_to() {
    for (column, bad) in [
        ("push_address", "https://example.com/wp/a"),
        ("push_address", "https://fcm.googleapis.com:8443/wp/a"),
        ("push_address", "not one"),
        ("push_key", "AAAA"),
        ("push_secret", "AAAA"),
    ] {
        let fx = fixture();
        let core = sending(&fx).await;
        let now = PhonePushTime::now();
        let one = session(&core, "one");
        stands(&fx, one.id, "waiting", false, 100);
        let sql = format!("UPDATE phone_apps SET {column} = ?1");
        db(&fx).execute(&sql, [bad]).expect("writes");
        let sample = core.phone_push_sample(&host(&core), &PIXEL.0, now);
        assert!(
            matches!(sample, Err(Error::PhonePushNotRegistered)),
            "{bad}"
        );
        assert_eq!(pushes(&core), [Some(PhonePush::Lost)], "{bad}");
        db(&fx).execute(&sql, [bad]).expect("writes");
        nothing(&core, now);
    }
}

#[tokio::test]
async fn an_address_that_is_gone_is_forgotten_until_the_phone_registers_again() {
    let fx = fixture();
    let core = sending(&fx).await;
    let (now, under) = (PhonePushTime::now(), host(&core));
    let one = session(&core, "one");
    stands(&fx, one.id, "waiting", false, 100);
    let (message, now) = told(&core, now);
    let mut bus = core.subscribe();
    let came = core.phone_push_came(message, GONE, now).expect("hears");
    assert_eq!(came, PushTried::Gone);
    assert_eq!(told_of_devices(&mut bus), 1);
    assert_eq!(pushes(&core), [Some(PhonePush::Lost)]);
    assert_eq!(row(&fx)[..3], [None, None, None]);
    let standing = core.phone_push_standing(&under, &PIXEL.0).expect("tells");
    assert!(standing.on && !standing.registered);
    nothing(&core, now);
    assert!(matches!(
        core.phone_push_sample(&under, &PIXEL.0, now),
        Err(Error::PhonePushNotRegistered)
    ));

    core.phone_push_register(&under, &PIXEL.0, &PIXEL.registration(&signer(&core), &[]))
        .expect("registers");
    assert_eq!(told_of_devices(&mut bus), 1);
    assert_eq!(pushes(&core), [Some(PhonePush::On)]);
    // It never heard of what waits.
    let (message, now) = told(&core, now);
    taken(&core, message, now);
}

#[tokio::test]
async fn an_answer_to_an_address_that_is_another_by_now_changes_nothing() {
    let fx = fixture();
    let core = sending(&fx).await;
    let (now, under) = (PhonePushTime::now(), host(&core));
    let one = session(&core, "one");
    stands(&fx, one.id, "waiting", false, 100);
    for (at, answer) in [(2, GONE), (3, TAKEN)] {
        let (message, now) = told(&core, now);
        let other = PushRegistration {
            address: PushAddress::new(format!("{}-{at}", PIXEL.address())),
            ..PIXEL.registration(&signer(&core), &[])
        };
        core.phone_push_register(&under, &PIXEL.0, &other)
            .expect("registers");
        core.phone_push_came(message, answer, now).expect("hears");
        assert_eq!(pushes(&core), [Some(PhonePush::On)]);
        assert_eq!(row(&fx)[5], None, "nothing was told at the new one");
    }
}

/// Has [`PIXEL`] register again, at an address of its own that ends in `at`.
fn moves(core: &Core, at: &str) {
    let to = PushRegistration {
        address: PushAddress::new(format!("{}{at}", PIXEL.address())),
        ..PIXEL.registration(&signer(core), &[])
    };
    core.phone_push_register(&host(core), &PIXEL.0, &to)
        .expect("registers");
}

#[tokio::test]
async fn a_phone_is_told_again_at_another_address_and_not_for_the_same_registration() {
    let fx = fixture();
    let core = sending(&fx).await;
    let now = PhonePushTime::now();
    let one = session(&core, "one");
    stands(&fx, one.id, "waiting", false, 100);
    let (message, now) = told(&core, now);
    taken(&core, message, now);
    moves(&core, "");
    nothing(&core, now);

    // Nobody knows whether the one before still led to the phone, so it wakes it once more.
    moves(&core, "-2");
    let (message, now) = told(&core, now);
    assert!(message.address().as_str().ends_with("-2"));
    assert_eq!(
        listed(&message),
        [("one".to_string(), WaitingKind::NeedsYou)]
    );
    assert_eq!(header(&message, "Urgency"), "high");
    taken(&core, message, now);
    moves(&core, "-2");
    nothing(&core, now);

    // It may show what waits no more.
    stands(&fx, one.id, "working", false, 200);
    let (message, now) = told(&core, now);
    taken(&core, message, now);
    moves(&core, "-3");
    let (message, now) = told(&core, now);
    assert_eq!(listed(&message), []);
    assert_eq!(header(&message, "Urgency"), "normal");
    taken(&core, message, now);
}

#[tokio::test]
async fn a_push_that_was_taken_at_the_address_before_does_not_count_at_the_next() {
    let fx = fixture();
    let core = sending(&fx).await;
    let now = PhonePushTime::now();
    let one = session(&core, "one");
    stands(&fx, one.id, "waiting", false, 100);
    let (message, now) = told(&core, now);
    moves(&core, "-2");
    stands(&fx, one.id, "working", false, 200);
    let came = core.phone_push_came(message, TAKEN, now).expect("hears");
    assert_eq!(came, PushTried::Sent);
    let (message, now) = told(&core, now);
    assert!(message.address().as_str().ends_with("-2"));
    assert_eq!(listed(&message), []);
    taken(&core, message, now);
}

#[tokio::test]
async fn a_refused_address_is_kept_for_ten_minutes_and_then_forgotten() {
    let fx = fixture();
    let core = sending(&fx).await;
    let start = PhonePushTime::now();
    let one = session(&core, "one");
    stands(&fx, one.id, "waiting", false, 100);
    assert!(next(&core, start).is_none());
    // Whether a push went out after so many seconds, which is refused.
    let refused = |after: &u64| {
        let now = seconds(start, *after);
        let came = |message| core.phone_push_came(message, answer(403), now);
        let tried = next(&core, now).map(came);
        tried.is_some_and(|came| came.expect("hears") != PushTried::Sent)
    };
    let tries: Vec<u64> = (5..3600).step_by(5).filter(refused).collect();
    assert_eq!(tries, [5, 15, 35, 75, 155, 315, 635]);
    assert_eq!(pushes(&core), [Some(PhonePush::Lost)]);
}

#[tokio::test]
async fn a_sample_goes_to_a_connected_phone_at_once_and_not_too_often() {
    let fx = fixture();
    let core = sending(&fx).await;
    let (now, under) = (PhonePushTime::now(), host(&core));
    core.phone_app_connected(&under, &PIXEL.0, PhoneWay::Direct)
        .expect("notes");
    let sample = |now| core.phone_push_sample(&under, &PIXEL.0, now);
    let message = sample(now).expect("goes at once");
    assert_eq!(PIXEL.reads(&message), Push::Sample);
    assert_eq!(header(&message, "Urgency"), "high");
    assert_eq!(message.address().as_str(), PIXEL.address());
    let later = seconds(now, 11);
    assert!(matches!(sample(later), Err(Error::PhonePushTooSoon)));
    let came = core.phone_push_came(message, TAKEN, now).expect("hears");
    assert_eq!(came, PushTried::Sent);
    assert!(matches!(
        sample(seconds(now, 9)),
        Err(Error::PhonePushTooSoon)
    ));
    // It says nothing of what waits, so that was not told by it.
    assert_eq!(row(&fx)[5], None);

    for (after, answer, tried) in [
        (10, answer(500), PushTried::NotReached),
        (20, PhonePushAnswer::None, PushTried::NotReached),
        (30, GONE, PushTried::Gone),
    ] {
        let now = seconds(now, after);
        let message = sample(now).expect("goes");
        let came = core.phone_push_came(message, answer, now).expect("hears");
        assert_eq!(came, tried);
    }
    assert_eq!(pushes(&core), [Some(PhonePush::Lost)]);
    // One that is not paired gets none.
    let stranger = core.phone_push_sample(&under, &TABLET.0, now);
    assert!(matches!(stranger, Err(Error::PhonePushNotRegistered)));
}

#[tokio::test]
async fn an_address_belongs_to_the_signing_key_it_was_made_for() {
    let fx = fixture();
    let core = sending(&fx).await;
    let (now, under) = (PhonePushTime::now(), host(&core));
    let one = session(&core, "one");
    stands(&fx, one.id, "waiting", false, 100);
    let standing = || core.phone_push_standing(&under, &PIXEL.0);
    let register = |to: &PushRegistration| core.phone_push_register(&under, &PIXEL.0, to);
    let (before, kept) = (PIXEL.registration(&signer(&core), &[]), row(&fx));
    let file = fx.paths.phone_push_key();
    std::fs::remove_file(&file).expect("is there");

    // Gone, nothing can be signed. No look makes another: a phone has to be told of it.
    assert_eq!(pushes(&core), [Some(PhonePush::Lost)]);
    nothing(&core, now);
    assert!(matches!(register(&before), Err(Error::PhonePushAnotherKey)));
    assert!(!file.exists());

    let asked = standing().expect("tells");
    assert!(asked.on && !asked.registered);
    let another = asked.key.expect("is on");
    assert_ne!(another, before.signer);
    nothing(&core, now);
    // Taken under the new key, the old address would be said to work.
    let mut bus = core.subscribe();
    let refused = register(&before).expect_err("is for the key before");
    assert!(matches!(refused, Error::PhonePushAnotherKey), "{refused}");
    assert!(!refused.to_string().contains(&before.signer.written()));
    assert_eq!(pushes(&core), [Some(PhonePush::Lost)]);
    assert_eq!((row(&fx), told_of_devices(&mut bus)), (kept, 0));

    let now_for = PushRegistration {
        address: PushAddress::new(format!("{}-2", PIXEL.address())),
        signer: another,
        ..before
    };
    register(&now_for).expect("registers");
    assert_eq!(pushes(&core), [Some(PhonePush::On)]);
    let (message, _) = told(&core, now);
    assert!(message.address().as_str().ends_with("-2"));
}

/// What the list says does not help while such a file is there: the app is told of no key.
#[tokio::test]
async fn a_signing_key_that_cannot_be_used_is_said_of_each_phone_and_left_as_it_is() {
    let fx = fixture();
    let core = sending(&fx).await;
    let (now, under) = (PhonePushTime::now(), host(&core));
    registered(&core, TABLET, &[]);
    let lost =
        "UPDATE phone_apps SET push_address = NULL, push_lost = 1 WHERE phone_key LIKE '02%'";
    assert_eq!(db(&fx).execute(lost, []).expect("writes"), 1);
    core.phone_app_add("Never asked", &[3; 32]).expect("pairs");
    let (on, stopped) = (Some(PhonePush::On), Some(PhonePush::Lost));
    assert_eq!(pushes(&core), [on, stopped, None]);
    let to = PIXEL.registration(&signer(&core), &[]);

    let (file, away) = (fx.paths.phone_push_key(), fx.paths.data_dir.join("away"));
    std::fs::rename(&file, &away).expect("takes it away");
    assert_eq!(pushes(&core), [stopped, stopped, None], "there is no file");

    let unusable = || {
        let said = Some(PhonePush::UnusableKey);
        assert_eq!(pushes(&core), [said, said, None]);
        let none = |error: &Error| matches!(error, Error::PushKeyUnusable { .. });
        let asked = core.phone_push_standing(&under, &PIXEL.0);
        assert!(asked.is_err_and(|error| none(&error)));
        let registers = core.phone_push_register(&under, &PIXEL.0, &to);
        assert!(registers.is_err_and(|error| none(&error)));
        assert!(core.phone_push_next(now).is_err_and(|error| none(&error)));
    };
    std::fs::write(&file, "no key").expect("writes");
    unusable();
    assert_eq!(std::fs::read(&file).expect("reads"), b"no key");
    // While notices are off nothing is said of any phone.
    set(&core, |settings| settings.remote_push = false);
    assert_eq!(pushes(&core), [None; 3]);
    let asked = core.phone_push_standing(&under, &PIXEL.0);
    assert!(asked.is_ok_and(|standing| !standing.on));
    turn_on(&core);

    // Nobody can read this one, whoever runs the test.
    std::fs::remove_file(&file).expect("is there");
    std::fs::create_dir(&file).expect("makes a folder");
    unusable();

    // Deleted, the way out is the app's again, and with the key back all is as before.
    std::fs::remove_dir(&file).expect("is empty");
    assert_eq!(pushes(&core), [stopped, stopped, None]);
    std::fs::rename(&away, &file).expect("puts it back");
    assert_eq!(pushes(&core), [on, stopped, None]);
}
