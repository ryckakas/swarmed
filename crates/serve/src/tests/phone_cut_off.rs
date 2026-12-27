//! What becomes of a phone's requests and of its stream of events when it is revoked, here or by
//! another Swarmed on the data, when it cannot be told whose they are, and when the host goes.

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use swarmed_phone::{AskError, CameOf, Ended, Events, Link, Phone, PhoneKey, Request};
use swarmed_protocol::{CloseCode, EventLine, Press};
use tokio::time::timeout;

use super::phone_raw::{HeldUp, RawPhone, press, pressed};
use super::phone_world::{
    PATIENCE, Relay, Running, Ui, World, closed_with, core_on, ending_of, limited, phone, relay,
    until, world,
};
use super::views::DOCUMENT;
use crate::caller::Caller;
use crate::desk::Desk;
use crate::phone::Limits;

/// Limits under which only a request, or what happens on this host, finds a phone out. How the
/// phone is connected is noted once, since a change of it has every phone looked up too.
fn only_asked() -> Limits {
    let long = Duration::from_secs(3600);
    Limits {
        check_every: long,
        way_holds: long,
        noted_every: long,
        ..Limits::default()
    }
}

/// A host on a relay with a paired phone.
struct Paired {
    host: World,
    relay: Relay,
    desk: Arc<Desk>,
    key: PhoneKey,
    id: i64,
    _up: Running,
}

impl Paired {
    async fn new(limits: Limits) -> Self {
        let host = world();
        // Another one stays, so that the endpoint does too.
        host.pair(&PhoneKey::generate());
        let key = PhoneKey::generate();
        let id = host.pair(&key);
        let relay = relay().await;
        let desk = host.desk(Ui);
        let up = host.up_with(&desk, limited(&relay.map, limits)).await;
        Self {
            host,
            relay,
            desk,
            key,
            id,
            _up: up,
        }
    }

    /// The app of the phone, and its link once that is noted.
    async fn link(&self) -> (Phone, Link) {
        let app = phone(&self.key);
        let link = app.reach(&self.host.host(&[&self.relay.url])).await;
        let link = link.expect("gets in");
        self.noted().await;
        (app, link)
    }

    /// Waits until the phone is on the list as connected, and until what that set off is over.
    async fn noted(&self) {
        until("the phone to be noted as connected", || {
            let devices = self.host.core.paired_devices().expect("lists");
            let device = devices.into_iter().find(|device| device.id == self.id);
            device?.connected
        })
        .await;
        tokio::time::sleep(Duration::from_millis(300)).await;
    }

    /// Has another Swarmed on the data revoke the phone, of which this one hears nothing.
    fn revoked_elsewhere(&self) {
        let elsewhere = core_on(&self.host.paths);
        elsewhere.pairing_revoke(self.id).expect("revokes");
    }

    /// What came of the phone's `press`, as whoever asks after it is told.
    async fn came_of(&self, press: &Press) -> CameOf {
        let device = self.id;
        let came = self.desk.presses().came_of(Caller::Phone { device }, press);
        timeout(PATIENCE, came).await.expect("in time")
    }
}

/// A call that hands out a document, as the press `press`.
pub(super) fn view(press: &Press) -> Request {
    let document = json!({ "document": DOCUMENT }).to_string();
    Request::call("view_put", document).with_press(press.clone())
}

/// Reads `events` to their end.
pub(super) async fn all_heard(mut events: Events) {
    let end = async { while events.next().await.is_some() {} };
    timeout(PATIENCE, end).await.expect("they end");
}

