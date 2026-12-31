//! The last push to a phone that its user revoked, from the revoke to what the phone decrypts, with
//! what stands in for Google's push service between the two. How long it is tried, and all that ends it,
//! is in the core's tests, which give the time in.

use std::sync::Arc;
use std::time::Duration;

use swarmed_core::PhonePush;
use swarmed_phone::Pushed;
use swarmed_protocol::Push;
use tokio::time::sleep;

use super::phone_world::{Running, core_on, run, until};
use super::push_told::{AS_LONG, Told};
use super::push_world::{Came, Receiver, Says, host_key, registers, turn, waits};
use crate::push::{LOOKED_EVERY, follow};

/// Long enough for a look that comes though nothing happened, and what it sends.
const LOOKED: Duration = LOOKED_EVERY.saturating_add(AS_LONG);

impl Told {
    fn revokes(&self) {
        self.host.core.pairing_revoke(self.id).expect("revokes");
    }

    /// Whether anything is kept of a revoked phone but its key.
    fn keeps_more_than_the_key(&self) -> bool {
        let store = rusqlite::Connection::open(self.host.paths.db_file()).expect("opens");
        let sql = "SELECT EXISTS (SELECT 1 FROM phone_apps_revoked WHERE \
                   coalesce(device_id, push_address, push_key, push_secret, push_signer, app_speaks, \
                   push_until) IS NOT NULL)";
        store.query_row(sql, [], |row| row.get(0)).expect("reads")
    }

    async fn until_only_the_key_is_kept(&self) {
        let kept = || (!self.keeps_more_than_the_key()).then_some(());
        until("all but the key to be deleted", kept).await;
    }
}

