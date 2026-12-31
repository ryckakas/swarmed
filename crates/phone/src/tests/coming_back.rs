//! A phone that leaves the front and comes back, or whose network goes and comes back.

use std::future::ready;
use std::net::SocketAddr;
use std::time::Duration;

use iroh::Watcher;
use iroh::endpoint::{Connection, RelayStatus};
use swarmed_protocol::{CloseCode, PRESS_PATH};
use tokio::time::{Instant, sleep, timeout};

use super::gate::{Gate, refusing_relay, stays};
use super::kept::{World, call, file, patient, quick, stands, stands_up, world};
use super::served::{asked, both, closes, head, press};
use super::{PATIENCE, closed_with, host_on, phone, phones_endpoint, relay, takes, welcomes};
use crate::call::Limits;
use crate::names::LooksUp;
use crate::phone::Unreached;
use crate::relay::Relay as Way;
use crate::{AskError, Kept, Phone, PhoneKey, ReachError, Standing};

/// How soon a phone is to have its link again.
pub(super) const SOON: Duration = Duration::from_secs(2);

pub(super) const REACHING: Standing = Standing::Reaching(None);

/// Whether `phone` has an endpoint.
async fn is_open(phone: &Phone) -> bool {
    phone.caller.bound().await.is_some()
}

/// Waits until `phone` has no endpoint any more.
pub(super) async fn has_nothing_open(phone: &Phone) {
    let gone = async {
        while is_open(phone).await {
            sleep(Duration::from_millis(5)).await;
        }
    };
    timeout(PATIENCE, gone).await.expect("the endpoint goes");
}

/// Has `kept` rest, and waits until nothing of the phone is open.
pub(super) async fn comes_to_rest(phone: &Phone, kept: &Kept) {
    kept.rest();
    stands(kept, &REACHING).await;
    has_nothing_open(phone).await;
}

/// The host's end of the next request, which it answers so that the link stays.
async fn answers_a_look(host: &Connection) {
    let looks = asked(host).await;
    assert_eq!(looks.head.path, "/api");
    looks.answers(200, "{}").await;
}

#[tokio::test]
async fn a_link_that_rests_tries_nothing_and_is_back_once_wanted() {
    let world = world(&quick()).await;
    let (kept, seen) = world.up().await;
    kept.rest();
    stands(&kept, &REACHING).await;
    sleep(Duration::from_millis(100)).await;
    assert!(is_open(&world.phone).await, "the goodbye takes its time");
    // Twice is no other than once.
    comes_to_rest(&world.phone, &kept).await;
    let done = CloseCode::Done.number();
    assert_eq!(closed_with(seen.ending).await, done, "it said goodbye");
    world.is_left_alone().await;
    assert_eq!(kept.ask(&call()).await, Err(AskError::NotSent));

    kept.try_now();
    let back = async {
        let _seen = world.takes().await;
        stands_up(&kept).await;
    };
    timeout(SOON, back).await.expect("it is back soon");
}

/// As an app has it that is locked, or that the user left before it had read its hosts.
#[tokio::test]
async fn a_link_that_begins_at_rest_opens_nothing_and_calls_nobody_before_it_is_wanted() {
    let world = world(&quick()).await;
    let kept = world.phone.keep_at_rest(&world.host);
    assert_eq!(kept.standing(), REACHING);
    world.is_left_alone().await;
    assert_eq!(world.phone.caller.endpoints(), 0);
    assert_eq!(kept.standing(), REACHING);
    assert_eq!(kept.ask(&call()).await, Err(AskError::NotSent));

    kept.try_now();
    let _seen = world.takes().await;
    stands_up(&kept).await;
    assert_eq!(world.phone.caller.endpoints(), 1);
}

/// The user may be back before the link has got as far as to rest.
#[tokio::test]
async fn a_link_that_begins_at_rest_is_tried_however_soon_it_is_wanted() {
    let world = world(&quick()).await;
    let kept = world.phone.keep_at_rest(&world.host);
    kept.try_now();
    let _seen = world.takes().await;
    stands_up(&kept).await;
}

