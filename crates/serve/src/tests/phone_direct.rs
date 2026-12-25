//! A connection begins at a relay, and goes on directly where it can: what a call straight to the
//! port gets, and what a phone that is in keeps when its relay goes away.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use iroh::endpoint::Connection;
use iroh::{EndpointAddr, SecretKey};
use swarmed_core::PhoneConnection;
use swarmed_phone::{PhoneKey, ReachError};
use swarmed_protocol::ALPN;
use tokio::net::UdpSocket;
use tokio::time::timeout;

use super::phone_world::{
    PATIENCE, Relay, Running, World, free_port, limited, no_checks, opened, phone, raw, relay, run,
    through, until, welcomed, world,
};
use crate::phone::{Limits, Ways};

/// How long a call straight to the port is tried: long enough for a caller to say its first words
/// more than once.
const TRIED: Duration = Duration::from_secs(3);

/// A host on a relay, listening at a port the test knows, with the phone of `key` paired.
struct Known {
    host: World,
    relay: Relay,
    port: SocketAddr,
    id: i64,
}

impl Known {
    async fn new(key: &PhoneKey) -> Self {
        let host = world();
        let id = host.pair(key);
        Self {
            host,
            relay: relay().await,
            port: (Ipv4Addr::LOCALHOST, free_port()).into(),
            id,
        }
    }

    async fn up(&self, limits: Limits) -> Running {
        let ways = limited(&self.relay.map, limits);
        let bind = Some(self.port);
        self.host.up(Ways { bind, ..ways }).await
    }

    fn at_relay(&self) -> EndpointAddr {
        through(&self.relay, self.host.id())
    }
}

/// A way to a UDP port that counts what goes to it and what comes back, as they pass.
struct Counted {
    at: SocketAddr,
    there: Arc<AtomicUsize>,
    back: Arc<AtomicUsize>,
    _passing: Running,
}

impl Counted {
    async fn to(port: SocketAddr) -> Self {
        let callers = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let callers = callers.expect("a port");
        let onward = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let onward = onward.expect("a port");
        onward.connect(port).await.expect("a way to the port");
        let (there, back) = (Arc::default(), Arc::default());
        Self {
            at: callers.local_addr().expect("an address"),
            there: Arc::clone(&there),
            back: Arc::clone(&back),
            _passing: run(passed(callers, onward, there, back)),
        }
    }

    /// How many packets went to the port, and how many came back.
    fn seen(&self) -> (usize, usize) {
        (
            self.there.load(Ordering::SeqCst),
            self.back.load(Ordering::SeqCst),
        )
    }
}

