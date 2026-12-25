//! Who gets in, who does not, and who is cut off: phones as the app is (`swarmed-phone`), through
//! iroh's relay on loopback, against the loop `follow_remote` runs.

use std::time::Duration;

use iroh::SecretKey;
use swarmed_core::PhoneConnection;
use swarmed_phone::{Ended, PhoneKey, ReachError};
use swarmed_protocol::{ALPN, Answer, CloseCode, Hello, SPOKEN, frame};
use tokio::time::timeout;

use super::phone_world::{
    PATIENCE, REFUSED, Relay, UI, World, closed_with, core_on, ending_of, limited, no_checks,
    opened, phone, raw, reached_soon, relay, through, until, ways, welcomed, world,
};
use crate::phone::Limits;

/// Limits with a check so often that a test need not wait for it.
fn quick_checks() -> Limits {
    Limits {
        check_every: Duration::from_millis(200),
        ..Limits::default()
    }
}

/// A host on a relay, with the phone of `key` paired as the device with the id given.
async fn paired(key: &PhoneKey) -> (World, Relay, i64) {
    let host = world();
    let id = host.pair(key);
    (host, relay().await, id)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paired_phone_is_welcomed_and_seen() {
    let key = PhoneKey::generate();
    let (host, relay, id) = paired(&key).await;
    let _up = host.up(ways(&relay.map)).await;
    let url = relay.url.to_string();
    assert_eq!(
        host.core.phone_connection(),
        PhoneConnection::Relay { relay: url }
    );
    assert!(!host.seen(id));

    let app = phone(&key);
    let link = app.reach(&host.host(&[&relay.url])).await.expect("gets in");
    let welcome = link.welcome();
    assert_eq!(welcome.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(welcome.speaks, SPOKEN);
    assert_eq!(welcome.ui.as_deref(), Some(UI));
    assert_eq!(link.number(), 1);
    assert!(host.seen(id));

    // It stays in: past the time a stranger has, and past a check.
    assert!(timeout(Duration::from_secs(1), link.ended()).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_nobody_paired_is_refused() {
    let (host, relay, id) = paired(&PhoneKey::generate()).await;
    let _up = host.up(ways(&relay.map)).await;
    let stranger = PhoneKey::generate();
    let reached = phone(&stranger).reach(&host.host(&[&relay.url])).await;
    assert_eq!(reached.err(), Some(REFUSED));
    assert!(!host.seen(id));
}

/// It forgets the host then, so it has to hear it whenever it calls next.
#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_phone_hears_that_it_is_not_paired_at_every_later_call() {
    let (key, other) = (PhoneKey::generate(), PhoneKey::generate());
    let (host, relay, id) = paired(&key).await;
    host.pair(&other);
    let up = host.up(limited(&relay.map, no_checks())).await;
    let at = host.host(&[&relay.url]);
    let app = phone(&key);
    // Revoked by another Swarmed, which this one has not heard of yet.
    let elsewhere = core_on(&host.paths);
    elsewhere.pairing_revoke(id).expect("revokes");
    assert_eq!(app.reach(&at).await.err(), Some(ReachError::NotPaired));

    // Off once the endpoint is gone, which refuses whoever calls while it closes.
    host.set(true, false);
    host.stands(|now| *now == PhoneConnection::Off).await;
    drop(up);
    host.set(true, true);
    // Started again, it knows the key from the store alone.
    let _up = host.up(limited(&relay.map, no_checks())).await;
    assert_eq!(app.reach(&at).await.err(), Some(ReachError::NotPaired));
    assert_eq!(app.reach(&at).await.err(), Some(ReachError::NotPaired));

    host.pair(&key);
    app.reach(&at).await.expect("gets in, paired again");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_phone_hears_no_word_but_that_it_is_not_paired() {
    let (host, relay, _) = paired(&PhoneKey::generate()).await;
    let _up = host.up(ways(&relay.map)).await;
    let key = SecretKey::from_bytes(&host.revoked().to_bytes());
    let caller = opened(raw(key, Some(&relay.map))).await;
    let connection = caller.connect(through(&relay, host.id()), ALPN).await;
    let connection = connection.expect("connects");
    let ending = ending_of(&connection);
    let (_to_host, mut from_host) = connection.accept_bi().await.expect("a first word");
    let word = from_host.read_to_end(frame::FIRST_MESSAGE).await;
    let word = word.expect("reads");
    assert_eq!(word, Hello::NotPaired.framed().expect("fits"));
    assert_eq!(closed_with(ending).await, CloseCode::NotPaired);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_another_swarmed_paired_a_moment_ago_gets_in_at_its_first_call() {
    let (host, relay, _) = paired(&PhoneKey::generate()).await;
    let _up = host.up(limited(&relay.map, no_checks())).await;
    let at = host.host(&[&relay.url]);
    let key = PhoneKey::generate();
    let app = phone(&key);
    assert_eq!(app.reach(&at).await.err(), Some(REFUSED));
    let paired = core_on(&host.paths).phone_app_add("Phone", &key.public());
    paired.expect("pairs");
    app.reach(&at).await.expect("gets in");
}

/// A phone told that it is not paired forgets all it holds, so what cannot be told is never that.
#[tokio::test(flavor = "multi_thread")]
async fn while_the_store_cannot_be_read_phones_are_asked_to_try_again() {
    let (key, other) = (PhoneKey::generate(), PhoneKey::generate());
    let (host, relay, _) = paired(&key).await;
    let _up = host.up(limited(&relay.map, quick_checks())).await;
    let at = host.host(&[&relay.url]);
    let app = phone(&key);
    let link = app.reach(&at).await.expect("gets in");

    host.store_readable(false);
    let ended = timeout(PATIENCE, link.ended()).await;
    assert_eq!(ended.expect("is cut off"), Ended::ByHost);
    assert_eq!(app.reach(&at).await.err(), Some(ReachError::TryAgain));
    // Whoever cannot be looked up is no phone that the host knew.
    let stranger = phone(&other).reach(&at).await;
    assert_eq!(stranger.err(), Some(REFUSED));

    host.store_readable(true);
    app.reach(&at).await.expect("gets in again");
}

/// The same with a host key that cannot be used, which is said too, and never replaced.
#[tokio::test(flavor = "multi_thread")]
async fn while_the_host_key_cannot_be_used_phones_are_asked_to_try_again() {
    let key = PhoneKey::generate();
    let (host, relay, _) = paired(&key).await;
    let _up = host.up(limited(&relay.map, quick_checks())).await;
    let at = host.host(&[&relay.url]);
    let file = host.paths.phone_host_key();
    let whole = std::fs::read(&file).expect("reads");
    std::fs::write(&file, &whole[..7]).expect("cuts it short");
    host.stands(|now| matches!(now, PhoneConnection::HostKey(_)))
        .await;
    let app = phone(&key);
    assert_eq!(app.reach(&at).await.err(), Some(ReachError::TryAgain));
    let stranger = phone(&PhoneKey::generate()).reach(&at).await;
    assert_eq!(stranger.err(), Some(REFUSED));
    assert_eq!(std::fs::read(&file).expect("reads"), &whole[..7]);

    std::fs::write(&file, &whole).expect("puts it back");
    host.connected().await;
    app.reach(&at).await.expect("gets in again");
}

/// The app always speaks what this host does, so an app of another time is made here.
#[tokio::test(flavor = "multi_thread")]
async fn an_app_with_no_number_in_common_is_told_that_the_versions_do_not_fit() {
    let key = PhoneKey::generate();
    let (host, relay, _) = paired(&key).await;
    let _up = host.up(ways(&relay.map)).await;
    let newer = Answer {
        version: "99.0.0".to_owned(),
        speaks: vec![98, 99],
        picked: None,
    };
    let bold = Answer {
        picked: Some(99),
        ..newer.clone()
    };
    for (said, code) in [
        (newer.framed(), CloseCode::VersionsDoNotFit),
        (bold.framed(), CloseCode::VersionsDoNotFit),
        (frame::framed(b"no answer", 9), CloseCode::NotUnderstood),
        (Ok(vec![0xff; 4]), CloseCode::NotUnderstood),
    ] {
        let caller = raw(SecretKey::from_bytes(&key.to_bytes()), Some(&relay.map));
        let caller = opened(caller).await;
        let connection = caller.connect(through(&relay, host.id()), ALPN).await;
        let connection = connection.expect("connects");
        let ending = ending_of(&connection);
        let (mut to_host, _from_host) = connection.accept_bi().await.expect("a welcome");
        to_host.write_all(&said.expect("fits")).await.expect("says");
        assert_eq!(closed_with(ending).await, code);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_revoked_here_is_cut_off_at_once_and_no_other_is() {
    let (key, other) = (PhoneKey::generate(), PhoneKey::generate());
    let (host, relay, id) = paired(&key).await;
    host.pair(&other);
    let _up = host.up(limited(&relay.map, no_checks())).await;
    let at = host.host(&[&relay.url]);
    let (one, two) = (phone(&key), phone(&other));
    let revoked = one.reach(&at).await.expect("gets in");
    let stays = two.reach(&at).await.expect("gets in");

    host.core.pairing_revoke(id).expect("revokes");
    let ended = timeout(PATIENCE, revoked.ended()).await;
    assert_eq!(ended.expect("is cut off"), Ended::NotPaired);
    assert_eq!(one.reach(&at).await.err(), Some(ReachError::NotPaired));
    assert_eq!(stays.has_ended(), None);
}

/// The endpoint closes with the last phone, which has to hear why all the same.
#[tokio::test(flavor = "multi_thread")]
async fn the_only_phone_revoked_hears_that_it_is_not_paired() {
    let key = PhoneKey::generate();
    let (host, relay, id) = paired(&key).await;
    let _up = host.up(limited(&relay.map, no_checks())).await;
    let app = phone(&key);
    let link = app.reach(&host.host(&[&relay.url])).await.expect("gets in");
    host.core.pairing_revoke(id).expect("revokes");
    let ended = timeout(PATIENCE, link.ended()).await;
    assert_eq!(ended.expect("is cut off"), Ended::NotPaired);
    host.stands(|now| *now == PhoneConnection::Off).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_revoked_by_another_swarmed_is_cut_off_at_the_next_check() {
    let (key, other) = (PhoneKey::generate(), PhoneKey::generate());
    let (host, relay, id) = paired(&key).await;
    host.pair(&other);
    let _up = host.up(limited(&relay.map, quick_checks())).await;
    let app = phone(&key);
    let link = app.reach(&host.host(&[&relay.url])).await.expect("gets in");
    let elsewhere = core_on(&host.paths);
    elsewhere.pairing_revoke(id).expect("revokes");
    let ended = timeout(PATIENCE, link.ended()).await;
    assert_eq!(ended.expect("is cut off"), Ended::NotPaired);
}

#[tokio::test(flavor = "multi_thread")]
async fn turned_off_the_host_says_that_it_goes_and_the_pairing_stands() {
    let key = PhoneKey::generate();
    let (host, relay, id) = paired(&key).await;
    let _up = host.up(ways(&relay.map)).await;
    let app = phone(&key);
    let link = app.reach(&host.host(&[&relay.url])).await.expect("gets in");
    host.set(true, false);
    let ended = timeout(PATIENCE, link.ended()).await;
    assert_eq!(ended.expect("is cut off"), Ended::Going);
    assert!(host.seen(id), "it is still on the list");
}

/// Deleting the host key's file is how the user unpairs every phone at once. The phone that is in
/// does not hear that it is not paired: that is for good, and a file may only be away.
#[tokio::test(flavor = "multi_thread")]
async fn without_its_host_key_the_endpoint_closes_and_the_phones_are_off_the_list() {
    let key = PhoneKey::generate();
    let (host, relay, _) = paired(&key).await;
    let code = host.core.pairing_start().expect("a code").code;
    let (_, browser) = host.core.pairing_redeem(&code, "Laptop").expect("pairs");
    let _up = host.up(ways(&relay.map)).await;
    let old = host.host(&[&relay.url]);
    let app = phone(&key);
    let link = app.reach(&old).await.expect("gets in");

    std::fs::remove_file(host.paths.phone_host_key()).expect("deletes it");
    let ended = timeout(PATIENCE, link.ended()).await;
    assert_eq!(ended.expect("is cut off"), Ended::ByHost);
    host.stands(|now| *now == PhoneConnection::Off).await;
    let left = host.core.paired_devices().expect("lists");
    assert_eq!(
        left.iter().map(|device| device.id).collect::<Vec<_>>(),
        [browser.id]
    );

    // Paired anew it is another host, which the phone finds under its new ID.
    host.pair(&key);
    host.connected().await;
    let new = host.host(&[&relay.url]);
    assert_ne!(new, old);
    app.reach(&new).await.expect("gets in");
}

/// As while a backup is put back, or while the disk it is on is away.
#[tokio::test(flavor = "multi_thread")]
async fn a_host_key_that_is_gone_and_comes_back_brings_its_phones_back() {
    let key = PhoneKey::generate();
    let (host, relay, id) = paired(&key).await;
    let _up = host.up(limited(&relay.map, quick_checks())).await;
    let at = host.host(&[&relay.url]);
    let app = phone(&key);
    let file = host.paths.phone_host_key();
    let away = file.with_extension("away");

    // For a moment, which a check may see and a look need not.
    let link = app.reach(&at).await.expect("gets in");
    std::fs::rename(&file, &away).expect("takes it away");
    let ended = timeout(PATIENCE, link.ended()).await;
    assert_eq!(ended.expect("is cut off"), Ended::ByHost);
    std::fs::rename(&away, &file).expect("puts it back");
    let link = reached_soon(&app, &at).await;

    // For so long that the endpoint has closed.
    std::fs::rename(&file, &away).expect("takes it away");
    let ended = timeout(PATIENCE, link.ended()).await;
    assert_ne!(ended.expect("is cut off"), Ended::NotPaired);
    host.stands(|now| *now == PhoneConnection::Off).await;
    std::fs::rename(&away, &file).expect("puts it back");
    host.connected().await;
    reached_soon(&app, &at).await;
    assert!(host.seen(id), "it is the device it was");
}

/// The endpoint stays open until its next look, and says no more than it knows meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn while_its_host_key_is_away_a_known_phone_is_asked_to_try_again_and_a_stranger_refused() {
    let key = PhoneKey::generate();
    let (host, relay, _) = paired(&key).await;
    let _up = host.up(limited(&relay.map, no_checks())).await;
    let at = host.host(&[&relay.url]);
    let (app, stranger) = (phone(&key), phone(&PhoneKey::generate()));
    let file = host.paths.phone_host_key();
    let away = file.with_extension("away");
    let while_away = async || {
        std::fs::rename(&file, &away).expect("takes it away");
        let told = (app.reach(&at).await.err(), stranger.reach(&at).await.err());
        std::fs::rename(&away, &file).expect("puts it back");
        told
    };
    let mut told = while_away().await;
    // A look that came just then has closed the endpoint, so there was nobody to answer.
    while told != (Some(ReachError::TryAgain), Some(REFUSED)) {
        assert_ne!(told.0, Some(ReachError::NotPaired));
        host.connected().await;
        told = while_away().await;
    }
}

/// Another key in the file's place, without the way in closing in between.
#[tokio::test(flavor = "multi_thread")]
async fn with_another_host_key_the_endpoint_opens_again_under_it() {
    let key = PhoneKey::generate();
    let (host, relay, _) = paired(&key).await;
    let _up = host.up(ways(&relay.map)).await;
    let old = host.host(&[&relay.url]);
    let app = phone(&key);
    let link = app.reach(&old).await.expect("gets in");
    std::fs::remove_file(host.paths.phone_host_key()).expect("deletes it");
    host.pair(&key);
    let ended = timeout(PATIENCE, link.ended()).await;
    assert_eq!(ended.expect("is cut off"), Ended::ByHost);
    let new = host.host(&[&relay.url]);
    assert_ne!(new, old);
    reached_soon(&app, &new).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_with_too_many_connections_loses_its_oldest() {
    let key = PhoneKey::generate();
    let (host, relay, _) = paired(&key).await;
    let limits = Limits {
        of_one_phone: 2,
        ..no_checks()
    };
    let _up = host.up(limited(&relay.map, limits)).await;
    // The app has one connection at a time, so this is a caller of the tests' own, and one that
    // calls through the relay alone: a direct path would take its next call away from there.
    let caller = raw(SecretKey::from_bytes(&key.to_bytes()), Some(&relay.map));
    let caller = opened(caller.clear_ip_transports()).await;
    let again = async || welcomed(&caller, through(&relay, host.id())).await;
    let oldest = again().await;
    let ending = ending_of(&oldest);
    let newer = [again().await, again().await];
    assert_eq!(closed_with(ending).await, CloseCode::Done);
    assert_eq!(newer.map(|stays| stays.close_reason()), [None, None]);
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_room_for_one_more_a_paired_phone_is_asked_to_try_again() {
    let (key, other) = (PhoneKey::generate(), PhoneKey::generate());
    let (host, relay, _) = paired(&key).await;
    host.pair(&other);
    let limits = Limits {
        in_all: 1,
        ..no_checks()
    };
    let _up = host.up(limited(&relay.map, limits)).await;
    let at = host.host(&[&relay.url]);
    let (one, two) = (phone(&key), phone(&other));
    let link = one.reach(&at).await.expect("gets in");
    assert_eq!(two.reach(&at).await.err(), Some(ReachError::TryAgain));
    assert_eq!(link.has_ended(), None);

    // Its place is free again once it has gone.
    link.end();
    until("the first to be gone", || link.has_ended()).await;
    reached_soon(&two, &at).await;
}
