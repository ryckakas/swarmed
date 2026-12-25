//! Off means off: while the way in for phones is not wanted, nothing leaves the machine and no
//! port opens. Seen from outside, through the loop `follow_remote` runs, and not by reading a
//! setting back.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use swarmed_core::PhoneConnection;
use swarmed_phone::PhoneKey;

use super::phone_world::{
    Running, StandIn, World, core_on, free_port, port_is_free, until, ways, world,
    world_beside_the_house,
};
use crate::LOOK_EVERY;
use crate::phone::Ways;

/// A host with one thing missing, and what makes up for it.
struct Case {
    what: &'static str,
    host: World,
    mend: fn(&World),
}

/// A host with everything on and a phone paired.
fn all_on() -> World {
    let host = world();
    host.pair(&PhoneKey::generate());
    host
}

/// Everything the way in needs, each time without one of them.
fn cases() -> Vec<Case> {
    let phone_off = all_on();
    phone_off.set(true, false);
    let access_off = all_on();
    access_off.set(false, true);
    let guest = world_beside_the_house();
    guest.set(true, true);
    guest.pair(&PhoneKey::generate());
    let broken = all_on();
    broken.store_readable(false);
    vec![
        Case {
            what: "the phone app is off",
            host: phone_off,
            mend: |host| host.set(true, true),
        },
        Case {
            what: "nobody is paired",
            host: world(),
            mend: |host| {
                host.pair(&PhoneKey::generate());
            },
        },
        Case {
            what: "remote access is off",
            host: access_off,
            mend: |host| host.set(true, true),
        },
        Case {
            what: "another Swarmed keeps house",
            host: guest,
            mend: |host| {
                host.core.arrive().expect("arrives");
            },
        },
        Case {
            what: "the store cannot be read",
            host: broken,
            mend: |host| host.store_readable(true),
        },
    ]
}

/// A case with its loop running, a stand-in for its relay, and the port its endpoint would have.
struct Tried {
    case: Case,
    relay: StandIn,
    port: u16,
    _running: Running,
}

async fn tried(case: Case) -> Tried {
    let relay = StandIn::new().await;
    let port = free_port();
    Tried {
        _running: case.host.follow(at(&relay, port)),
        case,
        relay,
        port,
    }
}

/// How the endpoint opens at `port`, with `relay` for its relay.
fn at(relay: &StandIn, port: u16) -> Ways {
    let mut ways = ways(&relay.map);
    ways.bind = Some((Ipv4Addr::LOCALHOST, port).into());
    ways
}

impl Tried {
    /// Waits until its relay has seen a connection and a packet, and its port is taken.
    async fn seen(&self) {
        let what = self.case.what;
        until(&format!("both to be seen, once not: {what}"), || {
            let (connections, packets) = self.relay.seen();
            (connections > 0 && packets > 0).then_some(())
        })
        .await;
        assert!(!port_is_free(self.port), "{what}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_sent_and_no_port_opens_while_any_one_thing_is_missing() {
    let cases = cases();
    let guest = cases.iter().find(|case| !case.host.core.house_here());
    let house = Arc::new(core_on(&guest.expect("one is no house").host.paths));
    house.arrive().expect("arrives");
    let mut all = Vec::new();
    for case in cases {
        all.push(tried(case).await);
    }

    // The first look is at once, and one more follows within this.
    tokio::time::sleep(LOOK_EVERY + Duration::from_millis(500)).await;
    for tried in &all {
        let what = tried.case.what;
        assert_eq!(tried.relay.seen(), (0, 0), "{what}");
        assert!(port_is_free(tried.port), "{what}");
        let stands = tried.case.host.core.phone_connection();
        let unread = matches!(stands, PhoneConnection::CouldNotOpen(_));
        assert!(
            unread || stands == PhoneConnection::Off,
            "{what}: {stands:?}"
        );
        assert_eq!(unread, what.contains("store"), "{what}: {stands:?}");
    }

    // Each host with what it missed: the same test now sees both, so it can fail.
    drop(house);
    for tried in &all {
        (tried.case.mend)(&tried.case.host);
    }
    for tried in &all {
        tried.seen().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn turned_off_again_it_gives_its_port_back() {
    let host = all_on();
    let relay = StandIn::new().await;
    let port = free_port();
    let _running = host.follow(at(&relay, port));
    until("its port to open", || (!port_is_free(port)).then_some(())).await;
    host.set(true, false);
    until("its port to be free", || port_is_free(port).then_some(())).await;
    host.stands(|now| *now == PhoneConnection::Off).await;
}

/// An answer that cannot be read closes nothing: the store may only be busy.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_one_stays_open_while_it_cannot_be_told_whether_it_is_wanted() {
    let host = all_on();
    let relay = StandIn::new().await;
    let port = free_port();
    let _running = host.follow(at(&relay, port));
    until("its port to open", || (!port_is_free(port)).then_some(())).await;
    host.store_readable(false);
    assert!(host.core.phone_endpoint_wanted().is_err());
    let looked = Instant::now() + LOOK_EVERY + Duration::from_millis(500);
    while Instant::now() < looked {
        assert!(!port_is_free(port), "it closed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
