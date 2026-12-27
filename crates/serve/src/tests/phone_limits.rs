//! How much a paired phone may ask for at once, and for how long: by a caller that opens streams
//! without end, sends slowly or not at all, says that more comes than may, and takes nothing.

use std::sync::Arc;
use std::time::{Duration, Instant};

use iroh::SecretKey;
use serde_json::{Value, json};
use swarmed_phone::PhoneKey;
use swarmed_protocol::frame;
use tokio::time::{sleep, timeout};

use super::phone_raw::{Exchange, HeldUp, RawPhone, after, call, framed, get, press, pressed};
use super::phone_world::{Relay, Running, Ui, Valve, World, asking, behind, relay, through, world};
use super::views::DOCUMENT;
use crate::Assets;
use crate::desk::Desk;
use crate::phone::RequestLimits;
use crate::server::MAX_BODY_BYTES;

/// How long a picture is that no phone takes at once.
const PICTURE: usize = 4 * 1024 * 1024;

/// The UI's files with that picture among them, which nothing compresses.
struct Pictures;

impl Assets for Pictures {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        match path {
            "large.png" => Some((vec![7; PICTURE], "image/png".to_owned())),
            _ => Ui.get(path),
        }
    }
}

/// How long a large body is here: longer than a stream may bring unread.
const LARGE: usize = 1024 * 1024;

/// Short enough to be waited for.
const SHORT: Duration = Duration::from_millis(400);

/// A host on a relay with these limits.
struct Limited {
    host: World,
    relay: Relay,
    desk: Arc<Desk>,
    _up: Running,
}

impl Limited {
    async fn new(limits: RequestLimits) -> Self {
        let host = world();
        host.pair(&PhoneKey::generate());
        let relay = relay().await;
        let desk = host.desk(Pictures);
        let up = host.up_with(&desk, asking(&relay.map, limits)).await;
        Self {
            host,
            relay,
            desk,
            _up: up,
        }
    }

    /// A newly paired phone that is in.
    async fn phone(&self) -> RawPhone {
        self.taking(1024 * 1024).await
    }

    /// The same, which takes no more than `bytes` of an answer before it reads them.
    async fn taking(&self, bytes: u32) -> RawPhone {
        let key = PhoneKey::generate();
        self.host.pair(&key);
        RawPhone::taking(&self.host, &self.relay, &key, bytes).await
    }

    /// The same, which has no way but through the relay, behind `valve`, and so can call again while
    /// it is in.
    async fn behind(&self, valve: &Valve) -> RawPhone {
        let key = PhoneKey::generate();
        self.host.pair(&key);
        let key = SecretKey::from_bytes(&key.to_bytes());
        let at = through(&self.relay, self.host.id());
        RawPhone::with(behind(valve, &self.relay, key).await, at).await
    }
}

/// The arguments of a call that hands out a document. Such calls run in order, one after another.
fn view() -> String {
    json!({ "document": DOCUMENT }).to_string()
}

/// The same, as long as a large body.
fn large_view() -> String {
    let view = view();
    let rest = " ".repeat(LARGE - view.len());
    view + &rest
}

/// Has `phone` make such a call.
async fn views(phone: &RawPhone, view: &str) -> Exchange {
    let mut exchange = phone.begins(&call("view_put", view.len())).await;
    exchange.says(view.as_bytes()).await;
    exchange
}

/// The same, once it has its place and its room.
async fn runs(phone: &RawPhone, view: &str) -> Exchange {
    let mut exchange = views(phone, view).await;
    exchange.is_taken().await;
    exchange
}

/// The same from its head to the end of its answer, which has to be a good one.
async fn handed(phone: &RawPhone, view: &str) {
    answered_with(views(phone, view).await, 200).await;
}

async fn answered_with(exchange: Exchange, status: u16) {
    let answered = exchange.answer().await;
    assert_eq!(answered.head.status, status, "{:?}", answered.head);
}

/// Sees that the phone's connection is as it was.
async fn still_served(phone: &RawPhone) {
    assert_eq!(phone.asks(&get("file", "/")).await.head.status, 200);
}

/// How many streams a connection has with [`two_places`].
const TEN: usize = 10;

fn two_places() -> RequestLimits {
    RequestLimits {
        of_connection: 2,
        ..RequestLimits::default()
    }
}

/// Requests that are refused before they take a place, each with its status: four kinds, `rounds`
/// times over. Of the third the body is still to come.
fn refusals(rounds: usize) -> impl Iterator<Item = (Value, u16)> {
    let kinds = || {
        [
            (json!("no head"), 400),
            (call("no_such_command", 0), 404),
            (call("view_put", MAX_BODY_BYTES + 1), 413),
            (get("no such door", "/"), 404),
        ]
    };
    std::iter::repeat_with(kinds).take(rounds).flatten()
}

