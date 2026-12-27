//! What the host's endpoint leaves out of what iroh does by itself. Each time beside an endpoint
//! that does it, which shows that the test would see it.

use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use iroh::address_lookup::MemoryLookup;
use iroh::defaults::{DEFAULT_RELAY_QUIC_PORT, prod};
use iroh::dns::{DnsResolver, NameserverConfig};
use iroh::{Endpoint, NetReportConfig, RelayMap, RelayUrl, SecretKey};
use swarmed_core::PHONE_RELAYS;
use swarmed_phone::PhoneKey;
use tokio::net::UdpSocket;

use super::phone_world::{Http, Running, StandIn, opened, raw, run, until, ways, world};
use crate::phone::{Nameservers, Ways, open, open_to_prove, relay_map};

/// How long after iroh's default did a thing ours has to have not done it.
const A_WHILE: Duration = Duration::from_secs(2);

/// The endpoints this host opens: its own, as the loop opens it, and the one that proves other relays
/// (`moving.rs`).
async fn ours(own: &Ways, proves: &Ways) -> [Endpoint; 2] {
    let host = world();
    host.pair(&PhoneKey::generate());
    let key = host.core.phone_host_key().expect("reads").expect("a key");
    let relays = |ways| relay_map(&host.core.phone_relays(), ways).expect("are here");
    [
        open(&key, &relays(own), own).await.expect("opens"),
        open_to_prove(&relays(proves), proves).await.expect("opens"),
    ]
}

/// The core knows nothing of iroh, so its list is written out there.
#[test]
fn the_relays_are_irohs_own_with_address_discovery_at_irohs_port() {
    let irohs = prod::default_relay_map();
    let urls: BTreeSet<RelayUrl> = irohs.urls::<BTreeSet<_>>();
    let ours: Result<BTreeSet<RelayUrl>, _> = PHONE_RELAYS.iter().map(|url| url.parse()).collect();
    assert_eq!(ours.expect("are addresses"), urls);

    // How the endpoint makes its relays of the addresses alone.
    let made: RelayMap = urls.into_iter().collect();
    let ports = |map: &RelayMap| -> BTreeSet<Option<u16>> {
        let relays = map.relays::<Vec<_>>();
        relays
            .iter()
            .map(|relay| relay.quic.as_ref().map(|quic| quic.port))
            .collect()
    };
    assert_eq!(
        ports(&made),
        BTreeSet::from([Some(DEFAULT_RELAY_QUIC_PORT)])
    );
    assert_eq!(ports(&made), ports(&irohs));
}

/// iroh asks for a page of the relay's over plain HTTP, to find a network that wants a login.
#[tokio::test(flavor = "multi_thread")]
async fn no_relay_is_asked_for_a_page_over_plain_http() {
    let relay = StandIn::new().await;
    let seen = || Http::answering("502 Bad Gateway");
    let seen_of_default = seen().await;
    let seen_of_ours = [seen().await, seen().await];
    let by_default = raw(SecretKey::generate(), Some(&relay.map))
        .net_report_config(NetReportConfig::default())
        .proxy_url((*seen_of_default.url).clone());
    let _default = opened(by_default).await;
    let [own, proves] = seen_of_ours.each_ref().map(|seen| Ways {
        proxy: Some(seen.url.clone()),
        ..ways(&relay.map)
    });
    let _ours = ours(&own, &proves).await;

    let page = |asked: &[String]| asked.iter().any(|line| line.contains("/generate_204"));
    until("iroh's default to ask for the page", || {
        page(&seen_of_default.asked()).then_some(())
    })
    .await;
    tokio::time::sleep(A_WHILE).await;
    for asked in seen_of_ours.map(|seen| seen.asked()) {
        assert!(!asked.is_empty(), "one of ours never came to the relay");
        assert!(
            asked.iter().all(|line| line.starts_with("CONNECT ")),
            "ours asked for more than a connection: {asked:?}"
        );
    }
}

/// A nameserver on loopback that counts who asks, and always fails.
struct Failing {
    config: NameserverConfig,
    asked: Arc<AtomicUsize>,
    _running: Running,
}