async fn passed(
    callers: UdpSocket,
    onward: UdpSocket,
    there: Arc<AtomicUsize>,
    back: Arc<AtomicUsize>,
) {
    let (mut said, mut answer) = (vec![0; 4096], vec![0; 4096]);
    let mut last = None;
    loop {
        tokio::select! {
            Ok((length, from)) = callers.recv_from(&mut said) => {
                there.fetch_add(1, Ordering::SeqCst);
                last = Some(from);
                onward.send(&said[..length]).await.ok();
            }
            Ok(length) = onward.recv(&mut answer) => {
                back.fetch_add(1, Ordering::SeqCst);
                let to = last.expect("an answer comes after a call");
                callers.send_to(&answer[..length], to).await.ok();
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_straight_to_the_port_gets_no_packet_back_and_takes_no_place() {
    let key = PhoneKey::generate();
    let known = Known::new(&key).await;
    let one_place = Limits {
        strangers: 1,
        named: 1,
        handshake: PATIENCE,
        ..no_checks()
    };
    let _up = known.up(one_place).await;
    for caller in [key.clone(), PhoneKey::generate()] {
        let way = Counted::to(known.port).await;
        let to_port = EndpointAddr::new(known.host.id()).with_ip_addr(way.at);
        let caller = opened(raw(SecretKey::from_bytes(&caller.to_bytes()), None)).await;
        let answered = timeout(TRIED, caller.connect(to_port, ALPN)).await;
        assert!(!matches!(answered, Ok(Ok(_))), "it was answered");
        let (there, back) = way.seen();
        assert!(there > 1, "it called {there} times");
        assert_eq!(back, 0, "packets came back");
    }
    assert!(!known.host.seen(known.id), "it counts as seen");

    // Both places are free: a stranger's, and the phone's own.
    let at = known.host.host(&[&known.relay.url]);
    let stranger = phone(&PhoneKey::generate()).reach(&at).await;
    assert_eq!(stranger.err(), Some(ReachError::NotPaired));
    phone(&key).reach(&at).await.expect("gets in");
}

/// iroh answers some packets that are no call by itself, such as one of a version of QUIC it does
/// not know, by naming those it does. That tells that something speaks QUIC there, and no more.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_port_does_answer_names_neither_the_host_nor_swarmed() {
    let known = Known::new(&PhoneKey::generate()).await;
    let _up = known.up(no_checks()).await;
    let way = Counted::to(known.port).await;
    let caller = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await;
    let caller = caller.expect("a port");

    // A long header, a version kept free for this, and two connection IDs of eight bytes.
    let mut packet = vec![0xc0, 0x1a, 0x2a, 0x3a, 0x4a, 8];
    packet.extend([1; 8]);
    packet.push(8);
    packet.extend([2; 8]);
    packet.resize(1200, 0);
    caller.send_to(&packet, way.at).await.expect("sends");
    let mut answer = vec![0; 4096];
    let answered = timeout(PATIENCE, caller.recv_from(&mut answer)).await;
    let (length, _) = answered.expect("in time").expect("an answer");
    // So the count sees an answer when there is one.
    assert_eq!(way.seen(), (1, 1));

    let answer = &answer[..length];
    let id = known.host.id();
    let holds = |what: &[u8]| answer.windows(what.len()).any(|part| part == what);
    assert!(!holds(id.as_bytes()), "it holds the host's ID");
    assert!(!holds(id.to_string().as_bytes()), "it holds the host's ID");
    assert!(!holds(ALPN), "it holds the name of the protocol");
}

/// Waits until `connection` goes directly.
async fn until_direct(connection: &Connection) {
    until("the direct path to be used", || {
        let paths = connection.paths();
        let direct = paths.iter().any(|path| path.is_ip() && path.is_selected());
        direct.then_some(())
    })
    .await;
}

/// On the same network, the relay is only where the two meet.
#[tokio::test(flavor = "multi_thread")]
async fn a_connection_that_began_at_the_relay_goes_on_directly_and_stays_without_it() {
    let key = PhoneKey::generate();
    let known = Known::new(&key).await;
    let _up = known.up(no_checks()).await;
    let caller = raw(
        SecretKey::from_bytes(&key.to_bytes()),
        Some(&known.relay.map),
    );
    let caller = opened(caller).await;
    let connection = welcomed(&caller, known.at_relay()).await;
    until_direct(&connection).await;

    let Known { host, relay, .. } = known;
    relay.stop().await;
    host.stands(|now| matches!(now, PhoneConnection::NoRelay { .. }))
        .await;
    // With the relay gone, whatever still comes from the host comes directly.
    let heard = || connection.stats().udp_rx.datagrams;
    let before = heard();
    until("the host to be heard", || (heard() > before).then_some(())).await;
    assert_eq!(connection.close_reason(), None);
}

/// The phone knows the host's address then, and calls there too, which is not answered. It is
/// welcomed through the relay, and goes on directly once iroh looks for a way again: it does so
/// every five seconds at most.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_was_connected_directly_gets_in_again_and_is_direct_again() {
    let key = PhoneKey::generate();
    let known = Known::new(&key).await;
    let _up = known.up(no_checks()).await;
    let caller = raw(
        SecretKey::from_bytes(&key.to_bytes()),
        Some(&known.relay.map),
    );
    let caller = opened(caller).await;
    for _ in 0..2 {
        let connection = welcomed(&caller, known.at_relay()).await;
        until_direct(&connection).await;
        connection.close(0_u32.into(), b"");
    }
}

/// As an app does that comes back and does not know yet whether its connection still stands. The
/// phone ends that one first: beside it, its call would go straight to the port alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_gets_in_again_while_its_direct_connection_is_open() {
    let key = PhoneKey::generate();
    let known = Known::new(&key).await;
    let _up = known.up(no_checks()).await;
    let at = known.host.host(&[&known.relay.url]);
    let app = phone(&key);
    let mut links = vec![app.reach(&at).await.expect("gets in")];
    for _ in 0..3 {
        // The app does not show its paths: on loopback the direct one opens within milliseconds.
        tokio::time::sleep(Duration::from_millis(500)).await;
        links.push(app.reach(&at).await.expect("gets in again"));
    }
    let newest = links.pop().expect("four");
    assert_eq!(newest.has_ended(), None);
}
