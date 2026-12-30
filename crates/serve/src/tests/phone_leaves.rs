//! A phone that takes itself off the list of paired devices (`phone/requests/leave.rs`): with the
//! app's own call, and in the hands of a caller that would rather take off another one.

use std::sync::Arc;
use std::time::Duration;

use iroh::SecretKey;
use serde_json::{Value, json};
use swarmed_core::PhoneConnection;
use swarmed_phone::{CameOf, PhoneKey, ReachError, Unpaired};
use swarmed_protocol::{CloseCode, Press};
use tokio::time::{sleep, timeout};

use super::client::Asked;
use super::phone_raw::{Answered, Exchange, HeldUp, RawPhone, get, press, pressed};
use super::phone_world::{
    Ending, PATIENCE, REFUSED, Relay, Running, Ui, Valve, World, behind, closed_with, ending_of,
    limited, no_checks, phone, relay, through, until, ways, world,
};
use super::served;
use super::views::DOCUMENT;
use crate::caller::Caller;
use crate::desk::Desk;
use crate::phone::{Limits, RequestLimits, Ways};

/// How many bytes of an answer a phone takes here that does not read it: fewer than any answer has.
const HARDLY_ANY: u32 = 64;

/// Limits under which checks run all the time, and an answer may wait long for its phone.
fn checked_all_the_time() -> Limits {
    Limits {
        check_every: Duration::from_millis(50),
        farewell: PATIENCE,
        ..Limits::default()
    }
}

/// Long enough for many of those checks.
const MANY_CHECKS: Duration = Duration::from_millis(600);

/// A host on a relay with a phone that is paired.
struct Home {
    host: World,
    relay: Relay,
    desk: Arc<Desk>,
    key: PhoneKey,
    id: i64,
    _up: Running,
}

impl Home {
    async fn new(limits: Limits) -> Self {
        Self::with(|relay| limited(&relay.map, limits)).await
    }

    async fn with(ways: impl FnOnce(&Relay) -> Ways) -> Self {
        let host = world();
        let key = PhoneKey::generate();
        let id = host.pair(&key);
        let relay = relay().await;
        let desk = host.desk(Ui);
        let up = host.up_with(&desk, ways(&relay)).await;
        Self {
            host,
            relay,
            desk,
            key,
            id,
            _up: up,
        }
    }

    /// The paired phone, which is in, and how its connection ends.
    async fn phone(&self) -> (RawPhone, Ending) {
        self.taking(&self.key, 1024 * 1024).await
    }

    /// The phone with this key, which takes no more than `bytes` of an answer before it reads them.
    async fn taking(&self, key: &PhoneKey, bytes: u32) -> (RawPhone, Ending) {
        let phone = RawPhone::taking(&self.host, &self.relay, key, bytes).await;
        let ending = ending_of(&phone.connection);
        (phone, ending)
    }

    /// One more phone that is paired, with its id.
    fn another(&self) -> (PhoneKey, i64) {
        let key = PhoneKey::generate();
        let id = self.host.pair(&key);
        (key, id)
    }

    /// The ids of the devices that are paired.
    fn paired(&self) -> Vec<i64> {
        let devices = self.host.core.paired_devices().expect("lists");
        let mut ids: Vec<_> = devices.into_iter().map(|device| device.id).collect();
        ids.sort_unstable();
        ids
    }

    /// Waits until only these are.
    async fn left_with(&self, ids: &[i64]) {
        until("the phone to be off the list", || {
            (self.paired() == ids).then_some(())
        })
        .await;
    }

    /// What a call of the phone with this key ends with, or none if it gets in.
    async fn told(&self, key: &PhoneKey) -> Option<ReachError> {
        let host = self.host.host(&[&self.relay.url]);
        phone(key).reach(&host).await.err()
    }

    /// What came of the phone's `press`, as whoever asks after it is told.
    async fn came_of(&self, press: &Press) -> CameOf {
        let device = self.id;
        let came = self.desk.presses().came_of(Caller::Phone { device }, press);
        timeout(PATIENCE, came).await.expect("in time")
    }

    /// Has the store refuse to let go of any phone, or take that back.
    fn lets_go(&self, lets_go: bool) {
        let store = rusqlite::Connection::open(self.host.paths.db_file()).expect("opens");
        let sql = if lets_go {
            "DROP TRIGGER keeps"
        } else {
            "CREATE TRIGGER keeps BEFORE DELETE ON phone_apps \
             BEGIN SELECT RAISE(ABORT, 'keeps them'); END"
        };
        store.execute_batch(sql).expect("does");
    }
}

