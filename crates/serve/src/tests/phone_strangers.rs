//! What callers who are not paired can do: hold the few places all share, for a short time, and keep
//! no paired phone out. A stranger does not even get that far: its call is refused. A phone the
//! user revoked is taken, since it has to hear that, so it stands for them all here.
//!
//! A caller that never finishes its handshake is one whose way back is shut ([`Valve`]): what it
//! says reaches the host, and what the host answers never reaches it.

use std::time::{Duration, Instant};

use iroh::endpoint::{ConnectOptions, Connection};
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey};
use swarmed_phone::{Ended, PhoneKey, ReachError};
use swarmed_protocol::{ALPN, CloseCode};
use tokio::time::{sleep, timeout};

use super::phone_world::{
    Heard, PATIENCE, REFUSED, Relay, Running, Valve, World, behind, closed_with, core_on,
    ending_of, limited, no_checks, opened, phone, raw, reached_soon, relay, run, through, until,
    until_told, welcomed, world,
};
use crate::phone::{Limits, proven};

/// One place for all to share, held for longer than a test takes.
fn one_place() -> Limits {
    Limits {
        shared: 1,
        handshake: PATIENCE,
        meeting: PATIENCE,
        ..no_checks()
    }
}

/// The key as iroh has it.
fn secret(key: &PhoneKey) -> SecretKey {
    SecretKey::from_bytes(&key.to_bytes())
}

/// A host on a relay with the phone of `key` paired, and a valve to that relay.
async fn paired(key: &PhoneKey) -> (World, Relay, Valve) {
    let host = world();
    host.pair(key);
    (host, relay().await, Valve::new().await)
}

/// Calls and never gets an answer, for as long as this is held.
fn stalled(caller: Endpoint, host: EndpointAddr) -> Running {
    run(async move {
        let _answered = caller.connect(host, ALPN).await;
        std::future::pending::<()>().await;
    })
}

/// Has the first of two revoked phones hold a shared place, until the other is refused for want of
/// one.
///
/// They are revoked before the host is up: that asks for a check, which no test here waits for.
async fn held(host: &World, relay: &Relay, valve: &Valve, revoked: &[PhoneKey; 2]) -> Running {
    let caller = behind(valve, relay, secret(&revoked[0])).await;
    valve.turn(false);
    let held = stalled(caller, through(relay, host.id()));
    let at = host.host(&[&relay.url]);
    until_told(&phone(&revoked[1]), &at, &REFUSED).await;
    held
}

/// A caller of the tests' own, with an address that counts what comes to it.
async fn counted(key: SecretKey, relay: &Relay) -> (Endpoint, Heard) {
    let heard = Heard::new().await;
    let caller = raw(key, Some(&relay.map)).external_addr(heard.at);
    (opened(caller).await, heard)
}

/// A paired phone is reached directly at such an address, so the count sees a packet when there is
/// one.
#[tokio::test(flavor = "multi_thread")]
async fn a_stranger_never_becomes_a_connection_and_no_packet_goes_to_its_address() {
    let key = PhoneKey::generate();
    let (host, relay, _) = paired(&key).await;
    let _up = host.up(limited(&relay.map, no_checks())).await;
    let at = through(&relay, host.id());

    let (stranger, no_packets) = counted(SecretKey::generate(), &relay).await;
    let connection = stranger.connect(at.clone(), ALPN).await;
    assert!(connection.is_err(), "it is connected");
    let (app, packets) = counted(secret(&key), &relay).await;
    let _connection = welcomed(&app, at).await;
    let one = || (packets.packets() > 0).then_some(());
    until("a packet to the paired phone", one).await;
    assert_eq!(no_packets.packets(), 0);
}

/// So that strangers have the store looked into only so often.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_stranger_keeps_its_place_for_a_moment_and_nobody_is_looked_up_without_one() {
    let (host, relay, _) = paired(&PhoneKey::generate()).await;
    let limits = Limits {
        refused: Duration::from_secs(1),
        ..one_place()
    };
    let _up = host.up(limited(&relay.map, limits)).await;
    let at = host.host(&[&relay.url]);
    let revoked = phone(&host.revoked());
    let stranger = phone(&PhoneKey::generate());
    let since = Instant::now();
    assert_eq!(stranger.reach(&at).await.err(), Some(REFUSED));
    // Looked up, it would hear that it is not paired.
    until_told(&revoked, &at, &ReachError::NotPaired).await;
    assert!(since.elapsed() >= limits.refused, "{since:?}");
}

