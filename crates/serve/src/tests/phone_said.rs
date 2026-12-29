//! What the list of devices says of a phone's app once that has said what it is, whether it got in or
//! was turned away for it. The app always speaks what this host does, so apps of another time are
//! made up here.

use iroh::SecretKey;
use iroh::endpoint::Connection;
use swarmed_core::{PhoneAppMark, PhoneAppSaid};
use swarmed_phone::{PhoneKey, ReachError};
use swarmed_protocol::{ALPN, Answer, CloseCode, SPOKEN};
use tokio::time::timeout;

use super::phone_world::{
    Ending, PATIENCE, Relay, World, closed_with, ending_of, limited, no_checks, opened, phone, raw,
    relay, through, until, world,
};

/// A paired phone whose app is of another time, as it calls.
struct Called {
    caller: iroh::Endpoint,
    _connection: Connection,
    ending: Ending,
}

impl Called {
    /// Calls with `key`, and answers the welcome as an app of `version` that speaks these numbers and
    /// goes by `picked`.
    async fn by(
        key: &PhoneKey,
        (host, relay): (&World, &Relay),
        version: &str,
        speaks: &[u32],
        picked: Option<u32>,
    ) -> Self {
        let caller = raw(SecretKey::from_bytes(&key.to_bytes()), Some(&relay.map));
        let caller = opened(caller).await;
        let answer = Answer {
            version: version.to_owned(),
            speaks: speaks.to_vec(),
            picked,
        };
        let answering = async {
            let connection = caller.connect(through(relay, host.id()), ALPN).await;
            let connection = connection.expect("connects");
            let ending = ending_of(&connection);
            let (mut to_host, _from_host) = connection.accept_bi().await.expect("a welcome");
            let answer = answer.framed().expect("fits");
            to_host.write_all(&answer).await.expect("says");
            (connection, ending)
        };
        let (connection, ending) = timeout(PATIENCE, answering).await.expect("in time");
        Self {
            caller,
            _connection: connection,
            ending,
        }
    }

    /// The code it is turned away with. The caller is gone then: two with one key would cut each
    /// other off from the relay.
    async fn turned_away(self) -> CloseCode {
        let code = closed_with(self.ending).await;
        self.caller.close().await;
        code
    }
}

/// What the list says of the app of the only device, and whether that is connected.
fn listed(host: &World) -> (Option<PhoneAppSaid>, bool) {
    let mut devices = host.core.paired_devices().expect("lists");
    let device = devices.pop().expect("one is paired");
    assert!(devices.is_empty(), "{devices:?}");
    (device.app, device.connected.is_some())
}

/// An app that said it is this `version`, with what has to be updated by its numbers.
fn app(version: &str, mark: Option<PhoneAppMark>) -> PhoneAppSaid {
    let version = version.to_owned();
    PhoneAppSaid { version, mark }
}

/// Waits until the list says that the phone is in.
async fn until_in(host: &World) {
    until("the phone to be in", || listed(host).1.then_some(())).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_is_too_old_is_turned_away_and_the_list_says_that_it_is() {
    let key = PhoneKey::generate();
    let (host, relay) = (world(), relay().await);
    host.pair(&key);
    let _up = host.up(limited(&relay.map, no_checks())).await;
    assert_eq!(listed(&host), (None, false));
    let called = Called::by(&key, (&host, &relay), "0.4.2", &[0], None).await;
    assert_eq!(called.turned_away().await, CloseCode::VersionsDoNotFit);
    let too_old = Some(app("0.4.2", Some(PhoneAppMark::AppTooOld)));
    assert_eq!(listed(&host), (too_old, false));

    // With a newer app installed, the list says so as it gets in.
    let newer = phone(&key);
    let link = newer.reach(&host.host(&[&relay.url])).await;
    let _link = link.expect("gets in");
    until_in(&host).await;
    assert_eq!(listed(&host), (Some(app("0.1.0", None)), true));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_is_ahead_gets_in_and_the_list_says_that_this_host_is_behind() {
    let key = PhoneKey::generate();
    let (host, relay) = (world(), relay().await);
    host.pair(&key);
    let _up = host.up(limited(&relay.map, no_checks())).await;
    let newest = SPOKEN[0];
    let speaks = [newest + 1, newest];
    let _called = Called::by(&key, (&host, &relay), "0.9.0", &speaks, Some(newest)).await;
    until_in(&host).await;
    let ahead = Some(app("0.9.0", Some(PhoneAppMark::HostBehind)));
    assert_eq!(listed(&host), (ahead, true));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_gets_in_though_what_it_says_it_is_cannot_be_kept() {
    let key = PhoneKey::generate();
    let (host, relay) = (world(), relay().await);
    host.pair(&key);
    let _up = host.up(limited(&relay.map, no_checks())).await;
    let store = rusqlite::Connection::open(host.paths.db_file()).expect("opens");
    let refuses = "CREATE TRIGGER refuses BEFORE UPDATE OF app_version ON phone_apps \
                   BEGIN SELECT RAISE(ABORT, 'refuses it'); END";
    store.execute_batch(refuses).expect("does");
    let app_of_today = phone(&key);
    let link = app_of_today.reach(&host.host(&[&relay.url])).await;
    let _link = link.expect("gets in");
    until_in(&host).await;
    assert_eq!(listed(&host), (None, true));
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_that_a_phone_says_is_kept_once_it_was_revoked() {
    let key = PhoneKey::generate();
    let (host, relay) = (world(), relay().await);
    let id = host.pair(&key);
    let _up = host.up(limited(&relay.map, no_checks())).await;
    let at = host.host(&[&relay.url]);
    let app_of_today = phone(&key);
    let link = app_of_today.reach(&at).await.expect("gets in");
    until_in(&host).await;
    assert_eq!(listed(&host), (Some(app("0.1.0", None)), true));
    drop(link);

    // Another phone keeps the way in open.
    let other = host.pair(&PhoneKey::generate());
    host.core.pairing_revoke(id).expect("revokes");
    let told = app_of_today.reach(&at).await;
    assert_eq!(told.err(), Some(ReachError::NotPaired));
    host.pair(&key);
    host.core.pairing_revoke(other).expect("revokes");
    assert_eq!(listed(&host), (None, false));
}