#[tokio::test]
async fn a_link_that_begins_at_rest_ends_what_the_phone_had_open() {
    let world = world(&quick()).await;
    let (before, seen) = world.up().await;
    let kept = world.phone.keep_at_rest(&world.host);
    let done = CloseCode::Done.number();
    assert_eq!(closed_with(seen.ending).await, done, "it said goodbye");
    stands(&before, &Standing::Stopped).await;
    has_nothing_open(&world.phone).await;
    world.is_left_alone().await;
    assert_eq!(kept.standing(), REACHING);
    assert_eq!(world.phone.caller.endpoints(), 1, "the one before it");
}

/// The system may tell the app these things in any order, and the user may be quick.
#[tokio::test]
async fn resting_goes_with_whatever_the_app_does_before_and_after() {
    let world = world(&quick()).await;
    let (kept, seen) = world.up().await;
    // The phone had no time to begin to rest, so it is the same link.
    kept.rest();
    kept.try_now();
    world.is_left_alone().await;
    assert_eq!(seen.connection.close_reason(), None);
    stands_up(&kept).await;

    // Here it had begun, and had not come far.
    kept.rest();
    stands(&kept, &REACHING).await;
    kept.try_now();
    let _seen = world.takes().await;
    stands_up(&kept).await;
    comes_to_rest(&world.phone, &kept).await;

    // While it rests there is nobody to reach for, and the app may end it all the same.
    kept.end();
    assert_eq!(kept.standing(), Standing::Stopped);
    kept.rest();
    kept.try_now();
    world.is_left_alone().await;
    assert_eq!(kept.standing(), Standing::Stopped);
}

/// The host is not there, so the phone is either calling or in a pause when it is to rest.
#[tokio::test]
async fn a_phone_that_looks_for_its_host_rests_too() {
    let relay = relay().await;
    let (endpoint, host) = host_on(&relay).await;
    endpoint.close().await;
    let phone = phone().with_limits(&Limits {
        connect: Duration::from_millis(300),
        ..quick()
    });
    let kept = phone.keep(&host);
    for before in [150, 310] {
        sleep(Duration::from_millis(before)).await;
        assert!(is_open(&phone).await);
        let since = Instant::now();
        comes_to_rest(&phone, &kept).await;
        assert!(since.elapsed() < SOON, "there was nobody to say goodbye to");
        sleep(Duration::from_millis(400)).await;
        assert!(!is_open(&phone).await);
        assert_eq!(kept.standing(), REACHING);
        kept.try_now();
    }
}

/// What the phone has opened since is not this link's to end. What waits for it would otherwise wait
/// for ever, since no time runs while it rests.
#[tokio::test]
async fn a_link_that_the_app_has_left_for_another_ends_also_while_it_rests() {
    let world = world(&quick()).await;
    let (first, _seen) = world.up().await;
    comes_to_rest(&world.phone, &first).await;
    let file = file();
    let (waited, (second, seen)) = both(first.ask(&file), world.up()).await;
    assert_eq!(waited, Err(AskError::NotSent));
    assert_eq!(first.standing(), Standing::Stopped);
    first.rest();
    world.is_left_alone().await;
    assert_eq!(seen.connection.close_reason(), None);

    comes_to_rest(&world.phone, &second).await;
    world.phone.close().await;
    stands(&second, &Standing::Stopped).await;
}