/// The head of the request.
fn leave() -> Value {
    json!({ "door": "leave", "method": "POST", "path": "/", "length": 0 })
}

/// The same with `value` for `name`.
fn leave_with(name: &str, value: Value) -> Value {
    let mut head = leave();
    head[name] = value;
    head
}

/// Sees that this is the answer of a phone that is off the list.
fn is_off(answered: &Answered) {
    assert_eq!(answered.head.status, 200, "{answered:?}");
    assert_eq!(answered.json(), json!({}));
}

/// Sees that the phone's connection is as it was.
async fn still_served(phone: &RawPhone) {
    assert_eq!(phone.asks(&get("file", "/")).await.head.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_app_takes_its_phone_off_the_list_and_every_other_one_stays_in() {
    let home = Home::new(Limits::default()).await;
    let (other, its_id) = home.another();
    let (other, _ending) = home.taking(&other, 1024 * 1024).await;
    let host = home.host.host(&[&home.relay.url]);
    let app = phone(&home.key);
    let link = app.reach(&host).await.expect("gets in");
    assert_eq!(app.unpair(&host).await, Unpaired::OffTheList);
    let ended = timeout(PATIENCE, link.ended()).await;
    ended.expect("it ends what the phone had open");
    assert_eq!(home.paired(), [its_id]);
    still_served(&other).await;
    // One that the user revoked is told that it is not paired: this one is a stranger.
    assert_eq!(home.told(&home.key).await, Some(REFUSED));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_app_is_told_what_the_host_knows_of_its_phone() {
    let home = Home::new(no_checks()).await;
    let host = home.host.host(&[&home.relay.url]);
    let revoked = phone(&home.host.revoked());
    assert_eq!(revoked.unpair(&host).await, Unpaired::OffTheList);
    let stranger = phone(&PhoneKey::generate());
    assert_eq!(stranger.unpair(&host).await, Unpaired::NotConfirmed);

    let app = phone(&home.key);
    home.lets_go(false);
    assert_eq!(app.unpair(&host).await, Unpaired::NotConfirmed);
    home.lets_go(true);
    home.host.store_readable(false);
    assert_eq!(app.unpair(&host).await, Unpaired::NotConfirmed);
    home.host.store_readable(true);
    assert_eq!(home.paired(), [home.id]);
    assert_eq!(app.unpair(&host).await, Unpaired::OffTheList);
    assert_eq!(home.paired(), [0_i64; 0]);
}

/// Every way to name a phone in the request, by what it is known by: each with the body that goes
/// with it and what it is refused with.
fn naming(named: &str, desk: &Desk) -> Vec<(Value, String, u16)> {
    let path = |path: String| (leave_with("path", json!(path)), String::new(), 404);
    // A header by which somebody says who they are is refused at every door.
    let header = |name: &str, status| {
        let headers = json!({ name: named });
        (leave_with("headers", headers), String::new(), status)
    };
    let body = json!({ "device": named, "id": named, "key": named }).to_string();
    let press = json!({ "key": named, "run": press(desk, "a-press").run });
    vec![
        path(format!("/{named}")),
        path(format!("/?device={named}")),
        header("device", 400),
        header("x-device", 400),
        header("authorization", 403),
        (leave_with("length", json!(body.len())), body, 400),
        (leave_with("press", press), String::new(), 400),
    ]
}

/// Whichever way it is named: nothing but the key that the connection proved says who goes.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_can_name_no_other_one_and_takes_off_itself_alone() {
    let home = Home::new(no_checks()).await;
    let (other, its_id) = home.another();
    let its_key = SecretKey::from_bytes(&other.to_bytes()).public();
    let (other, _ending) = home.taking(&other, 1024 * 1024).await;
    let (phone, ending) = home.phone().await;
    let known_by = [its_id.to_string(), its_key.to_string()];
    let requests = known_by.iter().flat_map(|named| naming(named, &home.desk));
    for (head, body, status) in requests {
        let answered = phone.asks_with(&head, body.as_bytes()).await;
        assert_eq!(answered.head.status, status, "{head}");
    }
    let answered = phone.asks(&leave_with("method", json!("GET"))).await;
    assert_eq!(answered.head.status, 405);
    assert_eq!(home.paired(), [home.id, its_id]);
    still_served(&phone).await;

    is_off(&phone.asks(&leave()).await);
    assert_eq!(closed_with(ending).await, CloseCode::NotPaired);
    assert_eq!(home.paired(), [its_id]);
    still_served(&other).await;
}

/// The phone is one that nobody knows by then, and a check cuts those off.
#[tokio::test(flavor = "multi_thread")]
async fn the_answer_arrives_however_many_checks_run_before_it_is_taken() {
    let home = Home::new(checked_all_the_time()).await;
    let (_other, its_id) = home.another();
    let (phone, ending) = home.taking(&home.key, HARDLY_ANY).await;
    let asked = phone.begins(&leave()).await;
    home.left_with(&[its_id]).await;
    sleep(MANY_CHECKS).await;
    assert_eq!(phone.connection.close_reason(), None);
    is_off(&asked.answer().await);
    assert_eq!(closed_with(ending).await, CloseCode::NotPaired);
}

/// With it goes all that the way in for phones is open for.
#[tokio::test(flavor = "multi_thread")]
async fn the_last_phone_gets_its_answer_before_the_way_in_closes() {
    let home = Home::new(checked_all_the_time()).await;
    let (phone, ending) = home.taking(&home.key, HARDLY_ANY).await;
    let asked = phone.begins(&leave()).await;
    home.left_with(&[]).await;
    sleep(MANY_CHECKS).await;
    assert_eq!(phone.connection.close_reason(), None);
    is_off(&asked.answer().await);
    assert_eq!(closed_with(ending).await, CloseCode::NotPaired);
    let off = |now: &PhoneConnection| *now == PhoneConnection::Off;
    home.host.stands(off).await;
}

/// It would hold up the way in otherwise, which others may be waiting to have closed.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_never_takes_its_answer_is_told_by_how_its_connection_ends() {
    let home = Home::new(no_checks()).await;
    let (phone, ending) = home.taking(&home.key, HARDLY_ANY).await;
    let _unread = phone.begins(&leave()).await;
    let ended = timeout(Duration::from_secs(5), closed_with(ending)).await;
    assert_eq!(ended.expect("soon"), CloseCode::NotPaired);
    assert_eq!(home.paired(), [0_i64; 0]);
}

/// How a phone goes from the list.
#[derive(Debug, Clone, Copy)]
enum Goes {
    /// It took itself off, over its other connection.
    ByItself,
    Revoked,
}

impl Goes {
    /// Has the phone go, which `other` is a connection of.
    async fn from(self, home: &Home, other: &RawPhone) {
        match self {
            Self::ByItself => is_off(&other.asks(&leave()).await),
            Self::Revoked => home.host.core.pairing_revoke(home.id).expect("revokes"),
        }
    }
}

/// Two connections of the phone of `home`, which can have a second beside the first only as long as
/// neither is direct: both go through what comes with them.
async fn two_of(home: &Home) -> ([RawPhone; 2], Valve) {
    let valve = Valve::new().await;
    let key = SecretKey::from_bytes(&home.key.to_bytes());
    let caller = behind(&valve, &home.relay, key).await;
    let first = RawPhone::with(caller, through(&home.relay, home.host.id())).await;
    let second = first.again().await;
    ([first, second], valve)
}

/// Lets a phone go that listens, and has a command under way, on one of its two connections. Gives
/// what that connection ends with, whether an answer to the command was heard, and what came of it
/// once it could go on.
async fn gone_while_at_work(goes: Goes) -> (CloseCode, bool, CameOf) {
    let home = Home::new(no_checks()).await;
    home.another();
    let ([at_work, other], _valve) = two_of(&home).await;
    let ending = ending_of(&at_work.connection);
    let mut events = at_work.begins(&get("call", "/api/events")).await;
    let _first = events.next().await.expect("listens");
    let held = HeldUp::new(&home.desk).await;
    let press = press(&home.desk, "under-way-as-it-goes");
    let mut command = works(&home.desk, &at_work, &press).await;

    goes.from(&home, &other).await;
    let ended = closed_with(ending).await;
    while events.next().await.is_some() {}
    let answered = command.heard().await.is_ok();
    drop(held);
    (ended, answered, home.came_of(&press).await)
}

/// Has `phone` hand out a document as `press`, its first, and waits until that has begun: the host
/// notes that somewhat later than it has read the request, and a phone that is gone by then has no
/// press to be noted.
async fn works(desk: &Desk, phone: &RawPhone, press: &Press) -> Exchange {
    let view = json!({ "document": DOCUMENT }).to_string();
    let head = pressed("view_put", view.len(), press);
    let mut command = phone.begins(&head).await;
    command.says(view.as_bytes()).await;
    command.is_taken().await;
    let begun = || (desk.presses().devices() == 1).then_some(());
    until("the press to begin", begun).await;
    command
}

#[tokio::test(flavor = "multi_thread")]
async fn all_else_that_a_phone_has_under_way_ends_as_when_the_user_revokes_it() {
    for goes in [Goes::Revoked, Goes::ByItself] {
        let (ended, answered, came) = gone_while_at_work(goes).await;
        assert_eq!(ended, CloseCode::NotPaired, "{goes:?}");
        assert!(!answered, "{goes:?}");
        let done = matches!(came, CameOf::Done { status: 200, .. });
        assert!(done, "{goes:?}: {came:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_whose_commands_hold_every_place_it_has_can_still_leave() {
    let one = RequestLimits {
        of_phone: 1,
        ..RequestLimits::default()
    };
    let home = Home::with(|relay| Ways {
        requests: one,
        ..ways(&relay.map)
    });
    let home = home.await;
    let (phone, ending) = home.phone().await;
    let _held = HeldUp::new(&home.desk).await;
    let press = press(&home.desk, "holds-the-only-place");
    let _command = works(&home.desk, &phone, &press).await;
    is_off(&phone.asks(&leave()).await);
    assert_eq!(closed_with(ending).await, CloseCode::NotPaired);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_cannot_be_taken_off_stays_in_and_can_ask_again() {
    let home = Home::new(no_checks()).await;
    let (phone, ending) = home.phone().await;
    home.lets_go(false);
    let answered = phone.asks(&leave()).await;
    assert_eq!(answered.head.status, 503);
    assert!(answered.error().contains("still paired"), "{answered:?}");
    assert!(
        !answered.error().contains("keeps them"),
        "the store's words"
    );
    assert_eq!(home.paired(), [home.id]);
    still_served(&phone).await;
    home.lets_go(true);
    is_off(&phone.asks(&leave()).await);
    assert_eq!(closed_with(ending).await, CloseCode::NotPaired);
}

/// The app forgot the host and paired with it anew, while the request under its old key was still
/// on its way. To the host both are the same phone by name only.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_request_under_an_old_key_does_not_touch_the_phone_that_was_paired_anew() {
    let home = Home::new(checked_all_the_time()).await;
    let (old, its_ending) = home.taking(&home.key, HARDLY_ANY).await;
    let (new_key, new_id) = home.another();
    let (new, ending) = home.taking(&new_key, 1024 * 1024).await;

    let asked = old.begins(&leave()).await;
    home.left_with(&[new_id]).await;
    sleep(MANY_CHECKS).await;
    still_served(&new).await;
    is_off(&asked.answer().await);
    assert_eq!(closed_with(its_ending).await, CloseCode::NotPaired);
    assert_eq!(home.told(&home.key).await, Some(REFUSED));
    sleep(MANY_CHECKS).await;
    assert_eq!(home.paired(), [new_id]);
    still_served(&new).await;

    // A check passes over one that is leaving, so it would not hear of this.
    home.host.core.pairing_revoke(new_id).expect("revokes");
    assert_eq!(closed_with(ending).await, CloseCode::NotPaired);
}

/// Neither does the old one's going keep a check from the new one, while it is still going.
#[tokio::test(flavor = "multi_thread")]
async fn while_an_old_key_is_leaving_the_new_one_is_not_marked_as_leaving_too() {
    let home = Home::new(checked_all_the_time()).await;
    let (old, _ending) = home.taking(&home.key, HARDLY_ANY).await;
    let (new_key, new_id) = home.another();
    let (_new, ending) = home.taking(&new_key, 1024 * 1024).await;
    // With none left the way in would close, and wait for the old one before it says a word.
    let (_, third_id) = home.another();
    let _unread = old.begins(&leave()).await;
    home.left_with(&[new_id, third_id]).await;
    home.host.core.pairing_revoke(new_id).expect("revokes");
    assert_eq!(closed_with(ending).await, CloseCode::NotPaired);
    assert_eq!(old.connection.close_reason(), None, "it still leaves");
}

/// A browser is taken off by the user, on the computer.
#[test]
fn a_paired_browser_has_no_such_way() {
    let served = served();
    let token = served.paired();
    let listed = || served.core.paired_devices().expect("lists").len();
    for path in [
        "/",
        "/leave",
        "/api",
        "/api/leave",
        "/api/call/leave",
        "/api/call/phone_app_unpair",
        "/api/call/pairing_revoke",
    ] {
        for body in [json!({}), json!({ "door": "leave" }), json!({ "id": 1 })] {
            let asked = Asked::new("POST", path).token(&token).json(&body);
            let status = served.send(&asked).status;
            assert!([404, 405].contains(&status), "{path}: {status}");
        }
        assert_eq!(listed(), 1, "{path}");
    }
    let still = served.send(&Asked::new("GET", "/api").token(&token));
    assert_eq!(still.status, 200);
}
