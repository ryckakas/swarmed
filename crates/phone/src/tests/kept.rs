//! A link that is kept up, by a host that goes and comes back.

use std::pin::pin;
use std::time::Duration;

use iroh::endpoint::Connection;
use iroh::{Endpoint, SecretKey};
use swarmed_protocol::{CloseCode, Hello, PRESS_PATH};
use tokio::time::{Instant, sleep, timeout};

use super::served::{asked, begun, both, closes, head, json, press};
use super::{
    Does, PATIENCE, Relay, Seen, closed_with, connection, direct, endpoint_on, found_at, framed,
    hello, host_on, machine, phone, reaches, relay, takes, welcome, welcomes,
};
use crate::call::Limits;
use crate::{
    Answer, AskError, CameOf, Code, Events, Host, Kept, Pairing, Phone, Press, ReachError, Request,
    Side, Standing, Way,
};

/// So long that nothing here waits for it: what happens all the same, the app had tried.
const NEVER: Duration = Duration::from_secs(3600);

/// How each link here stands while it is up, whichever way it goes.
fn is_up(standing: &Standing) -> bool {
    matches!(standing, Standing::Up { welcome: said, .. } if *said == welcome(&[1]))
}

pub(super) struct World {
    pub(super) phone: Phone,
    pub(super) endpoint: Endpoint,
    pub(super) host: Host,
    pub(super) relay: Relay,
}

/// Quick to reach again, and patient with this machine. The way of a link stays its first.
pub(super) fn quick() -> Limits {
    Limits {
        pause: Duration::from_millis(20),
        way_holds: NEVER,
        ..Limits::default()
    }
}

/// Reaches again only when the app wants it, and then however short a time ago it last did.
pub(super) fn patient() -> Limits {
    Limits {
        pause: NEVER,
        way_holds: NEVER,
        young: Duration::ZERO,
        ..Limits::default()
    }
}

pub(super) async fn world(limits: &Limits) -> World {
    let relay = relay().await;
    let (endpoint, host) = host_on(&relay).await;
    World {
        phone: phone().with_limits(limits),
        endpoint,
        host,
        relay,
    }
}

impl World {
    /// Takes the phone's next connection, and welcomes it.
    pub(super) async fn takes(&self) -> Seen {
        takes(&self.endpoint, welcomes()).await
    }

    /// A link that is kept, and is up.
    pub(super) async fn up(&self) -> (Kept, Seen) {
        let kept = self.phone.keep(&self.host);
        let seen = self.takes().await;
        stands_up(&kept).await;
        (kept, seen)
    }

    /// The phone makes no call, for much longer than it would wait before one.
    pub(super) async fn is_left_alone(&self) {
        let called = timeout(Duration::from_millis(400), connection(&self.endpoint)).await;
        assert!(called.is_err(), "the phone still calls");
    }
}

/// Waits until `kept` stands as `is` says, and gives how.
async fn comes_to(kept: &Kept, is: impl Fn(&Standing) -> bool) -> Standing {
    let comes_to = async {
        let mut standing = kept.standing();
        while !is(&standing) {
            standing = kept.standing_after(&standing).await;
        }
        standing
    };
    let comes_to = timeout(PATIENCE, comes_to).await;
    comes_to.unwrap_or_else(|_| panic!("it stands as {:?}", kept.standing()))
}

/// Waits until `kept` stands as `known`.
pub(super) async fn stands(kept: &Kept, known: &Standing) {
    comes_to(kept, |standing| standing == known).await;
}

/// Waits until the link is up, and gives how it stands then.
pub(super) async fn stands_up(kept: &Kept) -> Standing {
    comes_to(kept, is_up).await
}

pub(super) fn file() -> Request {
    Request::file("/index.html")
}