/// The host answers the next request as fits it.
async fn answers_whatever_it_is(host: &Connection) {
    let mut asked = asked(host).await;
    match asked.head.path.as_str() {
        "/api/events" => asked.writes(&head(200, None, None)).await,
        PRESS_PATH => asked.answers(200, r#"{"press":"not_done"}"#).await,
        _ => asked.answers(200, "{}").await,
    }
}

#[tokio::test]
async fn what_waits_for_a_link_does_not_run_out_while_it_rests() {
    // Long enough to be called again in, also on a machine that has much to do.
    let limit = Duration::from_millis(1500);
    let limits = Limits {
        link: limit,
        ..quick()
    };
    let world = world(&limits).await;
    let (kept, _seen) = world.up().await;
    comes_to_rest(&world.phone, &kept).await;
    let host = async {
        // None of what waits wakes it.
        sleep(limit).await;
        world.is_left_alone().await;
        kept.try_now();
        let seen = world.takes().await;
        // One after the other, in whatever order they come.
        answers_whatever_it_is(&seen.connection).await;
        answers_whatever_it_is(&seen.connection).await;
        answers_whatever_it_is(&seen.connection).await;
        seen
    };
    let (file, press) = (file(), press());
    let waits = async { tokio::join!(kept.ask(&file), kept.events(), kept.came_of(&press)) };
    let ((file, events, came_of), _seen) = Box::pin(both(waits, host)).await;
    assert_eq!(file.map(|answer| answer.status), Ok(200));
    assert!(events.is_ok(), "{events:?}");
    assert_eq!(came_of, Ok(crate::CameOf::NotDone));

    comes_to_rest(&world.phone, &kept).await;
    kept.try_now();
    let waited = timeout(PATIENCE, kept.events()).await.expect("an end");
    assert_eq!(waited.err(), Some(AskError::NotSent), "awake, it runs out");
}

#[tokio::test]
async fn a_press_that_was_lost_before_the_rest_is_asked_after_it() {
    let found_out = Duration::from_millis(1500);
    let limits = Limits {
        found_out,
        ..quick()
    };
    let world = world(&limits).await;
    let (kept, seen) = world.up().await;
    let host = async {
        let _sent = asked(&seen.connection).await;
        kept.rest();
        sleep(found_out + found_out / 4).await;
        kept.try_now();
        let again = world.takes().await;
        let after = asked(&again.connection).await;
        assert_eq!(after.head.path, PRESS_PATH);
        after.answers(200, r#"{"press":"not_done"}"#).await;
        again
    };
    let request = call().with_press(press());
    let (answer, _again) = both(kept.ask(&request), host).await;
    assert_eq!(answer, Err(AskError::NotDone));
}

/// iroh waits longer and longer before it dials a relay again that it lost.
#[tokio::test]
async fn a_phone_whose_relay_was_away_for_long_is_through_soon_once_wanted() {
    let relay = relay().await;
    let gate = Gate::to(&relay).await;
    let (endpoint, _) = host_on(&relay).await;
    let phone = phone().with_limits(&patient());
    let kept = phone.keep(&gate.leads_to(&endpoint));
    let seen = takes(&endpoint, welcomes()).await;
    stands_up(&kept).await;

    closes(&seen.connection, CloseCode::Going);
    stands(&kept, &REACHING).await;
    gate.shuts();
    gate.is_tried_less_often_than(SOON).await;
    gate.opens();
    let since = Instant::now();
    kept.try_now();
    let _seen = takes(&endpoint, welcomes()).await;
    stands_up(&kept).await;
    assert!(since.elapsed() < SOON, "{:?}", since.elapsed());
}

/// Ten wishes, as far apart as an app gives them that comes back to the front.
async fn wishes(kept: &Kept) {
    for _ in 0..10 {
        kept.try_now();
        sleep(Duration::from_millis(10)).await;
    }
}

/// Waits until one connection goes through `gate`, and that for a while.
async fn one_goes_through(gate: &Gate) {
    while !stays(Duration::from_secs(1), || gate.passing() == 1).await {
        sleep(Duration::from_millis(5)).await;
    }
}

/// Two with one key would take the relay from each other, and the phone would lose its link.
#[tokio::test]
async fn ten_wishes_in_a_row_make_one_new_endpoint_and_the_old_one_is_gone() {
    let relay = relay().await;
    let gate = Gate::to(&relay).await;
    let (endpoint, _) = host_on(&relay).await;
    let phone = phone().with_limits(&Limits {
        young: Limits::default().young,
        ..patient()
    });
    let kept = phone.keep(&gate.leads_to(&endpoint));
    let seen = takes(&endpoint, welcomes()).await;
    stands_up(&kept).await;
    assert_eq!(phone.caller.endpoints(), 1);
    closes(&seen.connection, CloseCode::NotUnderstood);
    stands(&kept, &REACHING).await;

    let (_seen, ()) = both(takes(&endpoint, welcomes()), wishes(&kept)).await;
    stands_up(&kept).await;
    let settles = timeout(PATIENCE, one_goes_through(&gate)).await;
    settles.expect("the relay sees one endpoint");
    assert_eq!(phone.caller.endpoints(), 2, "the old one and a new one");
}

#[tokio::test]
async fn a_wish_breaks_off_a_try_that_is_no_longer_young() {
    let relay = relay().await;
    let gate = Gate::to(&relay).await;
    let (endpoint, _) = host_on(&relay).await;
    let young = Duration::from_millis(500);
    let phone = phone().with_limits(&Limits { young, ..patient() });
    gate.shuts();
    let kept = phone.keep(&gate.leads_to(&endpoint));
    sleep(young / 2).await;
    kept.try_now();
    sleep(young / 4).await;
    assert_eq!(phone.caller.endpoints(), 1, "it is young");

    sleep(young).await;
    let first = phone.caller.bound().await;
    gate.opens();
    kept.try_now();
    let back = timeout(SOON, takes(&endpoint, welcomes())).await;
    let _seen = back.expect("the next begins at once");
    stands_up(&kept).await;
    assert_ne!(phone.caller.bound().await, first, "over a new endpoint");
}

/// Waits until `phone` has another endpoint than the `old` one.
async fn opens_another(phone: &Phone, old: Option<SocketAddr>) {
    while [old, None].contains(&phone.caller.bound().await) {
        sleep(Duration::from_millis(5)).await;
    }
}

/// Its relay may be one that iroh waits to dial again.
#[tokio::test]
async fn a_try_over_an_old_endpoint_is_broken_off_however_young() {
    let limits = Limits {
        pause: Duration::from_millis(20),
        young: PATIENCE,
        ..patient()
    };
    let world = world(&limits).await;
    let (kept, _seen) = world.up().await;
    let old = world.phone.caller.bound().await;
    // Nobody is there from now on, and so the try goes on and on.
    world.endpoint.close().await;
    stands(&kept, &REACHING).await;
    sleep(Duration::from_millis(200)).await;
    assert_eq!(world.phone.caller.bound().await, old);
    kept.try_now();
    let anew = timeout(SOON, opens_another(&world.phone, old)).await;
    anew.expect("a new endpoint");
}

/// Two with one key would take the relay from each other.
#[tokio::test]
async fn nothing_of_the_old_endpoint_runs_any_more_as_a_new_one_begins() {
    let world = world(&patient()).await;
    let (_kept, _seen) = world.up().await;
    let caller = &world.phone.caller;
    let mut old = caller.relay_status().await.expect("an endpoint");
    assert!(caller.begins_anew(caller.turn()).await);
    let runs = tokio::select! {
        biased;
        ended = old.updated() => ended.is_ok(),
        () = ready(()) => true,
    };
    assert!(!runs);
}

/// The app closes the phone on one thread while a call goes on, on another, that has just seen that it
/// is still wanted. A link that is kept, an unpairing and the wait for a yes all call in these steps.
/// Nobody would close an endpoint opened after that, and a host that is not shown would have a link.
#[tokio::test]
async fn a_call_that_the_app_closed_the_phone_under_opens_no_endpoint() {
    let world = world(&patient()).await;
    let caller = &world.phone.caller;
    let turn = caller.next_turn();
    let mut earlier = caller.held(turn).await.expect("it is wanted");
    world.phone.close().await;
    let reached = timeout(SOON, caller.reach(turn, &mut earlier, &world.host)).await;
    assert_eq!((caller.bound().await, caller.endpoints()), (None, 0));
    let error = reached.expect("at once").expect_err("no endpoint");
    assert_eq!(error, ReachError::NotReached(Unreached::Phone));
}

/// The phone is told of the change, and its link goes another way or none.
#[tokio::test]
async fn a_link_on_which_nobody_answers_a_look_is_replaced_after_two_seconds() {
    let world = world(&patient()).await;
    let (kept, seen) = world.up().await;
    let since = Instant::now();
    kept.try_now();
    let looks = asked(&seen.connection).await;
    assert_eq!(looks.head.path, "/api");
    let _again = world.takes().await;
    stands_up(&kept).await;
    let took = since.elapsed();
    assert!((SOON..SOON * 2).contains(&took), "{took:?}");
}

#[tokio::test]
async fn a_link_that_is_young_is_not_even_looked_at() {
    let limits = Limits {
        young: Duration::from_millis(500),
        ..patient()
    };
    let world = world(&limits).await;
    let (kept, seen) = world.up().await;
    kept.try_now();
    let looked = timeout(Duration::from_millis(300), asked(&seen.connection)).await;
    assert!(looked.is_err(), "it was looked at");
    sleep(Duration::from_millis(300)).await;
    kept.try_now();
    answers_a_look(&seen.connection).await;
    assert_eq!(seen.connection.close_reason(), None);
}

/// Quick to doubt a link over which something waits for its answer.
fn doubtful() -> Limits {
    Limits {
        // The look itself is to be answered within this.
        unanswered: Duration::from_millis(500),
        ..patient()
    }
}

#[tokio::test]
async fn a_host_that_is_slow_to_answer_is_looked_at_once_and_keeps_its_link() {
    let world = world(&doubtful()).await;
    let (kept, seen) = world.up().await;
    let host = async {
        let slow = asked(&seen.connection).await;
        answers_a_look(&seen.connection).await;
        let again = timeout(Duration::from_secs(1), asked(&seen.connection)).await;
        assert!(again.is_err(), "once is enough");
        slow.answers(200, "{}").await;
    };
    let request = call();
    let (answer, ()) = both(kept.ask(&request), host).await;
    assert_eq!(answer.map(|answer| answer.status), Ok(200));
    assert_eq!(seen.connection.close_reason(), None);
}

/// The user pressed something, and the host's machine is asleep since a moment ago.
#[tokio::test]
async fn a_host_that_answers_neither_a_press_nor_a_look_is_given_up() {
    let world = world(&doubtful()).await;
    let (kept, seen) = world.up().await;
    let host = async {
        let _sent = asked(&seen.connection).await;
        let _looks = asked(&seen.connection).await;
        let again = world.takes().await;
        let after = asked(&again.connection).await;
        assert_eq!(after.head.path, PRESS_PATH);
        after.answers(200, r#"{"press":"answer_gone"}"#).await;
        again
    };
    let request = call().with_press(press());
    let since = Instant::now();
    let (answer, _again) = both(kept.ask(&request), host).await;
    assert_eq!(answer, Err(AskError::AnswerGone));
    assert!(since.elapsed() < SOON * 2, "{:?}", since.elapsed());
}

/// What `goes_on` comes to while the events are asked for as the host's page does by itself: again
/// and again while there are none, and at once when the link stands in another way.
async fn beside_the_page<T>(kept: &Kept, goes_on: impl Future<Output = T>) -> T {
    let a_while = Duration::from_millis(50);
    let asks = async {
        loop {
            let known = kept.standing();
            let _given_up = timeout(a_while, kept.events()).await;
            let _changed = timeout(a_while, kept.standing_after(&known)).await;
        }
    };
    tokio::select! {
        came = goes_on => came,
        never = asks => never,
    }
}

/// Lets the phone's next call in only to close it, and gives when that was.
async fn lets_in_only_to_close(world: &World) -> Instant {
    let seen = world.takes().await;
    let came = Instant::now();
    closes(&seen.connection, CloseCode::Going);
    came
}

#[tokio::test]
async fn a_host_that_lets_in_only_to_close_is_called_less_and_less_however_often_the_page_asks() {
    let pause = Duration::from_millis(500);
    let world = world(&Limits { pause, ..quick() }).await;
    let kept = world.phone.keep(&world.host);
    let calls = async {
        [
            lets_in_only_to_close(&world).await,
            lets_in_only_to_close(&world).await,
            lets_in_only_to_close(&world).await,
            lets_in_only_to_close(&world).await,
        ]
    };
    let [first, second, third, fourth] = beside_the_page(&kept, calls).await;
    let apart = [second - first, third - second, fourth - third];
    let mut least = apart.iter().zip([pause, pause * 2, pause * 4]);
    assert!(least.all(|(apart, least)| *apart >= least), "{apart:?}");
    assert_eq!(world.phone.caller.endpoints(), 1);
}

/// A pause starts over only together with a new endpoint, so there is none.
#[tokio::test]
async fn no_pause_starts_over_because_the_page_asks_while_the_host_is_gone() {
    let limits = Limits {
        connect: Duration::from_millis(200),
        ..quick()
    };
    let world = world(&limits).await;
    world.endpoint.close().await;
    let kept = world.phone.keep(&world.host);
    let gone = Standing::Reaching(Some(ReachError::NotReached(Unreached::NoAnswer)));
    stands(&kept, &gone).await;
    beside_the_page(&kept, sleep(SOON)).await;
    assert_eq!(world.phone.caller.endpoints(), 1);
    assert_eq!(kept.standing(), gone);
}

/// What the phone hears of a host it finds behind `gate`, where nobody is.
async fn hears_behind(gate: &Gate) -> ReachError {
    let (gone, _) = host_on(&relay().await).await;
    let phone = phone().with_limits(&Limits {
        connect: Duration::from_secs(6),
        // Longer than iroh's own look at the relays takes, which is five seconds at most.
        named: Duration::from_millis(5500),
        ..Limits::default()
    });
    let reached = timeout(PATIENCE, phone.reach(&gate.leads_to(&gone))).await;
    reached.expect("an end").expect_err("nobody is there")
}

#[tokio::test]
async fn a_host_is_not_blamed_where_no_relay_was_reached() {
    let relay = relay().await;
    let (open, shut) = tokio::join!(Gate::to(&relay), Gate::to(&relay));
    shut.shuts();
    let (open, shut) = tokio::join!(hears_behind(&open), hears_behind(&shut));
    assert_eq!(open, ReachError::NotReached(Unreached::NoAnswer));
    assert_eq!(shut, ReachError::NotReached(Unreached::NoRelay));
}

/// Such a relay runs without TLS here, where no [`crate::Host`] may be: so the phone's endpoint alone
/// calls. It has the time that a try has, since iroh may say so only with a later dial (`relay.rs`).
#[tokio::test]
async fn a_relay_that_takes_no_version_of_this_iroh_is_told_apart() {
    let url = refusing_relay().await;
    let endpoint = phones_endpoint(&url, &LooksUp::Iroh).await;
    let nobody = iroh::EndpointId::from_bytes(&PhoneKey::generate().public()).expect("a key");
    let at = iroh::EndpointAddr::new(nobody).with_relay_url(url);
    let calls = async {
        tokio::select! {
            called = endpoint.connect(at, swarmed_protocol::ALPN) => {
                panic!("nobody is there: {called:?}")
            }
            () = is_refused(endpoint.home_relay_status()) => {}
        }
    };
    let limits = Limits::default();
    let mut way = Way::default();
    let calls = way.beside((endpoint.home_relay_status(), limits.named), calls);
    let said = timeout(limits.connect, calls).await;
    said.expect("iroh says it before a try is over");
    let nobody = ReachError::NotReached(Unreached::NoAnswer);
    let refuses = ReachError::NotReached(Unreached::RelayRefuses);
    assert_eq!(way.explains(nobody), refuses);
}

/// Waits until iroh says that the relay takes none of its versions.
async fn is_refused(mut status: impl Watcher<Value = Vec<RelayStatus>>) {
    let refuses = |now: Vec<RelayStatus>| now.iter().any(RelayStatus::is_protocol_incompatible);
    while !refuses(status.get()) {
        status.updated().await.expect("the endpoint is open");
    }
}