/// Takes the next call to `host`, which a relay said was from `named`.
async fn taken(host: &Endpoint, named: EndpointId) -> Option<Connection> {
    let call = host.accept().await.expect("a call");
    proven(call.accept().expect("begins"), named, PATIENCE).await
}

/// The relay names a caller before it has proven anything. One that names somebody else gives
/// away that phone's place, and nothing more.
#[tokio::test(flavor = "multi_thread")]
async fn who_proves_another_key_than_the_relay_named_is_closed_without_a_word() {
    let of_host = raw(SecretKey::generate(), None).alpns(vec![ALPN.to_vec()]);
    let host = opened(of_host).await;
    let app = opened(raw(SecretKey::generate(), None)).await;
    let port = host.bound_sockets().into_iter().next().expect("a port");
    let call = || app.connect(EndpointAddr::new(host.id()).with_ip_addr(port), ALPN);

    let (met, _connection) = tokio::join!(taken(&host, app.id()), call());
    assert!(met.is_some(), "it proved the key it was named by");

    let other = SecretKey::generate().public();
    let (met, connection) = tokio::join!(taken(&host, other), call());
    assert!(met.is_none(), "it was taken for the other");
    let connection = connection.expect("the host proves itself first");
    let ending = ending_of(&connection);
    assert_eq!(closed_with(ending).await, CloseCode::NotUnderstood);
    assert!(connection.accept_bi().await.is_err(), "a word came");
}

#[tokio::test(flavor = "multi_thread")]
async fn those_who_hold_every_place_that_is_shared_keep_no_paired_phone_out() {
    let key = PhoneKey::generate();
    let (host, relay, valve) = paired(&key).await;
    let revoked = [host.revoked(), host.revoked()];
    let _up = host.up(limited(&relay.map, one_place())).await;
    let at = host.host(&[&relay.url]);
    let _held = held(&host, &relay, &valve, &revoked).await;

    let app = phone(&key);
    let link = app.reach(&at).await.expect("gets in");
    assert_eq!(phone(&revoked[1]).reach(&at).await.err(), Some(REFUSED));
    assert_eq!(link.has_ended(), None);
}

/// It shares a place at its first call, and that asks for a check.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_another_swarmed_paired_has_places_of_its_own_from_its_first_call_on() {
    let (host, relay, valve) = paired(&PhoneKey::generate()).await;
    let revoked = [host.revoked(), host.revoked()];
    let _up = host.up(limited(&relay.map, one_place())).await;
    let at = host.host(&[&relay.url]);
    let key = PhoneKey::generate();
    let paired = core_on(&host.paths).phone_app_add("Phone", &key.public());
    paired.expect("pairs");
    let app = phone(&key);
    app.reach(&at).await.expect("gets in");
    let _held = held(&host, &relay, &valve, &revoked).await;
    reached_soon(&app, &at).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn who_never_finishes_its_handshake_is_gone_after_its_time() {
    let (host, relay, valve) = paired(&PhoneKey::generate()).await;
    let limits = Limits {
        handshake: Duration::from_secs(1),
        ..one_place()
    };
    let revoked = [host.revoked(), host.revoked()];
    let _up = host.up(limited(&relay.map, limits)).await;
    let _held = held(&host, &relay, &valve, &revoked).await;

    // It goes on trying, so another may have to try twice.
    let since = Instant::now();
    let at = host.host(&[&relay.url]);
    until_told(&phone(&revoked[1]), &at, &ReachError::NotPaired).await;
    assert!(since.elapsed() < PATIENCE / 2, "{since:?}");
}

/// On a slow network a phone may need longer than anybody else is given. The place is its own.
#[tokio::test(flavor = "multi_thread")]
async fn a_paired_phone_has_longer_to_finish_its_handshake_than_anybody_else() {
    let key = PhoneKey::generate();
    let (host, relay, valve) = paired(&key).await;
    let limits = Limits {
        shared: 0,
        handshake: Duration::from_millis(500),
        ..one_place()
    };
    let _up = host.up(limited(&relay.map, limits)).await;
    let caller = behind(&valve, &relay, secret(&key)).await;
    valve.turn(false);
    let slow = async {
        sleep(limits.handshake * 3).await;
        valve.turn(true);
    };
    let (connection, ()) = tokio::join!(welcomed(&caller, through(&relay, host.id())), slow);
    assert_eq!(connection.close_reason(), None);
}

