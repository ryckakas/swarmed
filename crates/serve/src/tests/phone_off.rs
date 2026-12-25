//! Off means off: while the way in for phones is not wanted, nothing leaves the machine and no
//! port opens. Seen from outside, through the loop `follow_remote` runs, and not by reading a
//! setting back.
//!
//! What wants it is a phone that is paired, or one that may be about to: a code waits, a phone
//! waits for the user's yes, or a pairing ended a moment ago.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iroh::{RelayMap, SecretKey};
use swarmed_core::{Core, PhoneConnection, PhonePairingStage, PhonePairingTimes};
use swarmed_phone::{Code, Pair, PairError, PhoneKey};
use swarmed_protocol::{PairingCode, PairingWord};
use tokio::time::timeout;

use super::phone_world::{
    PATIENCE, Running, StandIn, World, core_on, free_port, phone, port_is_free, relay, until, ways,
    world, world_beside_the_house, world_with,
};
use crate::LOOK_EVERY;
use crate::phone::Ways;

/// A host with one thing missing, and what makes up for it.
struct Case {
    what: &'static str,
    host: World,
    mend: fn(&World),
}

/// What the way in can be wanted for.
#[derive(Debug, Clone, Copy)]
enum For {
    Phone,
    Code,
    /// A phone that waits for the user's yes.
    Yes,
}

const ALL: [For; 3] = [For::Phone, For::Code, For::Yes];

impl For {
    /// Makes it so on `host`, by the core alone.
    fn begin(self, host: &World) {
        match self {
            Self::Phone => {
                host.pair(&PhoneKey::generate());
            }
            Self::Code => {
                started(host);
            }
            Self::Yes => asked(host),
        }
    }
}

/// Starts a pairing, and gives its id with its code.
fn started(host: &World) -> (i64, PairingCode) {
    let started = host.core.phone_pairing_start().expect("starts");
    let code = PairingCode::read(&started.code);
    (started.id, code.expect("a code"))
}

/// Starts a pairing, and brings it to where a phone waits for the yes.
fn asked(host: &World) {
    let (id, code) = started(host);
    let house = &host.core;
    let under = house.phone_host_key().expect("reads").expect("a key");
    let relay = code.relays[0].clone();
    let stands = PhoneConnection::Relay { relay };
    house.phone_pairing_stands(&stands).expect("says");
    house.phone_pairing_look(id).expect("looks");
    let of_code = SecretKey::from_bytes(&code.secret).public();
    let key = PhoneKey::generate().public();
    let claimed = house.phone_pairing_claim(&under, of_code.as_bytes(), "Phone", &key);
    assert_eq!(claimed.expect("claims"), PairingWord::CallAgain);
    let word = house.phone_pairing_called(&under, &key).expect("is asked");
    assert!(matches!(word, PairingWord::Number { .. }), "{word:?}");
}

/// A host with everything on, and the way in wanted for this.
fn on_for(wanted: For) -> World {
    let host = world();
    wanted.begin(&host);
    host
}

/// Everything the way in needs, each time without one of them.
fn cases() -> Vec<Case> {
    let mut cases: Vec<Case> = ALL.into_iter().flat_map(cases_for).collect();
    let over = world();
    let (id, _) = started(&over);
    over.core.phone_pairing_end(id).expect("ends");
    let nobody = [
        ("nobody is paired", world()),
        ("nobody is paired and the last code is over", over),
    ];
    cases.extend(nobody.map(|(what, host)| Case {
        what,
        host,
        mend: |host| {
            host.pair(&PhoneKey::generate());
        },
    }));
    cases.push(Case {
        what: "nobody is paired and no code waits",
        host: world(),
        mend: |host| {
            started(host);
        },
    });
    cases
}

