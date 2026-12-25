//! Which relay the host is found at, and what is said when none takes it.

use swarmed_core::PhoneConnection;
use swarmed_phone::PhoneKey;

use super::phone_world::{Http, World, phone, relay, ways, world};

/// A host with a phone of `key` paired.
fn paired(key: &PhoneKey) -> World {
    let host = world();
    host.pair(key);
    host
}

/// A phone knows all of a host's relays, and the host is at whichever is nearest to it.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_knows_several_relays_finds_the_host_at_the_one_it_is_on() {
    let key = PhoneKey::generate();
    let host = paired(&key);
    let (here, elsewhere) = (relay().await, relay().await);
    let _up = host.up(ways(&here.map)).await;
    let orders = [[&here.url, &elsewhere.url], [&elsewhere.url, &here.url]];
    for relays in orders {
        let app = phone(&key);
        app.reach(&host.host(&relays)).await.expect("gets in");
        app.close().await;
    }

    // The other one no longer runs at all.
    let gone = elsewhere.url.clone();
    elsewhere.stop().await;
    for relays in [[&here.url, &gone], [&gone, &here.url]] {
        let app = phone(&key);
        app.reach(&host.host(&relays)).await.expect("gets in");
        app.close().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_relay_that_takes_no_version_of_this_iroh_is_told_apart() {
    let host = paired(&PhoneKey::generate());
    let old = Http::answering("426 Upgrade Required").await;
    let _follows = host.follow(ways(&old.url.clone().into()));
    let stands = host.stands(|now| matches!(now, PhoneConnection::RelayRefuses { .. }));
    let PhoneConnection::RelayRefuses { since, relay } = stands.await else {
        unreachable!("waited for it");
    };
    assert!(since > 0);
    assert_eq!(relay, old.url.to_string());
}

#[tokio::test(flavor = "multi_thread")]
async fn once_its_relay_has_gone_it_says_so_and_since_when() {
    let host = paired(&PhoneKey::generate());
    let relay = relay().await;
    let _up = host.up(ways(&relay.map)).await;
    let url = relay.url.clone();
    relay.stop().await;
    let stands = host.stands(|now| matches!(now, PhoneConnection::NoRelay { .. }));
    let PhoneConnection::NoRelay { since, why } = stands.await else {
        unreachable!("waited for it");
    };
    assert!(since > 0);
    // iroh's own words for it would name addresses, this machine's among them.
    assert_eq!(why, format!("the relay {url} could not be reached"));
}