/// Sees that `came` tells `phone` that it is not paired any more, and nothing else.
#[track_caller]
fn is_the_last(phone: &Receiver, came: &Came) {
    // To the app of a phone it is one that changes nothing, until it can forget a host by it (#876).
    assert!(matches!(phone.reads(came), Pushed::Unknown));
    let said = phone.opens(&came.body);
    assert_eq!(Push::read(&said).expect("reads"), Push::NotPaired);
    let said = String::from_utf8(said).expect("is text");
    assert_eq!(said.trim_end(), r#"{"push":"not_paired","protocol":1}"#);
}

#[tokio::test]
async fn the_only_phone_is_told_that_it_was_revoked_and_nothing_after_that() {
    let told = Told::new().await;
    let _sends = told.sends();
    told.revokes();
    assert_eq!(told.host.core.paired_devices().expect("lists"), []);
    let push = told.google.next(0).await;
    is_the_last(&told.phone, &push);
    assert_eq!(push.header("TTL"), "2419200", "four weeks");
    assert_eq!(push.header("Urgency"), "normal");
    assert_eq!(push.header("Content-Encoding"), "aes128gcm");
    assert!(push.header("Authorization").starts_with("vapid t="));
    assert!(!push.headers.contains_key("topic"));
    told.until_only_the_key_is_kept().await;

    waits(&told.host, "asks", "waiting");
    sleep(LOOKED).await;
    assert_eq!(told.google.came().len(), 1);
}

/// As `swarmed device revoke` does it: in a process of its own, of which no other hears.
#[tokio::test]
async fn a_phone_that_the_command_revoked_is_told_also_if_swarmed_is_started_only_later() {
    let running = Told::new().await;
    let _sends = running.sends();
    let started_later = Told::new().await;
    for told in [&running, &started_later] {
        let command = core_on(&told.host.paths);
        command.pairing_revoke(told.id).expect("revokes");
    }
    is_the_last(&running.phone, &running.google.next(0).await);

    let Told {
        host,
        google,
        phone,
        ..
    } = started_later;
    google.is_left_alone("nobody sent");
    drop(host.core);
    let core = Arc::new(core_on(&host.paths));
    core.arrive().expect("arrives");
    assert!(core.house_here());
    let _sends = run(follow(Arc::downgrade(&core), google.service()));
    is_the_last(&phone, &google.next(0).await);
}

/// A host whose phone was revoked, with these switches on: `before` that already, or only after it.
async fn revoked_with(on: [bool; 3], before: bool) -> Told {
    let told = Told::new().await;
    let core = &told.host.core;
    if before {
        turn(core, on);
    }
    told.revokes();
    assert_eq!(told.keeps_more_than_the_key(), !before, "{on:?}");
    turn(core, on);
    told
}

/// Side by side, since each has to wait for as long as a push would take.
#[tokio::test]
async fn nothing_is_sent_with_a_switch_off_and_nor_is_it_once_all_are_on_again() {
    let mut cases = Vec::new();
    for on in [
        [false, true, true],
        [true, false, true],
        [true, true, false],
    ] {
        cases.push((
            format!("{on:?} at the revoke"),
            revoked_with(on, true).await,
        ));
        cases.push((format!("{on:?} after it"), revoked_with(on, false).await));
    }
    let itself = Told::new().await;
    let (core, key) = (&itself.host.core, itself.key.public());
    core.phone_app_unpair(&host_key(core), &key)
        .expect("unpairs");
    cases.push(("the phone unpaired itself".to_owned(), itself));

    let _sends: Vec<Running> = cases.iter().map(|(_, told)| told.sends()).collect();
    for (_, told) in &cases {
        told.until_only_the_key_is_kept().await;
        turn(&told.host.core, [true; 3]);
    }
    sleep(LOOKED).await;
    for (why, told) in &cases {
        told.google.is_left_alone(why);
    }
}

#[tokio::test]
async fn settings_that_cannot_be_read_for_a_while_only_put_it_off() {
    let told = Told::new().await;
    told.revokes();
    told.host.settings_readable(false);
    let _sends = told.sends();
    sleep(AS_LONG).await;
    told.google.is_left_alone("nobody knows what is on");
    assert!(told.keeps_more_than_the_key());
    told.host.settings_readable(true);
    is_the_last(&told.phone, &told.google.next(0).await);
}

/// Side by side, since each is tried again only after ten seconds.
#[tokio::test]
async fn one_that_was_not_taken_is_tried_again_and_one_to_nobody_is_not() {
    let after = Says::With(429, "retry-after", "12".to_owned());
    let mut cases = Vec::new();
    for (says, least) in [(Says::HangsUp, 10), (after, 12)] {
        let told = Told::new().await;
        told.google.says([says.clone()]);
        let sends = told.sends();
        told.revokes();
        cases.push((says, Duration::from_secs(least), told, sends));
    }
    let gone = Told::new().await;
    gone.google.says([Says::Status(410)]);
    let _sends = gone.sends();
    gone.revokes();
    for (says, least, told, _sends) in cases {
        let [first, second] = [told.google.next(0).await, told.google.next(1).await];
        let apart = second.at.duration_since(first.at);
        assert!(apart >= least, "{says:?}: after {apart:?}");
        is_the_last(&told.phone, &second);
        told.until_only_the_key_is_kept().await;
    }
    gone.until_only_the_key_is_kept().await;
    assert_eq!(gone.google.came().len(), 1);
}

#[tokio::test]
async fn it_goes_beside_a_push_that_is_under_way_to_the_same_phone() {
    let told = Told::new().await;
    waits(&told.host, "asks", "waiting");
    told.google.says([Says::Waits]);
    let _sends = told.sends();
    let push = told.google.next(0).await;
    assert_eq!(told.phone.waits(&push).waits.len(), 1);
    told.revokes();
    is_the_last(&told.phone, &told.google.next(1).await);
    told.until_only_the_key_is_kept().await;
}

#[tokio::test]
async fn a_phone_that_is_paired_anew_while_it_is_under_way_stays_paired_and_is_told_what_waits() {
    let told = Told::new().await;
    told.google
        .says([Says::Slowly(Duration::from_secs(1)), Says::Status(201)]);
    let _sends = told.sends();
    told.revokes();
    is_the_last(&told.phone, &told.google.next(0).await);
    let told = Told {
        id: told.host.pair(&told.key),
        ..told
    };
    registers(&told.host.core, &told.key, &told.phone);
    waits(&told.host, "asks", "waiting");
    let push = told.google.next(1).await;
    assert_eq!(told.phone.waits(&push).waits.len(), 1);
    assert!(told.stands_at(PhonePush::On));
}