/// Sees that `link` was cut off since the phone is not paired, and that nothing is asked of it.
async fn not_paired(link: &Link) {
    let ended = timeout(PATIENCE, link.ended()).await;
    assert_eq!(ended.expect("is cut off"), Ended::NotPaired);
    let asked = link.ask(&Request::listing()).await;
    assert_eq!(asked.err(), Some(AskError::NotPaired));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revoke_ends_the_events_and_the_next_request() {
    let paired = Paired::new(only_asked()).await;
    let (_app, link) = paired.link().await;
    let mut events = link.events().await.expect("listens");
    let first = events.next().await.expect("a line");
    let first = EventLine::read(first.as_bytes());
    assert!(matches!(first, Some(EventLine::Ping(_))), "{first:?}");
    paired.host.core.pairing_revoke(paired.id).expect("revokes");
    all_heard(events).await;
    not_paired(&link).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revoke_by_another_swarmed_ends_the_events_at_the_next_check() {
    let paired = Paired::new(Limits {
        check_every: Duration::from_millis(200),
        ..only_asked()
    });
    let paired = paired.await;
    let (_app, link) = paired.link().await;
    let events = link.events().await.expect("listens");
    paired.revoked_elsewhere();
    all_heard(events).await;
    not_paired(&link).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_finds_out_by_itself_that_another_swarmed_revoked_the_phone() {
    let paired = Paired::new(only_asked()).await;
    let (_app, link) = paired.link().await;
    paired.revoked_elsewhere();
    let press = press(&paired.desk, "pressed-once-revoked");
    let asked = link.ask(&view(&press)).await;
    assert_eq!(asked.err(), Some(AskError::NotPaired));
    not_paired(&link).await;
    assert_eq!(paired.came_of(&press).await, CameOf::NotDone);
}

/// The head was there, and half of the body, while the phone was still paired.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_is_revoked_while_it_still_sends_gets_nothing_done() {
    let paired = Paired::new(only_asked()).await;
    let caller = RawPhone::new(&paired.host, &paired.relay, &paired.key).await;
    let ending = ending_of(&caller.connection);
    paired.noted().await;
    let press = press(&paired.desk, "revoked-while-it-sent");
    let body = json!({ "document": DOCUMENT }).to_string();
    let (first, rest) = body.as_bytes().split_at(body.len() / 2);
    let mut exchange = caller
        .begins(&pressed("view_put", body.len(), &press))
        .await;
    exchange.says(first).await;
    assert!(exchange.is_silent().await, "it waits for the rest");

    paired.revoked_elsewhere();
    assert!(exchange.is_silent().await, "nobody has looked yet");
    exchange.says(rest).await;
    assert_eq!(closed_with(ending).await, CloseCode::NotPaired);
    assert_eq!(paired.came_of(&press).await, CameOf::NotDone);
}

/// "Not paired" is for good, so what cannot be told is never that, and nothing is done either.
#[tokio::test(flavor = "multi_thread")]
async fn while_it_cannot_be_told_who_asks_everything_is_put_off() {
    let paired = Paired::new(only_asked()).await;
    let (_app, link) = paired.link().await;
    let press = press(&paired.desk, "pressed-with-no-store");
    paired.host.store_readable(false);
    let requests = [
        Request::file("/"),
        Request::view(format!("/{}", "0".repeat(32))),
        Request::listing(),
        view(&press),
    ];
    for request in &requests {
        let answer = link.ask(request).await.expect("an answer");
        assert_eq!(answer.status, 503, "{request:?}");
    }
    let refused = Err(503);
    let status = |asked: AskError| match asked {
        AskError::Refused { status, .. } => status,
        other => panic!("{other:?}"),
    };
    assert_eq!(link.events().await.map(drop).map_err(status), refused);
    let came = link.came_of(&press).await;
    assert_eq!(came.map(drop).map_err(status), refused);

    paired.host.store_readable(true);
    assert_eq!(link.has_ended(), None);
    let done = link.ask(&view(&press)).await.expect("an answer");
    assert_eq!(done.status, 200, "the key was not used up");
}

/// Its phone hears no answer then, and that the host goes. It asks what came of the press.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_that_has_begun_goes_on_when_the_host_stops_answering_phones() {
    let paired = Paired::new(only_asked()).await;
    let (_app, link) = paired.link().await;
    let press = press(&paired.desk, "pressed-as-it-goes-off");
    let held = HeldUp::new(&paired.desk).await;
    let pressing = view(&press);
    let asked = link.ask(&pressing);
    let off = async {
        // Begun: whoever asks after it now waits.
        let begun = Duration::from_millis(500);
        tokio::time::sleep(begun).await;
        paired.host.set(true, false);
    };
    let (asked, ()) = timeout(PATIENCE, async { tokio::join!(asked, off) })
        .await
        .expect("in time");
    assert_eq!(asked.err(), Some(AskError::NoAnswer));
    assert_eq!(link.ended().await, Ended::Going);
    drop(held);
    let came = paired.came_of(&press).await;
    assert!(matches!(came, CameOf::Done { status: 200, .. }), "{came:?}");
}

/// As when the phone changes networks in the middle of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_press_whose_link_ended_is_asked_after_over_the_next_and_done_only_once() {
    let paired = Paired::new(only_asked()).await;
    let (app, link) = paired.link().await;
    let press = press(&paired.desk, "pressed-as-the-link-ends");
    let held = HeldUp::new(&paired.desk).await;
    let pressing = view(&press);
    let cut = async {
        let begun = || (paired.desk.presses().devices() == 1).then_some(());
        until("the press to begin", begun).await;
        link.end();
    };
    let (asked, ()) = tokio::join!(link.ask(&pressing), cut);
    assert_eq!(asked.err(), Some(AskError::NoAnswer));

    let link = app.reach(&paired.host.host(&[&paired.relay.url])).await;
    let link = link.expect("gets in again");
    let goes_on = async {
        // Whoever asks meanwhile waits for what comes of it.
        tokio::time::sleep(Duration::from_millis(500)).await;
        drop(held);
    };
    let (came, ()) = tokio::join!(link.came_of(&press), goes_on);
    let answer = match came {
        Ok(CameOf::Done {
            status: 200,
            answer,
        }) => answer,
        other => panic!("{other:?}"),
    };
    // Every document gets an id of its own: done again, it would be another.
    let again = link.ask(&pressing).await.expect("an answer");
    let again: serde_json::Value = serde_json::from_slice(&again.body).expect("JSON");
    assert_eq!(again, answer);
}

#[tokio::test(flavor = "multi_thread")]
async fn once_the_core_is_gone_nothing_is_answered_and_the_phone_hears_that_the_host_goes() {
    let paired = Paired::new(only_asked()).await;
    let (_app, link) = paired.link().await;
    let events = link.events().await.expect("listens");
    let press = press(&paired.desk, "pressed-as-it-quits");
    let Paired { host, .. } = paired;
    let World { core, .. } = host;
    drop(core);
    // Whether it still hears that Swarmed quits, or only that the host goes.
    let asked = timeout(PATIENCE, link.ask(&view(&press))).await;
    let status = asked.expect("in time").map(|answer| answer.status);
    assert!(!matches!(status, Ok(status) if status != 503), "{status:?}");
    all_heard(events).await;
    let ended = timeout(PATIENCE, link.ended()).await;
    assert_eq!(ended.expect("is cut off"), Ended::Going);
}
