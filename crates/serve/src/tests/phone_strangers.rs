//! What callers nobody knows can do: hold the few places strangers have, for a short time, and
//! keep no paired phone out.
//!
//! A caller that never finishes its handshake is one whose way back is shut ([`Valve`]): what it
//! says reaches the host, and what the host answers never reaches it.

use std::time::{Duration, Instant};

use iroh::endpoint::{ConnectOptions, Connection};
use iroh::{Endpoint, EndpointAddr, SecretKey};
use swarmed_phone::{Ended, Host, Phone, PhoneKey, ReachError, Unreached};
use swarmed_protocol::{ALPN, CloseCode};
use tokio::time::timeout;

use super::phone_world::{
    PATIENCE, Relay, Running, Valve, World, behind, closed_with, limited, no_checks, opened, phone,
    raw, relay, run, through, until, welcomed, world,
};
use crate::phone::Limits;

/// One place for all strangers, held for longer than a test takes.
fn one_place() -> Limits {
    Limits {
        strangers: 1,
        handshake: PATIENCE,
        meeting: PATIENCE,
        ..no_checks()
    }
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

/// Waits until a stranger's call ends with `wanted`.
async fn until_told(stranger: &Phone, host: &Host, wanted: &ReachError) {
    let enough = Instant::now() + PATIENCE;
    while stranger.reach(host).await.err().as_ref() != Some(wanted) {
        assert!(Instant::now() < enough, "never told {wanted}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// What a caller sees that is turned away for want of a place.
const NO_PLACE: ReachError = ReachError::NotReached(Unreached::Refused);

#[tokio::test(flavor = "multi_thread")]
async fn strangers_who_hold_every_place_of_theirs_keep_no_paired_phone_out() {
    let key = PhoneKey::generate();
    let (host, relay, valve) = paired(&key).await;
    let _up = host.up(limited(&relay.map, one_place())).await;
    let at = host.host(&[&relay.url]);
    let caller = behind(&valve, &relay, SecretKey::generate()).await;
    valve.turn(false);
    let _held = stalled(caller, through(&relay, host.id()));
    let stranger = phone(&PhoneKey::generate());
    until_told(&stranger, &at, &NO_PLACE).await;

    let app = phone(&key);
    let link = app.reach(&at).await.expect("gets in");
    assert_eq!(stranger.reach(&at).await.err(), Some(NO_PLACE));
    assert_eq!(link.has_ended(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn who_never_finishes_its_handshake_is_gone_after_its_time() {
    let (host, relay, valve) = paired(&PhoneKey::generate()).await;
    let limits = Limits {
        handshake: Duration::from_secs(1),
        ..one_place()
    };
    let _up = host.up(limited(&relay.map, limits)).await;
    let at = host.host(&[&relay.url]);
    let caller = behind(&valve, &relay, SecretKey::generate()).await;
    valve.turn(false);
    let _held = stalled(caller, through(&relay, host.id()));
    let stranger = phone(&PhoneKey::generate());
    until_told(&stranger, &at, &NO_PLACE).await;

    // It goes on trying, so another stranger may have to try twice.
    let since = Instant::now();
    until_told(&stranger, &at, &ReachError::NotPaired).await;
    assert!(since.elapsed() < PATIENCE / 2, "{since:?}");
}

/// On a slow network a phone may need longer than a stranger is given. The place is its own.
#[tokio::test(flavor = "multi_thread")]
async fn a_paired_phone_has_longer_to_finish_its_handshake_than_a_stranger() {
    let key = PhoneKey::generate();
    let (host, relay, valve) = paired(&key).await;
    let limits = Limits {
        strangers: 0,
        handshake: Duration::from_millis(500),
        ..one_place()
    };
    let _up = host.up(limited(&relay.map, limits)).await;
    let caller = behind(&valve, &relay, SecretKey::from_bytes(&key.to_bytes())).await;
    valve.turn(false);
    let slow = async {
        tokio::time::sleep(limits.handshake * 3).await;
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
        strangers: 0,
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
    // Without a place it would not hear a word.
    assert_eq!(app.reach(&at).await.err(), Some(ReachError::TryAgain));
}

/// Connects as a caller of the tests' own, and does nothing on the connection.
async fn connected(host: &World, relay: &Relay, key: SecretKey) -> (Endpoint, Connection) {
    let caller = opened(raw(key, Some(&relay.map))).await;
    let connection = caller.connect(through(relay, host.id()), ALPN).await;
    (caller, connection.expect("connects"))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stranger_may_open_no_stream_and_is_closed_when_it_does_not_go() {
    let (host, relay, _) = paired(&PhoneKey::generate()).await;
    let _up = host.up(limited(&relay.map, no_checks())).await;
    let (_caller, connection) = connected(&host, &relay, SecretKey::generate()).await;
    let since = Instant::now();
    let streams = async { tokio::join!(connection.open_bi(), connection.open_uni()) };
    let (both_ways, one_way) = timeout(PATIENCE, streams).await.expect("ends");
    assert!(both_ways.is_err() && one_way.is_err(), "a stream opened");
    assert_eq!(connection.max_datagram_size(), None);
    assert_eq!(closed_with(&connection).await, CloseCode::NotPaired);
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
    let (_caller, connection) =
        connected(&host, &relay, SecretKey::from_bytes(&key.to_bytes())).await;
    assert_eq!(closed_with(&connection).await, CloseCode::NotUnderstood);
}

/// Early data can be recorded and sent again by anyone, and comes before the caller has proven
/// its key. iroh lets a caller that was here before send it.
#[tokio::test(flavor = "multi_thread")]
async fn a_caller_with_early_data_is_nobody_until_its_handshake_is_through() {
    let (key, other) = (PhoneKey::generate(), PhoneKey::generate());
    let (host, relay, valve) = paired(&other).await;
    let _up = host.up(limited(&relay.map, one_place())).await;
    let caller = behind(&valve, &relay, SecretKey::from_bytes(&key.to_bytes())).await;
    let at = through(&relay, host.id());

    // Once here before it was paired, which leaves it what early data needs.
    let first = caller.connect(at.clone(), ALPN).await.expect("connects");
    assert_eq!(closed_with(&first).await, CloseCode::NotPaired);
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
    tokio::time::sleep(Duration::from_secs(1)).await;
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