/// What a check cannot read says nothing about whose the places are.
#[tokio::test(flavor = "multi_thread")]
async fn a_check_that_cannot_read_the_phones_leaves_them_their_places() {
    let key = PhoneKey::generate();
    let (host, relay, _) = paired(&key).await;
    let limits = Limits {
        shared: 0,
        check_every: Duration::from_millis(200),
        ..one_place()
    };
    let _up = host.up(limited(&relay.map, limits)).await;
    let at = host.host(&[&relay.url]);
    let app = phone(&key);
    let link = app.reach(&at).await.expect("gets in");
    host.store_readable(false);
    // Cut off by a check, so one has come that could not read them.
    let ended = timeout(PATIENCE, link.ended()).await;
    assert_eq!(ended.expect("is cut off"), Ended::ByHost);
    // Without a place of its own it would be refused.
    assert_eq!(app.reach(&at).await.err(), Some(ReachError::TryAgain));
}

/// Connects as a caller of the tests' own, and does nothing on the connection.
async fn connected(host: &World, relay: &Relay, key: SecretKey) -> (Endpoint, Connection) {
    let caller = opened(raw(key, Some(&relay.map))).await;
    let connection = caller.connect(through(relay, host.id()), ALPN).await;
    (caller, connection.expect("connects"))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_phone_may_open_no_stream_and_is_closed_when_it_does_not_go() {
    let (host, relay, _) = paired(&PhoneKey::generate()).await;
    let _up = host.up(limited(&relay.map, no_checks())).await;
    let (_caller, connection) = connected(&host, &relay, secret(&host.revoked())).await;
    let ending = ending_of(&connection);
    let since = Instant::now();
    let streams = async { tokio::join!(connection.open_bi(), connection.open_uni()) };
    let (both_ways, one_way) = timeout(PATIENCE, streams).await.expect("ends");
    assert!(both_ways.is_err() && one_way.is_err(), "a stream opened");
    assert_eq!(connection.max_datagram_size(), None);
    assert_eq!(closed_with(ending).await, CloseCode::NotPaired);
    assert!(since.elapsed() < Duration::from_secs(3), "{since:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paired_phone_that_never_answers_is_closed_after_its_time() {
    let key = PhoneKey::generate();
    let (host, relay, _) = paired(&key).await;
    let limits = Limits {
        meeting: Duration::from_secs(1),
        ..no_checks()
    };
    let _up = host.up(limited(&relay.map, limits)).await;
    let (_caller, connection) = connected(&host, &relay, secret(&key)).await;
    let ending = ending_of(&connection);
    assert_eq!(closed_with(ending).await, CloseCode::NotUnderstood);
}

/// Early data can be recorded and sent again by anyone, and comes before the caller has proven
/// its key. iroh lets a caller that was here before send it.
#[tokio::test(flavor = "multi_thread")]
async fn a_caller_with_early_data_is_nobody_until_its_handshake_is_through() {
    let other = PhoneKey::generate();
    let (host, relay, valve) = paired(&other).await;
    let _up = host.up(limited(&relay.map, one_place())).await;
    let key = host.revoked();
    let caller = behind(&valve, &relay, secret(&key)).await;
    let at = through(&relay, host.id());

    // Once here while it was revoked, which leaves it what early data needs.
    let first = caller.connect(at.clone(), ALPN).await.expect("connects");
    assert_eq!(closed_with(ending_of(&first)).await, CloseCode::NotPaired);
    let id = host.pair(&key);

    valve.turn(false);
    let options = ConnectOptions::default();
    let again = caller.connect_with_opts(at, ALPN, options).await;
    #[expect(
        clippy::disallowed_methods,
        reason = "what the app never does, to see that the host does not answer to it"
    )]
    let early = again.expect("calls").into_0rtt();
    let early = early.expect("may send early data");
    sleep(Duration::from_secs(1)).await;
    assert!(!host.seen(id), "it counts as seen");
    let app = phone(&other);
    app.reach(&host.host(&[&relay.url])).await.expect("gets in");

    // The same call was there all the time: with the way back open it is through, and only now
    // seen.
    valve.turn(true);
    let through = timeout(PATIENCE, early.handshake_completed()).await;
    through.expect("in time").expect("finishes its handshake");
    until("it to be seen", || host.seen(id).then_some(())).await;
}