/// How many streams `phone` can still have at once: it waits for `sure` of them, and takes what more
/// there is.
///
/// A phone may not know of its last free one. iroh tells it of streams that are free again only once
/// there are more than an eighth of all since it last did, so of ten it says nothing of a single one.
/// Whether one is left over like that is a matter of when the others were told of.
async fn streams_left(phone: &RawPhone, sure: usize) -> usize {
    let mut held = Vec::new();
    for _ in 0..sure {
        held.push(phone.stream().await);
    }
    let mut further = Vec::new();
    while further.len() <= TEN
        && let Ok(stream) = timeout(SHORT, phone.connection.open_bi()).await
    {
        further.push(stream.expect("the connection stays"));
    }
    held.len() + further.len()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_has_so_many_places_and_only_what_costs_something_waits_for_one() {
    let limited = Limited::new(two_places()).await;
    let phone = limited.phone().await;
    let held = HeldUp::new(&limited.desk).await;
    let running = [runs(&phone, &view()).await, runs(&phone, &view()).await];
    let mut waiting = [
        phone.begins(&get("file", "/")).await,
        phone.begins(&get("view", "/")).await,
        views(&phone, &view()).await,
    ];
    for exchange in &mut waiting {
        assert!(exchange.is_silent().await);
    }
    // Twice each: were one kind to keep its streams, too few would be left.
    for (refused, status) in refusals(2) {
        answered_with(phone.begins(&refused).await, status).await;
    }
    let left = streams_left(&phone, 4).await;
    assert!(left <= 5, "it has {left} streams beside the five it holds");

    drop(held);
    for exchange in running {
        answered_with(exchange, 200).await;
    }
    for (exchange, status) in waiting.into_iter().zip([200, 404, 200]) {
        answered_with(exchange, status).await;
    }
}

/// Were a refused one to keep its stream, if only now and then, the phone would have fewer and fewer,
/// and in the end wait for one for good.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_that_is_refused_gives_its_stream_back_however_often_it_is_made() {
    let limited = Limited::new(two_places()).await;
    let phone = limited.phone().await;
    for (refused, status) in refusals(100) {
        answered_with(phone.begins(&refused).await, status).await;
    }
    let left = streams_left(&phone, TEN - 1).await;
    assert!(left <= TEN, "it has {left} streams");
}

/// By these the phone finds out that its link is good, and what became of what it pressed: were they
/// to wait too, it would give up a good link, and with it all that runs over it.
#[tokio::test(flavor = "multi_thread")]
async fn with_all_places_held_a_phone_still_looks_listens_and_asks_after_its_presses() {
    let quick = RequestLimits {
        room: SHORT,
        ..RequestLimits::default()
    };
    let limited = Limited::new(quick).await;
    let valve = Valve::new().await;
    let first = limited.behind(&valve).await;
    let held = HeldUp::new(&limited.desk).await;
    let runs_long = press(&limited.desk, "runs-for-a-long-time");
    let view = view();
    let mut running = first
        .begins(&pressed("view_put", view.len(), &runs_long))
        .await;
    running.says(view.as_bytes()).await;
    let mut all = vec![running];
    for _ in 1..quick.of_phone {
        all.push(runs(&first, &view).await);
    }

    // What a command holds is held when the phone calls again, too.
    let second = first.again().await;
    let mut asked_after = second.begins(&after(&runs_long)).await;
    for (phone, key) in [
        (&first, "one-too-many-here"),
        (&second, "one-too-many-there"),
    ] {
        assert_eq!(phone.asks(&get("call", "/api")).await.head.status, 200);
        let mut events = phone.begins(&get("call", "/api/events")).await;
        assert_eq!(events.heard().await.expect("listens").head.status, 200);
        let never = press(&limited.desk, "never-arrived-here");
        let came_of = phone.asks(&after(&never)).await;
        assert_eq!(came_of.json()["press"], "not_done");

        let begun = Instant::now();
        let further = pressed("view_put", view.len(), &press(&limited.desk, key));
        let refused = phone.asks_with(&further, view.as_bytes()).await;
        assert_eq!(refused.head.status, 503);
        assert!(refused.error().contains("still working"));
        assert!(begun.elapsed() >= SHORT, "it did not wait");
    }
    assert!(asked_after.is_silent().await, "it runs still");

    drop(held);
    for exchange in all {
        answered_with(exchange, 200).await;
    }
    assert_eq!(asked_after.answer().await.json()["press"], "done");
    for key in ["one-too-many-here", "one-too-many-there"] {
        let again = pressed("view_put", view.len(), &press(&limited.desk, key));
        let done = second.asks_with(&again, view.as_bytes()).await;
        assert_eq!(done.head.status, 200, "{key} was used up");
    }
}

