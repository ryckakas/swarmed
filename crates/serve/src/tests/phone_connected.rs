//! How the list of devices says a phone is connected (`way.rs` in `phone/`): directly or through a
//! relay, for as long as it is, and nobody is told the same twice.

use std::time::Duration;

use iroh::SecretKey;
use swarmed_core::agent::AgentEvent;
use swarmed_core::{DEVICES_CHANGED, PhoneWay, SessionEvent};
use swarmed_phone::PhoneKey;
use tokio::sync::broadcast::Receiver;
use tokio::time::timeout;

use super::phone_raw::RawPhone;
use super::phone_world::{
    Relay, Valve, World, behind, limited, relay, through, until, ways, world,
};
use crate::phone::Limits;

/// Limits under which a way counts soon, and is noted again often.
fn quick() -> Limits {
    Limits {
        way_holds: Duration::from_millis(200),
        noted_every: Duration::from_millis(200),
        ..Limits::default()
    }
}

/// Which way device `id` is connected, by the list.
fn way(host: &World, id: i64) -> Option<PhoneWay> {
    let devices = host.core.paired_devices().expect("lists");
    let device = devices.into_iter().find(|device| device.id == id);
    device?.connected
}

async fn until_way(host: &World, id: i64, wanted: Option<PhoneWay>) {
    let what = format!("the list to say {wanted:?}");
    until(&what, || (way(host, id) == wanted).then_some(())).await;
}

/// A host on a relay with the phone of `key` paired.
async fn paired(key: &PhoneKey) -> (World, Relay, i64) {
    let host = world();
    let id = host.pair(key);
    (host, relay().await, id)
}

/// The phone of `key`, device `id`, once the list says that it is connected directly.
///
/// iroh looks for a direct path when a connection begins. If that came to nothing, as can be on a
/// busy machine, it looks again a minute later, or when the phone calls anew after five seconds.
async fn direct(host: &World, relay: &Relay, key: &PhoneKey, id: i64) -> RawPhone {
    let mut phone = RawPhone::new(host, relay, key).await;
    for _ in 0..3 {
        let said = until_way(host, id, Some(PhoneWay::Direct));
        if timeout(Duration::from_secs(6), said).await.is_ok() {
            return phone;
        }
        phone.connection.close(0_u32.into(), b"");
        phone = phone.again().await;
    }
    panic!("the list never says that it is");
}

/// How often the windows were told since that the devices changed.
fn told(events: &mut Receiver<SessionEvent>) -> usize {
    let of_devices = |event: &SessionEvent| matches!(&event.event, AgentEvent::ConfigChanged { kind } if kind == DEVICES_CHANGED);
    let all = std::iter::from_fn(|| events.try_recv().ok());
    all.filter(of_devices).count()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_is_connected_directly_once_that_held_and_not_at_all_once_it_went() {
    let key = PhoneKey::generate();
    let (host, relay, id) = paired(&key).await;
    let _up = host.up(limited(&relay.map, quick())).await;
    assert_eq!(way(&host, id), None);
    let phone = direct(&host, &relay, &key, id).await;

    // Said again and again, it is told to nobody, and is said for as long as the phone is there.
    let mut events = host.core.subscribe();
    let store = rusqlite::Connection::open(host.paths.db_file()).expect("opens");
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(told(&mut events), 0);
    store
        .execute("UPDATE phone_apps SET connected_until = 0", [])
        .expect("lets it lapse");
    until_way(&host, id, Some(PhoneWay::Direct)).await;

    phone.connection.close(0_u32.into(), b"");
    until_way(&host, id, None).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_with_no_other_way_is_connected_through_the_relay_until_its_last_connection_ends() {
    let key = PhoneKey::generate();
    let (host, relay, id) = paired(&key).await;
    let _up = host.up(ways(&relay.map)).await;
    let valve = Valve::new().await;
    let caller = behind(&valve, &relay, SecretKey::from_bytes(&key.to_bytes())).await;
    let mut events = host.core.subscribe();
    let first = RawPhone::with(caller, through(&relay, host.id())).await;
    until_way(&host, id, Some(PhoneWay::Relay)).await;
    let second = first.again().await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    // What its app is, and that it is in.
    assert_eq!(told(&mut events), 2, "the second is no news");

    second.connection.close(0_u32.into(), b"");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(way(&host, id), Some(PhoneWay::Relay), "one is left");
    assert_eq!(told(&mut events), 0);
    first.connection.close(0_u32.into(), b"");
    until_way(&host, id, None).await;
    assert_eq!(told(&mut events), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_phone_is_connected_once_the_way_in_is_closed() {
    let key = PhoneKey::generate();
    let (host, relay, id) = paired(&key).await;
    let _up = host.up(limited(&relay.map, quick())).await;
    let phone = direct(&host, &relay, &key, id).await;
    host.set(true, false);
    phone.connection.closed().await;
    until_way(&host, id, None).await;
}