/// What can be missing while the way in would be wanted for this.
fn cases_for(wanted: For) -> Vec<Case> {
    let phone_off = on_for(wanted);
    phone_off.set(true, false);
    let access_off = on_for(wanted);
    access_off.set(false, true);
    let guest = world_beside_the_house();
    guest.set(true, true);
    wanted.begin(&guest);
    let broken = on_for(wanted);
    broken.store_readable(false);
    let unset = on_for(wanted);
    unset.settings_readable(false);
    vec![
        Case {
            what: "the phone app is off",
            host: phone_off,
            mend: |host| host.set(true, true),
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
        Case {
            what: "the settings cannot be read",
            host: unset,
            mend: |host| host.settings_readable(true),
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
        _running: case.host.follow(at(&relay.map, port)),
        case,
        relay,
        port,
    }
}

/// How the endpoint opens at `port`, with `relays` for its relays.
fn at(relays: &RelayMap, port: u16) -> Ways {
    let mut ways = ways(relays);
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

/// Another Swarmed on the data of `host`, which keeps house.
fn house_on(host: &World) -> Arc<Core> {
    let house = Arc::new(core_on(&host.paths));
    house.arrive().expect("arrives");
    assert!(house.house_here());
    house
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_sent_and_no_port_opens_while_any_one_thing_is_missing() {
    let cases = cases();
    let guests = cases.iter().filter(|case| !case.host.core.house_here());
    let houses: Vec<_> = guests.map(|case| house_on(&case.host)).collect();
    assert_eq!(houses.len(), ALL.len());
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
    drop(houses);
    for tried in &all {
        (tried.case.mend)(&tried.case.host);
    }
    for tried in &all {
        tried.seen().await;
    }
}

/// What closes a way in that is open, and what opens it again.
struct Turn {
    what: &'static str,
    off: fn(&World),
    on: fn(&World),
}

const TURNS: [Turn; 3] = [
    Turn {
        what: "the phone app",
        off: |host| host.set(true, false),
        on: |host| host.set(true, true),
    },
    Turn {
        what: "remote access",
        off: |host| host.set(false, true),
        on: |host| host.set(true, true),
    },
    Turn {
        what: "settings that cannot be read",
        off: |host| host.settings_readable(false),
        on: |host| host.settings_readable(true),
    },
];

#[tokio::test(flavor = "multi_thread")]
async fn turned_off_again_it_gives_its_port_back_and_turned_on_it_takes_it() {
    let turned = ALL.map(|wanted| tokio::spawn(turned_off_and_on(wanted)));
    for turned in turned {
        turned.await.expect("its port follows");
    }
}

/// Each of [`TURNS`] on a host whose way in is wanted for this.
async fn turned_off_and_on(wanted: For) {
    let host = on_for(wanted);
    let relay = StandIn::new().await;
    let port = free_port();
    let _running = host.follow(at(&relay.map, port));
    opens(port, &format!("{wanted:?}, at first")).await;
    for turn in TURNS {
        let what = format!("{wanted:?}, {}", turn.what);
        (turn.off)(&host);
        closes(port, &what).await;
        host.stands(|now| *now == PhoneConnection::Off).await;
        (turn.on)(&host);
        opens(port, &what).await;
    }
}

/// How long a pairing stays known here after its end, in seconds, and so how long the way in stays
/// open for the phone to hear it.
const KNOWN: i64 = 3;

/// A phone nobody said yes to is told so while nobody is paired. After that nothing is open any
/// more.
#[tokio::test(flavor = "multi_thread")]
async fn after_the_last_pairing_it_stays_open_for_its_phone_to_hear_the_end_and_no_longer() {
    let host = world_with(PhonePairingTimes {
        known: KNOWN,
        ..PhonePairingTimes::default()
    });
    let relay = relay().await;
    let port = free_port();
    let (id, mut code) = started(&host);
    code.relays = vec![relay.url.to_string()];
    let _up = host.up(at(&relay.map, port)).await;
    until("the code to wait", || {
        let now = host.core.phone_pairing_look(id).expect("looks");
        matches!(now, PhonePairingStage::Waits { .. }).then_some(())
    })
    .await;
    let app = phone(&PhoneKey::generate());
    let code = Code::read(&code.written()).expect("a code");
    let Ok(Pair::Asked(pairing)) = app.pair(&code, "Phone").await else {
        panic!("the user is not asked");
    };

    let ended = Instant::now();
    host.core.phone_pairing_answer(id, false).expect("answers");
    let told = timeout(PATIENCE, pairing.answered()).await;
    assert_eq!(told.expect("in time"), Err(PairError::Refused));
    assert!(!port_is_free(port), "it closed with the answer");
    closes(port, "the pairing is long over").await;
    // The time is counted in whole seconds.
    let open = u64::try_from(KNOWN - 1).expect("a second or more");
    assert!(ended.elapsed() >= Duration::from_secs(open), "{ended:?}");
}

/// A Swarmed keeps house for as long as it runs, so the house is lost only with it.
#[tokio::test(flavor = "multi_thread")]
async fn once_its_swarmed_has_gone_its_port_is_free_for_the_next_one() {
    let host = on_for(For::Phone);
    let next = Arc::new(core_on(&host.paths));
    next.arrive().expect("arrives");
    assert!(!next.house_here());
    let relay = StandIn::new().await;
    let port = free_port();
    let running = host.follow(at(&relay.map, port));
    opens(port, "at first").await;

    let World { core, .. } = host;
    drop(core);
    closes(port, "its Swarmed").await;
    until("its loop to end", || running.has_ended().then_some(())).await;
    next.arrive().expect("arrives");
    assert!(next.house_here());
    assert!(next.phone_endpoint_wanted().expect("asks"));
}

async fn opens(port: u16, what: &str) {
    let open = || (!port_is_free(port)).then_some(());
    until(&format!("its port to open: {what}"), open).await;
}

async fn closes(port: u16, what: &str) {
    let free = || port_is_free(port).then_some(());
    until(&format!("its port to be free: {what}"), free).await;
}

/// A store that cannot be read closes nothing: it may only be busy.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_one_stays_open_while_it_cannot_be_told_whether_it_is_wanted() {
    let host = on_for(For::Phone);
    let relay = StandIn::new().await;
    let port = free_port();
    let _running = host.follow(at(&relay.map, port));
    opens(port, "at first").await;
    host.store_readable(false);
    assert!(host.core.phone_endpoint_wanted().is_err());
    let looked = Instant::now() + LOOK_EVERY + Duration::from_millis(500);
    while Instant::now() < looked {
        assert!(!port_is_free(port), "it closed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
