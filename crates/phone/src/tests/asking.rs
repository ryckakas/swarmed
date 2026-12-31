//! What a phone asks over a link, and what it makes of the answers.

use std::sync::Arc;
use std::time::Duration;

use iroh::endpoint::{Connection, ReadError, ReadToEndError, VarInt};
use swarmed_protocol::{CloseCode, Coding, Door, Method, PRESS_PATH, frame};
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

use super::served::{Asked, asked, begun, both, closes, gzip, head, json, press};
use super::{Met, PATIENCE, closed_with, framed, met_by, phone, welcomes};
use crate::call::Limits;
use crate::{Answer, AskError, CameOf, Events, Link, Request};

/// More than the two ends of a stream hold between them, so that the last byte of it is handed over
/// only once the host has read most.
const LARGE: usize = 8 * 1024 * 1024;

const LAGGED: &str = r#"{"lagged":true}"#;

/// A phone the host welcomed, with these limits.
async fn linked(limits: &Limits) -> Met {
    met_by(phone().with_limits(limits), welcomes()).await
}

/// Quick where an answer falls silent, and patient with this machine.
fn quick() -> Limits {
    Limits {
        silence: Duration::from_secs(2),
        ..Limits::default()
    }
}

/// Little room for an answer.
fn narrow() -> Limits {
    Limits {
        body: 1000,
        line: 100,
        ..Limits::default()
    }
}

impl Met {
    fn link(&self) -> &Link {
        self.reached.as_ref().expect("a welcome")
    }

    const fn host(&self) -> &Connection {
        &self.seen.connection
    }

    /// What `request` hears from a host that does `does` once it has the head.
    async fn hears(&self, request: &Request, does: impl AsyncFnOnce(Asked)) -> Heard {
        let host = async { does(begun(self.host()).await).await };
        both(self.link().ask(request), host).await.0
    }

    /// What `phone` comes to while the host answers its next request with these bytes.
    async fn answers<T>(&self, phone: impl Future<Output = T>, bytes: &[u8]) -> (T, Asked) {
        let host = async {
            let mut asked = asked(self.host()).await;
            asked.writes(bytes).await;
            asked
        };
        both(phone, host).await
    }

    /// The phone listens, and the host has begun to tell.
    async fn listens(&self) -> (Events, Asked) {
        let begins = head(200, None, None);
        let (events, asked) = self.answers(self.link().events(), &begins).await;
        (events.expect("the events"), asked)
    }
}

type Heard = Result<Answer, AskError>;

/// What a call hears from a host that has all of it and then does `does`.
async fn call_hears(limits: &Limits, does: impl AsyncFnOnce(Asked, &Connection)) -> Heard {
    let met = linked(limits).await;
    let host = async { does(asked(met.host()).await, met.host()).await };
    both(met.link().ask(&call()), host).await.0
}

/// What a call hears that is answered with these bytes.
async fn answered(limits: &Limits, bytes: impl AsRef<[u8]>) -> Heard {
    let writes = async |mut asked: Asked, _: &Connection| asked.writes(bytes.as_ref()).await;
    call_hears(limits, writes).await
}