impl Failing {
    async fn new() -> Self {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let socket = socket.expect("a port");
        let port = socket.local_addr().expect("an address").port();
        let asked = Arc::default();
        Self {
            config: NameserverConfig::udp(Ipv4Addr::LOCALHOST.into()).with_port(port),
            asked: Arc::clone(&asked),
            _running: run(failed(socket, asked)),
        }
    }

    fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

async fn failed(socket: UdpSocket, asked: Arc<AtomicUsize>) {
    let mut packet = [0; 512];
    while let Ok((length, from)) = socket.recv_from(&mut packet).await {
        asked.fetch_add(1, Ordering::SeqCst);
        // The question back, marked as an answer (QR) that says "server failure" (RCODE 2).
        packet[2] |= 0x80;
        packet[3] = (packet[3] & 0xf0) | 2;
        socket.send_to(&packet[..length], from).await.ok();
    }
}

/// iroh asks public nameservers, Google's among them, once the system's fail.
#[tokio::test(flavor = "multi_thread")]
async fn public_nameservers_are_never_asked() {
    let by_name: RelayUrl = "https://relay.test".parse().expect("an address");
    let relays = RelayMap::from(by_name);
    let (system, public) = (Failing::new().await, Failing::new().await);
    let ours_system = [Failing::new().await, Failing::new().await];
    let ours_public = Failing::new().await;
    let names = DnsResolver::builder()
        .add_nameserver_config(system.config.clone())
        .fallback_nameserver_configs([public.config.clone()]);
    let by_default = raw(SecretKey::generate(), Some(&relays)).dns_resolver(names.build());
    let _default = opened(by_default).await;
    let [own, proves] = ours_system.each_ref().map(|system| Ways {
        nameservers: Some(Nameservers {
            system: vec![system.config.clone()],
            public: vec![ours_public.config.clone()],
        }),
        ..ways(&relays)
    });
    let _ours = ours(&own, &proves).await;

    until("iroh's default to ask the public one", || {
        (public.asked() > 0).then_some(())
    })
    .await;
    until("each of ours to ask the system's", || {
        let all = ours_system.iter().all(|system| system.asked() > 0);
        all.then_some(())
    })
    .await;
    tokio::time::sleep(A_WHILE).await;
    assert_eq!(ours_public.asked(), 0);
}

/// A lookup is what finds hosts by their ID, and what publishes where this one is.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_publishes_where_the_host_is() {
    let relay = StandIn::new().await;
    let ways = ways(&relay.map);
    for ours in ours(&ways, &ways).await {
        assert!(ours.address_lookup().expect("is open").is_empty());
    }

    let with_one = raw(SecretKey::generate(), None).address_lookup(MemoryLookup::new());
    let with_one = opened(with_one).await;
    assert!(!with_one.address_lookup().expect("is open").is_empty());
}

/// It is there to be taken by a relay, and for nothing else.
#[tokio::test(flavor = "multi_thread")]
async fn the_endpoint_that_proves_other_relays_sends_nothing_over_udp_and_has_a_key_of_its_own() {
    let (relay, of_own) = (StandIn::new().await, StandIn::new().await);
    let [own, proves] = ours(&ways(&of_own.map), &ways(&relay.map)).await;
    assert_ne!(own.id(), proves.id());
    assert!(proves.bound_sockets().is_empty(), "it has a port");
    until("the host's own to look for its address", || {
        (of_own.seen().1 > 0).then_some(())
    })
    .await;
    until("the other to come to the relay", || {
        (relay.seen().0 > 0).then_some(())
    })
    .await;
    tokio::time::sleep(A_WHILE).await;
    assert_eq!(relay.seen().1, 0);
}

/// Neither the default list nor one of the user's is ever gone by in a test, whatever it forgot.
#[test]
fn no_test_reaches_a_relay_that_is_not_on_this_computer() {
    let defaults = PHONE_RELAYS.map(String::from);
    let named = ["https://relay.example/".to_string()];
    let here = ["https://127.0.0.1:1/".to_string()];
    let forgets = Ways::default();
    for elsewhere in [&defaults[..], &named] {
        relay_map(elsewhere, &forgets).expect_err("is elsewhere");
        assert!(!relay_map(&here, &forgets).expect("is here").is_empty());
    }
}