pub(super) fn call() -> Request {
    Request::call("session_send", r#"{"text":"Go on."}"#)
}

/// The next thing the host is asked is what this asks, so nothing else was.
pub(super) async fn nothing_more_was_asked(kept: &Kept, host: &Connection) {
    let answers = async {
        let asked = asked(host).await;
        assert_eq!(asked.head.path, "/api");
        asked.answers(200, "{}").await;
    };
    let listing = Request::listing();
    let (answer, ()) = both(kept.ask(&listing), answers).await;
    assert_eq!(answer.map(|answer| answer.status), Ok(200));
}

#[tokio::test]
async fn a_lost_link_is_made_again_and_the_app_told_how_it_stands() {
    let world = world(&quick()).await;
    let kept = world.phone.keep(&world.host);
    assert_eq!(kept.standing(), Standing::Reaching(None));
    let mut seen = world.takes().await;
    for code in [CloseCode::Going, CloseCode::NotUnderstood] {
        let up = stands_up(&kept).await;
        closes(&seen.connection, code);
        let lost = timeout(PATIENCE, kept.standing_after(&up)).await;
        assert_eq!(lost.expect("the loss is told"), Standing::Reaching(None));
        seen = world.takes().await;
    }
    stands_up(&kept).await;
    nothing_more_was_asked(&kept, &seen.connection).await;
}

#[tokio::test]
async fn a_host_that_cannot_say_now_is_tried_again() {
    let world = world(&quick()).await;
    let kept = world.phone.keep(&world.host);
    for _ in 0..3 {
        let code = CloseCode::TryAgain.number();
        takes(&world.endpoint, Does::Closes(code)).await;
        stands(&kept, &Standing::Reaching(Some(ReachError::TryAgain))).await;
    }
    let _seen = world.takes().await;
    stands_up(&kept).await;
}

#[tokio::test]
async fn only_what_is_certain_ends_it() {
    let quick = quick();
    let (before, amid, apart) = tokio::join!(world(&quick), world(&quick), world(&quick));
    let revoked = Standing::Over(ReachError::NotPaired);
    let code = CloseCode::NotPaired;

    let kept = before.phone.keep(&before.host);
    takes(&before.endpoint, Does::Closes(code.number())).await;
    stands(&kept, &revoked).await;
    for request in [file(), call()] {
        assert_eq!(kept.ask(&request).await, Err(AskError::NotPaired));
    }
    kept.end();
    assert_eq!(kept.standing(), revoked, "the app still has to hear of it");

    let (kept_amid, seen) = amid.up().await;
    closes(&seen.connection, code);
    stands(&kept_amid, &revoked).await;

    let kept_apart = apart.phone.keep(&apart.host);
    let newer = Does::Says(hello(&Hello::Welcome(welcome(&[91]))));
    let _seen = takes(&apart.endpoint, newer).await;
    let does_not_fit = Standing::Over(ReachError::VersionsDoNotFit {
        older: Side::App,
        host_version: "0.4.40".into(),
        host_speaks: vec![91],
    });
    stands(&kept_apart, &does_not_fit).await;
    assert_eq!(kept_apart.ask(&file()).await, Err(AskError::NotSent));

    tokio::join!(
        before.is_left_alone(),
        amid.is_left_alone(),
        apart.is_left_alone()
    );
}

/// "Not paired" in anything but the host's own word or code for it would have the app forget the
/// host, and an end that nobody meant would leave the user with a page that never comes back.
#[tokio::test]
async fn whatever_else_a_host_says_it_is_tried_again() {
    let world = world(&quick()).await;
    let kept = world.phone.keep(&world.host);
    let unpaired = br#"{"hello":"no_longer_paired","version":"0.9.0","speaks":[1]}"#;
    for does in [
        Does::Closes(4711),
        Does::Closes(0),
        Does::Says(framed(unpaired)),
        Does::Says(framed(br#"{"hello":"welcome"}"#)),
        Does::Says(framed(br#"["not_paired"]"#)),
        Does::Says(vec![0xff; 64]),
        Does::Refuses(framed(unpaired), 4711),
    ] {
        takes(&world.endpoint, does).await;
        stands(&kept, &Standing::Reaching(Some(ReachError::TryAgain))).await;
    }
    let seen = world.takes().await;
    stands_up(&kept).await;
    seen.connection.close(4711_u32.into(), b"not paired");
    stands(&kept, &Standing::Reaching(None)).await;
    let _again = world.takes().await;
    stands_up(&kept).await;
}

#[tokio::test]
async fn without_a_link_what_only_reads_waits_and_a_call_does_not() {
    let world = world(&quick()).await;
    let kept = world.phone.keep(&world.host);
    let named = call().with_press(press());
    for request in [call(), named] {
        assert_eq!(kept.ask(&request).await, Err(AskError::NotSent));
    }
    let host = async {
        sleep(Duration::from_millis(200)).await;
        let seen = world.takes().await;
        let asked = asked(&seen.connection).await;
        assert_eq!(asked.head.path, "/index.html", "the calls never came");
        asked.answers(200, "{}").await;
        seen
    };
    let (answer, _seen) = both(kept.ask(&file()), host).await;
    assert_eq!(answer.map(|answer| answer.status), Ok(200));
}

#[tokio::test]
async fn what_only_reads_does_not_wait_without_end() {
    let limits = Limits {
        link: Duration::from_millis(300),
        ..quick()
    };
    let world = world(&limits).await;
    let kept = world.phone.keep(&world.host);
    let press = press();
    let all = async {
        tokio::join!(
            async { kept.ask(&file()).await.err() },
            async { kept.events().await.err() },
            async { kept.came_of(&press).await.err() },
        )
    };
    let (file, events, came_of) = timeout(PATIENCE, all).await.expect("an end");
    for error in [file, events, came_of] {
        assert_eq!(error, Some(AskError::NotSent));
    }
}

#[tokio::test]
async fn a_file_is_asked_for_once_more_after_a_lost_link_and_no_more() {
    let world = world(&quick()).await;
    let (kept, first) = world.up().await;
    // Loses the link while the host has the request, and takes the phone again.
    let loses = async |seen: Seen| {
        let asked = asked(&seen.connection).await;
        assert_eq!(asked.head.path, "/index.html");
        closes(&seen.connection, CloseCode::Going);
        world.takes().await
    };
    let host = async {
        let second = loses(first).await;
        let asked = asked(&second.connection).await;
        assert_eq!(asked.head.path, "/index.html");
        asked.answers(200, "{}").await;
        second
    };
    let (answer, second) = both(kept.ask(&file()), host).await;
    assert_eq!(answer.map(|answer| answer.status), Ok(200));

    let host = async { loses(loses(second).await).await };
    let (answer, third) = both(kept.ask(&file()), host).await;
    assert_eq!(answer, Err(AskError::NoAnswer));
    stands_up(&kept).await;
    nothing_more_was_asked(&kept, &third.connection).await;
}

#[tokio::test]
async fn a_call_without_a_press_is_never_sent_again() {
    let world = world(&quick()).await;
    let (kept, seen) = world.up().await;
    let host = async {
        let asked = asked(&seen.connection).await;
        assert_eq!(asked.head.press, None);
        closes(&seen.connection, CloseCode::Going);
        world.takes().await
    };
    let (answer, again) = both(kept.ask(&call()), host).await;
    assert_eq!(answer, Err(AskError::NoAnswer));
    stands_up(&kept).await;
    nothing_more_was_asked(&kept, &again.connection).await;
}

/// What the app hears of a press whose link is lost, from a host that answers with these bytes, one
/// after the other, when it is asked after the press.
async fn lost_press_hears<const N: usize>(says: [Vec<u8>; N]) -> Result<Answer, AskError> {
    let world = world(&quick()).await;
    let (kept, seen) = world.up().await;
    let host = async {
        let sent = asked(&seen.connection).await;
        assert_eq!(sent.head.press, Some(press()));
        closes(&seen.connection, CloseCode::Going);
        let again = world.takes().await;
        for bytes in says {
            let mut after = asked(&again.connection).await;
            assert_eq!(after.head.path, PRESS_PATH, "it is asked after, not sent");
            assert_eq!(
                (after.head.press.as_ref(), after.head.length),
                (Some(&press()), 0)
            );
            after.writes(&bytes).await;
        }
        again
    };
    let request = call().with_press(press());
    let (answer, again) = both(kept.ask(&request), host).await;
    stands_up(&kept).await;
    nothing_more_was_asked(&kept, &again.connection).await;
    answer
}

#[tokio::test]
async fn a_press_without_an_answer_is_asked_after_and_never_sent_again() {
    let done = json(
        200,
        r#"{"press":"done","status":409,"answer":{"error":"No."}}"#,
    );
    let too_large = head(200, None, Some(quick().body + 1));
    let (done, not_done, gone, too_large, another, later, refused) = tokio::join!(
        lost_press_hears([done.clone()]),
        lost_press_hears([json(200, r#"{"press":"not_done"}"#)]),
        lost_press_hears([json(200, r#"{"press":"answer_gone"}"#)]),
        lost_press_hears([too_large]),
        lost_press_hears([json(200, r#"{"press":"another_run"}"#)]),
        // It cannot tell yet who is asking, and is asked again.
        lost_press_hears([json(503, r#"{"error":"Later."}"#), done]),
        lost_press_hears([json(400, r#"{"error":"What?"}"#)]),
    );
    for done in [done, later] {
        let done = done.expect("the press's own answer");
        assert_eq!(
            (done.status, done.body),
            (409, br#"{"error":"No."}"#.to_vec())
        );
    }
    assert_eq!(not_done, Err(AskError::NotDone));
    assert_eq!(gone, Err(AskError::AnswerGone));
    assert_eq!(
        too_large,
        Err(AskError::TooLarge),
        "it is done all the same"
    );
    for unknown in [another, refused] {
        assert_eq!(unknown, Err(AskError::NoAnswer));
    }
}

/// It says how much it has room for, and gets no more by asking after its press.
#[tokio::test]
async fn an_answer_that_was_asked_after_is_no_longer_than_was_allowed_either() {
    let world = world(&quick()).await;
    let (kept, seen) = world.up().await;
    let host = async {
        let _sent = asked(&seen.connection).await;
        closes(&seen.connection, CloseCode::Going);
        let again = world.takes().await;
        let after = asked(&again.connection).await;
        let done = r#"{"press":"done","status":200,"answer":"12345678"}"#;
        after.answers(200, done).await;
        again
    };
    let request = call().with_press(press()).at_most(9);
    let (answer, _again) = both(kept.ask(&request), host).await;
    assert_eq!(answer, Err(AskError::TooLarge));
}

/// The host is as sure of it then, and says so itself: a refusal is an answer like any other.
#[tokio::test]
async fn a_press_sent_twice_whose_answer_is_gone_hears_that_from_the_host() {
    let world = world(&quick()).await;
    let (kept, seen) = world.up().await;
    let gone = r#"{"error":"This was done already.","press":"answer_gone"}"#;
    let host = async {
        let sent = asked(&seen.connection).await;
        assert_eq!(sent.head.press, Some(press()));
        sent.answers(409, gone).await;
    };
    let request = call().with_press(press());
    let (answer, ()) = both(kept.ask(&request), host).await;
    let answer = answer.expect("the host's own word");
    assert_eq!((answer.status, answer.body), (409, gone.into()));
    nothing_more_was_asked(&kept, &seen.connection).await;
}

#[tokio::test]
async fn what_came_of_a_press_is_not_looked_for_without_end_and_can_be_asked_later() {
    let limits = Limits {
        found_out: Duration::from_millis(300),
        ..quick()
    };
    let world = world(&limits).await;
    let (kept, seen) = world.up().await;
    let host = async {
        let _sent = asked(&seen.connection).await;
        closes(&seen.connection, CloseCode::Going);
    };
    let request = call().with_press(press());
    let (answer, ()) = both(kept.ask(&request), host).await;
    assert_eq!(answer, Err(AskError::NoAnswer));

    let host = async {
        let again = world.takes().await;
        let after = asked(&again.connection).await;
        assert_eq!(after.head.path, PRESS_PATH);
        after.answers(200, r#"{"press":"answer_gone"}"#).await;
        again
    };
    let press = press();
    let (came_of, again) = both(kept.came_of(&press), host).await;
    assert_eq!(came_of, Ok(CameOf::AnswerGone));
    nothing_more_was_asked(&kept, &again.connection).await;
}

#[tokio::test]
async fn a_request_the_host_answers_itself_is_not_asked_after() {
    let world = world(&quick()).await;
    let (kept, seen) = world.up().await;
    let large = Request::call("session_send", vec![b' '; 8 * 1024 * 1024]);
    let host = async { drop(begun(&seen.connection).await) };
    let request = large.with_press(press());
    let (answer, ()) = both(kept.ask(&request), host).await;
    assert_eq!(
        answer,
        Err(AskError::NotSent),
        "the host cannot have run it"
    );
    nothing_more_was_asked(&kept, &seen.connection).await;
}

#[tokio::test]
async fn the_events_wait_for_a_link_and_end_with_it() {
    let world = world(&quick()).await;
    let kept = world.phone.keep(&world.host);
    let tells = async || {
        let seen = world.takes().await;
        let mut asked = asked(&seen.connection).await;
        asked.writes(&head(200, None, None)).await;
        asked.writes(b"{\"ping\":1}\n").await;
        (seen, asked)
    };
    for _ in 0..2 {
        let (events, (seen, _asked)) = both(kept.events(), tells()).await;
        let mut events = events.expect("the events");
        assert_eq!(events.next().await.as_deref(), Some(r#"{"ping":1}"#));
        closes(&seen.connection, CloseCode::Going);
        let end = timeout(PATIENCE, events.next()).await;
        assert_eq!(end.expect("an end"), None);
    }
}

/// Each link here begins at the relay and goes straight to the host a moment later.
#[tokio::test]
async fn a_link_that_goes_another_way_is_told_as_that_and_nothing_else_happens() {
    let limits = Limits {
        // Long enough for all that is asked before it.
        way_holds: Duration::from_secs(1),
        ..patient()
    };
    let world = world(&limits).await;
    let (kept, seen) = world.up().await;
    let begins = kept.standing();
    let tells = async {
        let mut asked = asked(&seen.connection).await;
        asked.writes(&head(200, None, None)).await;
        asked
    };
    let (events, mut open) = both(kept.events(), tells).await;
    let mut events = events.expect("the events");
    let file = file();
    let mut asks = pin!(kept.ask(&file));
    let asked = tokio::select! {
        answer = &mut asks => panic!("the host said nothing yet: {answer:?}"),
        asked = asked(&seen.connection) => asked,
    };

    let relayed = |way| Standing::Up {
        welcome: welcome(&[1]),
        way,
    };
    assert_eq!(begins, relayed(Way::Relay));
    let after = timeout(PATIENCE, kept.standing_after(&begins)).await;
    assert_eq!(after, Ok(relayed(Way::Direct)), "it was never down between");

    asked.answers(200, "{}").await;
    let answer = timeout(PATIENCE, asks).await.expect("an answer");
    assert_eq!(answer.map(|answer| answer.status), Ok(200));
    open.writes(b"{\"ping\":1}\n").await;
    let line = timeout(PATIENCE, events.next()).await.expect("a line");
    assert_eq!(line.as_deref(), Some(r#"{"ping":1}"#));
    assert_eq!(seen.connection.close_reason(), None);
    world.is_left_alone().await;
    nothing_more_was_asked(&kept, &seen.connection).await;
}

#[tokio::test]
async fn an_app_that_wants_a_try_does_not_wait_out_the_pause() {
    let world = world(&patient()).await;
    let (kept, seen) = world.up().await;
    closes(&seen.connection, CloseCode::Going);
    stands(&kept, &Standing::Reaching(None)).await;
    world.is_left_alone().await;
    kept.try_now();
    let _seen = world.takes().await;
    stands_up(&kept).await;
}

#[tokio::test]
async fn a_link_that_is_lost_while_the_app_has_it_looked_at_is_made_again_at_once() {
    let world = world(&patient()).await;
    let (kept, seen) = world.up().await;
    kept.try_now();
    let _looks = asked(&seen.connection).await;
    closes(&seen.connection, CloseCode::Going);
    let _again = world.takes().await;
    stands_up(&kept).await;
}

/// The one that takes over answers only once the first has gone, so a second try waits.
#[tokio::test]
async fn a_host_that_is_going_is_tried_again_at_once_and_then_after_a_pause() {
    // Many times what a call takes here, so that one within it did not wait for it.
    let pause = Duration::from_secs(2);
    let world = world(&Limits { pause, ..quick() }).await;
    let (kept, seen) = world.up().await;
    sleep(pause + Duration::from_millis(100)).await;
    closes(&seen.connection, CloseCode::Going);
    let refuses = takes(&world.endpoint, Does::Closes(CloseCode::TryAgain.number()));
    let called = timeout(pause, refuses).await;
    assert!(called.is_ok(), "the phone waited out the pause");
    stands(&kept, &Standing::Reaching(Some(ReachError::TryAgain))).await;
    world.is_left_alone().await;
}

#[tokio::test]
async fn a_host_that_goes_right_after_its_welcome_is_called_no_more_often_than_the_pauses_allow() {
    // Much longer than a link lasts here that ends right away.
    let pause = Duration::from_millis(500);
    let world = world(&Limits { pause, ..quick() }).await;
    let _kept = world.phone.keep(&world.host);
    let mut seen = world.takes().await;
    let since = Instant::now();
    for _ in 0..2 {
        closes(&seen.connection, CloseCode::Going);
        seen = world.takes().await;
    }
    assert!(
        since.elapsed() >= pause + pause * 2,
        "{:?}",
        since.elapsed()
    );
}

/// The app came back to the front, and all is well.
#[tokio::test]
async fn a_link_that_answers_stays_when_the_app_wants_a_try() {
    let world = world(&patient()).await;
    let (kept, seen) = world.up().await;
    kept.try_now();
    let looks = asked(&seen.connection).await;
    assert_eq!(looks.head.path, "/api");
    looks.answers(503, r#"{"error":"Later."}"#).await;
    nothing_more_was_asked(&kept, &seen.connection).await;
    assert!(is_up(&kept.standing()));
}

/// As a phone finds it that comes out of a pocket: the host's machine went without a word, and
/// iroh would take half a minute to notice.
#[tokio::test]
async fn a_link_that_died_unnoticed_is_given_up_and_its_press_asked_after() {
    let relay = relay().await;
    let (key, machine) = (SecretKey::generate(), machine());
    let started = machine.spawn(endpoint_on(relay.map.clone(), key.clone()));
    let endpoint = started.await.expect("a host");
    let host = found_at(&endpoint, &[&relay]);
    let phone = phone().with_limits(&Limits {
        doubt: Duration::from_secs(1),
        ..patient()
    });
    let kept = phone.keep(&host);
    let seen = takes(&endpoint, welcomes()).await;
    stands_up(&kept).await;
    direct(&seen.connection).await;

    let request = call().with_press(press());
    let host = async {
        let _sent = asked(&seen.connection).await;
        machine.shutdown_background();
        let back = endpoint_on(relay.map.clone(), key).await;
        assert!(is_up(&kept.standing()), "the phone cannot know yet");
        kept.try_now();
        let again = takes(&back, welcomes()).await;
        let after = asked(&again.connection).await;
        assert_eq!(after.head.path, PRESS_PATH);
        after.answers(200, r#"{"press":"not_done"}"#).await;
        (back, again)
    };
    let (answer, _host) = both(kept.ask(&request), host).await;
    assert_eq!(answer, Err(AskError::NotDone));
    assert!(is_up(&kept.standing()));
}

#[tokio::test]
async fn the_app_ends_it_in_every_way_it_can() {
    // The last would only find out at its next try, which never comes.
    let quick = quick();
    let patient = patient();
    let (ends, drops, closing) = tokio::join!(world(&quick), world(&quick), world(&patient));
    let done = CloseCode::Done.number();

    let (kept, seen) = ends.up().await;
    kept.end();
    assert_eq!(kept.standing(), Standing::Stopped);
    assert_eq!(closed_with(seen.ending).await, done);
    assert_eq!(kept.ask(&file()).await, Err(AskError::NotSent));

    let (kept, seen) = drops.up().await;
    drop(kept);
    assert_eq!(closed_with(seen.ending).await, done);

    let (kept, seen) = closing.up().await;
    closing.phone.close().await;
    stands(&kept, &Standing::Stopped).await;
    assert_eq!(closed_with(seen.ending).await, done);

    tokio::join!(ends.is_left_alone(), drops.is_left_alone());
}

/// It would cut off what the app asked for since, or be cut off by it, again and again.
#[tokio::test]
async fn whatever_else_the_app_asks_of_the_phone_stops_it() {
    let world = world(&quick()).await;
    let (first, _seen) = world.up().await;
    let (second, _seen) = world.up().await;
    stands(&first, &Standing::Stopped).await;
    drop(first);

    let (link, seen) = reaches(&world.phone, &world.host, &world.endpoint, welcomes()).await;
    let link = link.expect("a welcome");
    stands(&second, &Standing::Stopped).await;
    world.is_left_alone().await;
    assert_eq!(link.has_ended(), None);
    assert_eq!(seen.connection.close_reason(), None);
}

/// The app waits for each of these on any thread of its own, and lets go of it on another.
#[test]
fn whatever_the_app_waits_for_may_go_from_thread_to_thread() {
    fn goes<F: Future + Send + 'static>(_calls: impl FnOnce(Whole) -> F) {}
    goes(async |app: Whole| drop(app.phone.pair(&app.code, "").await));
    goes(async |app: Whole| app.phone.close().await);
    goes(async |app: Whole| app.pairing.answered().await);
    goes(async |app: Whole| app.kept.ask(&app.request).await);
    goes(async |app: Whole| app.kept.events().await);
    goes(async |app: Whole| app.kept.came_of(&app.press).await);
    goes(async |app: Whole| app.kept.standing_after(&app.standing).await);
    goes(async |app: Whole| app.kept.host_after(app.code.host()).await);
    goes(async |mut app: Whole| app.events.next().await);
}

/// All an app may hold, as it takes it along into a call.
struct Whole {
    phone: Phone,
    code: Code,
    pairing: Pairing,
    kept: Kept,
    request: Request,
    press: Press,
    standing: Standing,
    events: Events,
}