fn call() -> Request {
    Request::call("session_send", r#"{"text":"Go on."}"#)
}

fn large() -> Request {
    Request::call("session_send", vec![b' '; LARGE])
}

/// The next line, which has to come in time.
async fn next(events: &mut Events) -> Option<String> {
    timeout(PATIENCE, events.next())
        .await
        .expect("a line or the end")
}

#[tokio::test]
async fn a_request_crosses_whole_and_its_answer_comes_back_unpacked() {
    let met = linked(&Limits::default()).await;
    let text = "Go on, and on. ".repeat(20_000);
    let host = async {
        let mut asked = asked(met.host()).await;
        let more = asked.from_phone.read(&mut [0]).await;
        assert!(matches!(more, Ok(None)), "nothing comes after the body");
        let packed = gzip(text.as_bytes());
        let head = head(200, Some(Coding::Gzip), Some(packed.len()));
        asked.writes(&head).await;
        asked.writes(&packed).await;
        asked
    };
    let request = call().with_press(press());
    let (answer, asked) = both(met.link().ask(&request), host).await;

    let answer = answer.expect("an answer");
    assert_eq!(answer.status, 200);
    let kind = answer.headers.get("Content-Type").map(String::as_str);
    assert_eq!(kind, Some("application/json"));
    assert_eq!(answer.body, text.as_bytes());

    let sent = asked.head;
    assert_eq!((sent.door, sent.method), (Door::Call, Method::Post));
    assert_eq!(sent.path, "/api/call/session_send");
    assert_eq!(sent.press, Some(press()));
    assert!(sent.headers.is_empty());
    assert_eq!(asked.body, br#"{"text":"Go on."}"#);
}

#[tokio::test]
async fn each_kind_of_request_goes_to_its_own_door() {
    let met = linked(&Limits::default()).await;
    let empty = json(200, "");
    let kinds = [
        (Request::file("/index.html"), Door::File, "/index.html"),
        (Request::view("/an-id/"), Door::View, "/an-id/"),
        (Request::listing(), Door::Call, "/api"),
    ];
    for (request, door, path) in kinds {
        let (answer, asked) = met.answers(met.link().ask(&request), &empty).await;
        assert_eq!(answer.expect("an answer").body, b"");
        let head = asked.head;
        assert_eq!((head.door, head.method), (door, Method::Get));
        assert_eq!((head.path.as_str(), head.length), (path, 0));
        assert_eq!(head.press, None);
    }
}

/// The host refuses a body by its length and reads none of it, while the phone still writes.
#[tokio::test]
async fn a_refusal_is_an_answer_even_before_everything_is_sent() {
    let met = linked(&Limits::default()).await;
    let refusal = r#"{"error":"This is too long."}"#;
    let stops = async |asked: Asked| asked.answers(413, refusal).await;
    // One that never says that it reads no more, on which the phone could write for ever.
    let only_answers = async |mut asked: Asked| {
        asked.writes(&json(413, refusal)).await;
        asked.given_up().await;
    };
    let first = met.hears(&large(), stops).await;
    let second = met.hears(&large(), only_answers).await;
    for heard in [first, second] {
        let answer = heard.expect("an answer");
        assert_eq!(answer.status, 413);
        assert_eq!(answer.body, refusal.as_bytes());
    }
}

#[tokio::test]
async fn cut_off_before_the_last_byte_it_was_not_sent() {
    let met = linked(&Limits::default()).await;
    let gives_up = async |mut asked: Asked| {
        let _open = asked.to_phone.reset(VarInt::from_u32(0));
    };
    assert_eq!(met.hears(&large(), gives_up).await, Err(AskError::NotSent));
    let goes = async |_asked: Asked| closes(met.host(), CloseCode::Going);
    assert_eq!(met.hears(&large(), goes).await, Err(AskError::NotSent));
    assert_eq!(met.link().ask(&call()).await, Err(AskError::NotSent));
    let listens = met.link().events().await;
    assert_eq!(listens.expect_err("no link"), AskError::NotSent);
}

#[tokio::test]
async fn a_request_whose_head_is_too_long_is_not_sent() {
    let met = linked(&Limits::default()).await;
    let long = Request::file("/".repeat(frame::REQUEST_HEAD));
    assert_eq!(met.link().ask(&long).await, Err(AskError::NotSent));
    let does = async |asked: Asked| {
        assert_eq!(asked.head.path, "/api", "the host never saw the other");
        asked.answers(200, "{}").await;
    };
    assert!(met.hears(&Request::listing(), does).await.is_ok());
}

#[tokio::test]
async fn cut_off_after_the_last_byte_there_is_no_answer() {
    let ten = head(200, None, Some(10));
    let short = [ten.as_slice(), b"four"].concat();
    let quick = quick();
    let (goes, resets, says_nothing, half_a_head, short) = tokio::join!(
        call_hears(&quick, async |_asked, host| closes(host, CloseCode::Going)),
        call_hears(&quick, async |mut asked, _| {
            let _open = asked.to_phone.reset(VarInt::from_u32(0));
        }),
        answered(&quick, b""),
        answered(&quick, &ten[..ten.len() / 2]),
        answered(&quick, short),
    );
    for heard in [goes, resets, says_nothing, half_a_head, short] {
        assert_eq!(heard, Err(AskError::NoAnswer));
    }
}

#[tokio::test]
async fn an_answer_over_the_limit_is_given_up_packed_or_not() {
    let plain = |length| head(200, None, Some(length));
    let packed = |body: &[u8]| {
        let head = head(200, Some(Coding::Gzip), Some(body.len()));
        [head.as_slice(), body].concat()
    };
    let unpacks_to = |length| packed(&gzip(&vec![b' '; length]));
    let (fits, too_long, packed_fits, packed_too_long, unpacks_to_more, real) = (
        [plain(1000).as_slice(), &[b' '; 1000]].concat(),
        // The length is enough: nothing follows it here.
        plain(1001),
        unpacks_to(1000),
        packed(&[b' '; 1001]),
        unpacks_to(400_000),
        plain(Limits::default().body + 1),
    );
    assert!(unpacks_to_more.len() < 1000, "it is small as it crosses");

    let narrow = narrow();
    let (fits, packed_fits) = tokio::join!(answered(&narrow, fits), answered(&narrow, packed_fits));
    for heard in [fits, packed_fits] {
        assert_eq!(heard.map(|answer| answer.body.len()), Ok(1000));
    }
    let usual = Limits::default();
    let (too_long, packed_too_long, unpacks_to_more, real) = tokio::join!(
        answered(&narrow, too_long),
        answered(&narrow, packed_too_long),
        answered(&narrow, unpacks_to_more),
        answered(&usual, real),
    );
    for heard in [too_long, packed_too_long, unpacks_to_more, real] {
        assert_eq!(heard, Err(AskError::TooLarge));
    }
}

#[tokio::test]
async fn a_request_may_allow_less_than_a_phone_has_room_for_and_never_more() {
    let met = linked(&narrow()).await;
    let answer = json(200, &" ".repeat(1000));
    let too_long = json(200, &" ".repeat(1001));
    for (most, answer, heard) in [
        (1000, &answer, Ok(1000)),
        (999, &answer, Err(AskError::TooLarge)),
        (2000, &too_long, Err(AskError::TooLarge)),
    ] {
        let request = call().at_most(most);
        let (answer, _) = met.answers(met.link().ask(&request), answer).await;
        assert_eq!(answer.map(|answer| answer.body.len()), heard, "{most}");
    }
}

/// Answers with the first half of `bytes`, and with the second once it `goes_on`. The phone may
/// give the answer up at any time, and then no more can be written.
async fn answers_in_halves(mut asked: Asked, bytes: Vec<u8>, mut goes_on: watch::Receiver<bool>) {
    let (first, second) = bytes.split_at(bytes.len() / 2);
    let _first = asked.to_phone.write_all(first).await;
    if goes_on.wait_for(|goes_on| *goes_on).await.is_ok() {
        let _second = asked.to_phone.write_all(second).await;
    }
}

async fn asks_once(link: Arc<Link>) -> Result<Answer, AskError> {
    link.ask(&call()).await
}

/// How long the answer is that is next to come to an end, or why there is none.
async fn next_ends(asks: &mut JoinSet<Result<Answer, AskError>>) -> Result<usize, AskError> {
    let ended = timeout(PATIENCE, asks.join_next()).await;
    let ended = ended.expect("in time").expect("one that still asks");
    ended.expect("no panic").map(|answer| answer.body.len())
}

/// A page asks for many things at once, each of which may be as long as a phone has room for.
#[tokio::test]
async fn answers_that_come_together_hold_no_more_than_the_room_and_the_link_goes_on() {
    const ROOM: usize = 2_000_000;
    const EACH: usize = ROOM / 10 * 9;
    let narrow = Limits {
        body: ROOM,
        ..Limits::default()
    };
    let met = linked(&narrow).await;
    let host = met.host().clone();
    let link = Arc::new(met.reached.expect("a welcome"));
    let (plain, packed) = (vec![b' '; EACH], gzip(&vec![b' '; EACH]));
    let plain = [head(200, None, Some(plain.len())), plain].concat();
    let packed = [head(200, Some(Coding::Gzip), Some(packed.len())), packed].concat();

    let (mut asks, mut answers) = (JoinSet::new(), JoinSet::new());
    let (goes_on, on) = watch::channel(false);
    for bytes in [plain, packed].iter().cycle().take(12) {
        asks.spawn(asks_once(Arc::clone(&link)));
        let asked = asked(&host).await;
        answers.spawn(answers_in_halves(asked, bytes.clone(), on.clone()));
    }
    // The halves of two fit and of three do not. As long as none goes on, none can be over before
    // the others have come, on any machine.
    for _ in 0..10 {
        assert_eq!(next_ends(&mut asks).await, Err(AskError::TooLarge));
    }
    goes_on.send_replace(true);
    let last = [next_ends(&mut asks).await, next_ends(&mut asks).await];
    let (whole, too_large) = (Ok(EACH), Err(AskError::TooLarge));
    assert!(last.contains(&whole), "one has all the room: {last:?}");
    assert!(
        last.iter()
            .all(|heard| [&whole, &too_large].contains(&heard))
    );

    let room = met.phone.caller.room();
    let peak = room.peak();
    assert!((EACH..=ROOM).contains(&peak), "{peak} bytes at once");
    assert_eq!(room.taken(), 0, "all of it is given back");
    let answers = async { asked(&host).await.answers(200, "{}").await };
    let request = Request::listing();
    let (answer, ()) = both(link.ask(&request), answers).await;
    assert_eq!(answer.map(|answer| answer.status), Ok(200));
}

#[tokio::test]
async fn an_answer_nobody_can_read_is_told_as_one() {
    let coded = framed(br#"{"status":200,"coding":"br","length":2}"#);
    let damaged = [head(200, Some(Coding::Gzip), Some(4)).as_slice(), b"four"].concat();
    let quick = quick();
    let (no_length, no_json, too_much, coded, damaged) = tokio::join!(
        answered(&quick, head(200, None, None)),
        answered(&quick, framed(b"HTTP/1.1 200 OK")),
        answered(&quick, [0xff; 64]),
        answered(&quick, coded),
        answered(&quick, damaged),
    );
    for heard in [no_length, no_json, too_much, coded, damaged] {
        assert_eq!(heard, Err(AskError::NotUnderstood));
    }
}

/// Making a task may take minutes, and a file never does.
#[tokio::test]
async fn a_call_may_take_its_time_and_what_only_reads_may_not() {
    let quick = quick();
    let met = linked(&quick).await;
    let slow = call_hears(&quick, async |asked, _| {
        sleep(Duration::from_secs(3)).await;
        asked.answers(200, "{}").await;
    });
    let never = async |asked: Asked| asked.given_up().await;
    let file = Request::file("/index.html");
    let (slow, file) = tokio::join!(slow, met.hears(&file, never));
    assert_eq!(slow.map(|answer| answer.status), Ok(200));
    assert_eq!(file, Err(AskError::NoAnswer));
    assert_eq!(met.link().has_ended(), None, "only this one was given up");
}

#[tokio::test]
async fn an_answer_that_has_begun_may_be_slow_and_not_fall_silent() {
    let quick = quick();
    let slow = call_hears(&quick, async |mut asked, _| {
        let pause = || sleep(Duration::from_millis(900));
        asked.writes(&head(200, None, Some(3))).await;
        pause().await;
        asked.writes(b"1").await;
        pause().await;
        asked.writes(b"2").await;
        pause().await;
        asked.writes(b"3").await;
    });
    let silent = call_hears(&quick, async |mut asked, _| {
        asked.writes(&head(200, None, Some(3))).await;
        asked.writes(b"12").await;
        asked.given_up().await;
    });
    let (slow, silent) = tokio::join!(slow, silent);
    assert_eq!(slow.map(|answer| answer.body), Ok(b"123".to_vec()));
    assert_eq!(silent, Err(AskError::NoAnswer));
}

#[tokio::test]
async fn a_phone_revoked_in_the_middle_of_a_request_hears_so() {
    let quick = quick();
    let sent = call_hears(&quick, async |mut asked, host| {
        asked.writes(&head(200, None, Some(10))).await;
        closes(host, CloseCode::NotPaired);
    });
    let unsent = async {
        let met = linked(&quick).await;
        let revoked = async |_asked: Asked| closes(met.host(), CloseCode::NotPaired);
        let heard = met.hears(&large(), revoked).await;
        let afterwards = met.link().events().await;
        assert_eq!(afterwards.expect_err("revoked"), AskError::NotPaired);
        heard
    };
    let (sent, unsent) = tokio::join!(sent, unsent);
    assert_eq!(sent, Err(AskError::NotPaired));
    assert_eq!(unsent, Err(AskError::NotPaired));
}

/// Dropped alone, it would look to the host as if all of it had come.
#[tokio::test]
async fn a_request_that_is_given_up_is_reset() {
    let met = linked(&Limits::default()).await;
    let request = large();
    let mut asked = tokio::select! {
        heard = met.link().ask(&request) => panic!("nobody answered: {heard:?}"),
        asked = begun(met.host()) => asked,
    };
    asked.given_up().await;
    let read = timeout(PATIENCE, asked.from_phone.read_to_end(LARGE)).await;
    let done = VarInt::from_u32(CloseCode::Done.number());
    match read.expect("the end of the request") {
        Err(ReadToEndError::Read(ReadError::Reset(code))) => assert_eq!(code, done),
        other => panic!("{:?}", other.map(|bytes| bytes.len())),
    }
    assert_eq!(met.link().has_ended(), None);
}

#[tokio::test]
async fn a_press_is_asked_after_by_its_name_alone() {
    let met = linked(&Limits::default()).await;
    let done = r#"{"press":"done","status":409,"answer":{"error":"It is closed."}}"#;
    let not_done = r#"{"press":"not_done"}"#;
    let press = press();
    for body in [done, not_done, r#"{"press":"a newer word"}"#] {
        let asks = met.link().came_of(&press);
        let (came_of, asked) = met.answers(asks, &json(200, body)).await;
        assert_eq!(came_of, Ok(CameOf::read(body.as_bytes())));
        let head = asked.head;
        assert_eq!((head.door, head.method), (Door::Call, Method::Post));
        assert_eq!((head.path.as_str(), head.length), (PRESS_PATH, 0));
        assert_eq!(head.press.as_ref(), Some(&press));
    }
}

#[tokio::test]
async fn a_refusal_to_say_is_told_in_the_hosts_words() {
    let met = linked(&Limits::default()).await;
    let press = press();
    let starting = r#"{"error":"Swarmed is starting."}"#;
    let wordless = "the host refused with status 500";
    for (status, body, words) in [(503, starting, "Swarmed is starting."), (500, "", wordless)] {
        let answer = json(status, body);
        let (came_of, _) = met.answers(met.link().came_of(&press), &answer).await;
        let (events, _) = met.answers(met.link().events(), &answer).await;
        let error = AskError::Refused {
            status,
            error: words.into(),
        };
        assert_eq!(error.to_string(), words);
        assert_eq!(came_of.expect_err("a refusal"), error);
        assert_eq!(events.expect_err("a refusal"), error);
    }
}

#[tokio::test]
async fn the_events_come_line_by_line_until_the_host_ends_them() {
    let met = linked(&narrow()).await;
    let (mut events, mut asked) = met.listens().await;
    assert_eq!(asked.head.path, "/api/events");

    asked.writes(b"{\"ping\":1}\n{\"ping\":2}\n{\"pi").await;
    assert_eq!(next(&mut events).await.as_deref(), Some(r#"{"ping":1}"#));
    assert_eq!(next(&mut events).await.as_deref(), Some(r#"{"ping":2}"#));
    // Asked and dropped, as an app does that waits for several things at once.
    for _ in 0..3 {
        let early = timeout(Duration::from_millis(5), events.next()).await;
        assert!(early.is_err(), "{early:?}");
    }
    asked.writes(b"ng\":3}\n").await;
    assert_eq!(next(&mut events).await.as_deref(), Some(r#"{"ping":3}"#));

    // One that is too long, told while it still comes.
    asked.writes(&[b'x'; 101]).await;
    assert_eq!(next(&mut events).await.as_deref(), Some(LAGGED));
    asked.writes(&[b'x'; 101]).await;
    asked
        .writes(b"\n{\"ping\":4}\n{\"lagged\":true}\n{\"cut")
        .await;
    assert_eq!(next(&mut events).await.as_deref(), Some(r#"{"ping":4}"#));
    assert_eq!(next(&mut events).await.as_deref(), Some(LAGGED));

    drop(asked);
    assert_eq!(next(&mut events).await, None, "a line that was cut off");
    assert_eq!(next(&mut events).await, None);
    assert_eq!(met.link().has_ended(), None);
}

#[tokio::test]
async fn the_events_end_with_the_link_and_when_nothing_comes_any_more() {
    let quick = quick();
    let (one, other) = tokio::join!(linked(&quick), linked(&quick));
    let (mut ended, _asked) = one.listens().await;
    closes(one.host(), CloseCode::Going);
    let (mut silent, mut asked) = other.listens().await;
    asked.writes(b"{\"ping\":1}\n").await;
    assert_eq!(next(&mut ended).await, None);
    assert_eq!(next(&mut silent).await.as_deref(), Some(r#"{"ping":1}"#));
    assert_eq!(next(&mut silent).await, None);
}

#[tokio::test]
async fn what_has_an_end_or_is_packed_is_no_stream_of_events() {
    let met = linked(&Limits::default()).await;
    for head in [
        head(200, None, Some(0)),
        head(200, Some(Coding::Gzip), None),
    ] {
        let (events, _) = met.answers(met.link().events(), &head).await;
        assert_eq!(events.expect_err("no events"), AskError::NotUnderstood);
    }
}

#[tokio::test]
async fn dropping_the_events_tells_the_host_and_dropping_the_link_ends_them() {
    let met = linked(&Limits::default()).await;
    let (events, asked) = met.listens().await;
    drop(events);
    asked.given_up().await;

    let (mut events, _asked) = met.listens().await;
    drop(met.reached);
    assert_eq!(next(&mut events).await, None);
    let done = CloseCode::Done.number();
    assert_eq!(closed_with(met.seen.ending).await, done);
}

#[test]
fn debug_shows_nothing_of_what_is_asked_and_answered() {
    let request = call().with_press(press());
    assert_eq!(
        format!("{request:?}"),
        "Request { door: Call, method: Post, .. }"
    );
    let answer = Answer::kept(200, &r#"{"text":"Go on."}"#);
    assert_eq!(format!("{answer:?}"), "Answer { status: 200, .. }");
}