/// It could otherwise have more and more done by calling again and again.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_phone_asked_for_counts_until_it_is_done_whatever_becomes_of_its_connection() {
    let one = RequestLimits {
        of_phone: 1,
        ..RequestLimits::default()
    };
    let limited = Limited::new(one).await;
    let valve = Valve::new().await;
    let first = limited.behind(&valve).await;
    let held = HeldUp::new(&limited.desk).await;
    let running = runs(&first, &view()).await;

    let second = first.again().await;
    let mut waits = second.begins(&get("file", "/")).await;
    assert!(waits.is_silent().await, "the phone has two at once");
    still_served(&limited.phone().await).await;

    drop(running);
    first.connection.close(0_u32.into(), b"");
    assert!(waits.is_silent().await, "the command still runs");
    drop(held);
    answered_with(waits, 200).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_head_has_to_come_whole_and_in_time() {
    let quick = RequestLimits {
        head: SHORT,
        ..RequestLimits::default()
    };
    let limited = Limited::new(quick).await;
    let phone = limited.phone().await;
    let head = framed(&get("file", "/"));
    for part in [0, 2, frame::PREFIX, head.len() - 1] {
        let mut exchange = phone.stream().await;
        // iroh tells the host of a stream only once something was said on it.
        exchange.says(&head[..part.max(1)]).await;
        answered_with(exchange, 408).await;
    }
    // Neither does a little at a time help.
    let mut exchange = phone.stream().await;
    let begun = Instant::now();
    for byte in &head[..20] {
        exchange.says(&[*byte]).await;
        sleep(SHORT / 10).await;
    }
    answered_with(exchange, 408).await;
    assert!(begun.elapsed() >= SHORT);
    still_served(&phone).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_body_has_to_keep_coming_and_to_come_whole_in_time() {
    let quick = RequestLimits {
        body_silence: SHORT,
        body: 3 * SHORT,
        ..RequestLimits::default()
    };
    let limited = Limited::new(quick).await;
    let phone = limited.phone().await;
    let mut stops = phone.begins(&call("view_put", 100)).await;
    stops.says(b"{").await;
    let begun = Instant::now();
    answered_with(stops, 408).await;
    assert!(begun.elapsed() < 3 * SHORT, "{:?}", begun.elapsed());

    let mut trickles = phone.begins(&call("view_put", 1000)).await;
    let begun = Instant::now();
    for _ in 0..20 {
        trickles.says(b" ").await;
        sleep(SHORT / 4).await;
    }
    answered_with(trickles, 408).await;
    assert!(begun.elapsed() >= 3 * SHORT);
    still_served(&phone).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_body_is_as_long_as_its_head_says_and_no_longer_than_over_http() {
    let limited = Limited::new(RequestLimits::default()).await;
    let phone = limited.phone().await;
    // By the length alone: nothing of it was sent.
    for length in [json!(MAX_BODY_BYTES + 1), json!(u64::MAX)] {
        let mut head = call("view_put", 0);
        head["length"] = length;
        let refused = phone.begins(&head).await.answer().await;
        assert_eq!(refused.head.status, 413);
        assert!(refused.error().contains("8 MB"), "{}", refused.error());
    }
    let view = view();
    let head = call("view_put", view.len() + 1);
    let cut_off = phone.asks_with(&head, view.as_bytes()).await;
    assert_eq!(cut_off.head.status, 400);
    // What comes behind it is never read.
    let more = format!("{view}{view}");
    let head = call("view_put", view.len());
    assert_eq!(
        phone.asks_with(&head, more.as_bytes()).await.head.status,
        200
    );

    let mut largest = view.into_bytes();
    largest.resize(MAX_BODY_BYTES, b' ');
    let head = call("view_put", MAX_BODY_BYTES);
    let answer = phone.asks_with(&head, &largest).await;
    assert_eq!(answer.head.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_body_with_no_room_waits_a_while_and_is_refused() {
    let length = view().len();
    let little = RequestLimits {
        bodies_of_phone: length + 10,
        small_body: 0,
        room: SHORT,
        ..RequestLimits::default()
    };
    let limited = Limited::new(little).await;
    let phone = limited.phone().await;
    let held = HeldUp::new(&limited.desk).await;
    let running = runs(&phone, &view()).await;
    let begun = Instant::now();
    let refused = views(&phone, &view()).await.answer().await;
    assert_eq!(refused.head.status, 503);
    assert_ne!(refused.error(), "");
    assert!(begun.elapsed() >= SHORT, "it did not wait");
    // Another phone has room of its own, and one that needs little finds it.
    let another = limited.phone().await;
    let other = runs(&another, &view()).await;
    let small = phone.asks_with(&call("overview", 2), b"{}").await;
    assert_eq!(small.head.status, 200);
    drop(held);
    for exchange in [running, other] {
        answered_with(exchange, 200).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_body_that_finds_room_in_time_is_taken() {
    let little = RequestLimits {
        bodies_of_phone: view().len(),
        small_body: 0,
        ..RequestLimits::default()
    };
    let limited = Limited::new(little).await;
    let phone = limited.phone().await;
    let held = HeldUp::new(&limited.desk).await;
    let running = runs(&phone, &view()).await;
    let mut waits = views(&phone, &view()).await;
    assert!(waits.is_silent().await);
    drop(held);
    for exchange in [running, waits] {
        answered_with(exchange, 200).await;
    }
}

/// Limits under which one large body takes all the room there is.
fn room_for_one() -> RequestLimits {
    RequestLimits {
        bodies_of_phone: LARGE,
        bodies_in_all: LARGE,
        ..RequestLimits::default()
    }
}

/// What the user taps must not wait for pictures that are on their way.
#[tokio::test(flavor = "multi_thread")]
async fn a_press_is_answered_while_large_bodies_of_the_same_connection_wait_for_room() {
    let limited = Limited::new(room_for_one()).await;
    let phone = limited.phone().await;
    let held = HeldUp::new(&limited.desk).await;
    let large = large_view();
    let running = runs(&phone, &large).await;
    let presses = async {
        sleep(SHORT).await;
        let press = press(&limited.desk, "beside-large-ones");
        let begun = Instant::now();
        let press = pressed("overview", 2, &press);
        assert_eq!(phone.asks_with(&press, b"{}").await.head.status, 200);
        assert_soon(begun);
        drop(held);
    };
    tokio::join!(handed(&phone, &large), handed(&phone, &large), presses);
    answered_with(running, 200).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_small_call_is_answered_while_a_large_body_of_another_phone_waits_for_room() {
    let limited = Limited::new(room_for_one()).await;
    let (phone, waits) = (limited.phone().await, limited.phone().await);
    let another = limited.phone().await;
    let held = HeldUp::new(&limited.desk).await;
    let large = large_view();
    let running = runs(&phone, &large).await;
    let calls = async {
        sleep(SHORT).await;
        let begun = Instant::now();
        let small = another.asks_with(&call("overview", 2), b"{}").await;
        assert_eq!(small.head.status, 200);
        assert_soon(begun);
        drop(held);
    };
    tokio::join!(handed(&waits, &large), calls);
    answered_with(running, 200).await;
}

/// Sees that what `begun` then did not wait for room.
fn assert_soon(begun: Instant) {
    let took = begun.elapsed();
    assert!(took < RequestLimits::default().room / 2, "{took:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_nobody_takes_is_given_up_and_holds_nobody_up() {
    let quick = RequestLimits {
        answer_silence: 2 * SHORT,
        ..RequestLimits::default()
    };
    let limited = Limited::new(quick).await;
    let phone = limited.taking(16 * 1024).await;
    let mut untaken = phone.begins(&get("file", "/large.png")).await;
    sleep(SHORT / 2).await;
    still_served(&phone).await;
    sleep(3 * SHORT).await;
    assert!(untaken.breaks_off().await, "it ended as if it were whole");
    still_served(&phone).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_is_taken_a_little_at_a_time_is_given_up_too() {
    let quick = RequestLimits {
        answer_silence: 2 * SHORT,
        answer: 5 * SHORT,
        ..RequestLimits::default()
    };
    let limited = Limited::new(quick).await;
    let phone = limited.taking(4 * 1024).await;
    let mut slow = phone.begins(&get("file", "/large.png")).await;
    let begun = Instant::now();
    while slow.next().await.is_some() {
        sleep(Duration::from_millis(2)).await;
    }
    let took = begun.elapsed();
    assert!(took >= 5 * SHORT, "it was given up after {took:?}");
    still_served(&phone).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_large_answer_that_is_taken_comes_whole() {
    let limited = Limited::new(RequestLimits::default()).await;
    let phone = limited.taking(64 * 1024).await;
    let picture = phone.asks(&get("file", "/large.png")).await;
    assert_eq!(picture.head.coding, None);
    assert!(picture.body == vec![7; PICTURE], "it is another picture");
}
