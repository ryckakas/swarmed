//! The phone as Kotlin has it: what it pairs and keeps, and how that ends.

use std::sync::Arc;
use std::time::Duration;

use swarmed_protocol::{Door, PRESS_PATH, PairingWord};
use tokio::time::timeout;

use super::host::{Met, SmallHost, asked, revokes};
use super::{Nothing, engine, key, phone, soon, until};
use crate::{
    AskError, BadCode, BadHost, BadKey, Broken, CameOf, Code, Host, Kept, Pair, PairError, Pairing,
    Phone, PhoneKey, Press, ReachError, Relays, RelaysTold, Request, Standing, Standings, Unpaired,
};

const LISTING: Request = Request::Listing;

fn call() -> Request {
    Request::Call {
        command: "session_send".into(),
        arguments: br#"{"text":"Go on."}"#.to_vec(),
    }
}

fn press() -> Press {
    Press {
        key: "7788778877887788".into(),
        run: "a run".into(),
    }
}

/// A host on loopback that nobody answers for.
fn nobody() -> Arc<Host> {
    let id = swarmed_phone::PhoneKey::generate().public();
    Host::at(id.into(), &["https://127.0.0.1:9/".into()]).expect("a host on loopback")
}

/// How the link stands once `is` holds, which it has to within the time.
async fn stands(standings: &Standings, is: impl Fn(&Standing) -> bool) -> Standing {
    let mut standing = soon(standings.next()).await;
    while standing.as_ref().is_some_and(|standing| !is(standing)) {
        standing = soon(standings.next()).await;
    }
    standing.expect("it stands so before it is over")
}

/// The relays the host is found at from now on.
async fn moved(relays: &Relays) -> Vec<String> {
    match soon(relays.next()).await {
        Some(RelaysTold::Changed { host }) => host.relays(),
        other => panic!("the host did not move: {other:?}"),
    }
}

async fn is_stopped(kept: &Kept) {
    let standings = kept.standings();
    let standing = stands(&standings, |standing| *standing == Standing::Stopped).await;
    assert_eq!(standing, Standing::Stopped);
    assert_eq!(soon(standings.next()).await, None);
    let asked = soon(kept.ask(LISTING, None, None)).await;
    assert_eq!(asked, Err(AskError::NotSent));
}

#[test]
fn a_key_comes_back_from_its_bytes_and_a_wrong_length_is_told_without_them() {
    let key = key();
    let bytes = key.to_bytes();
    assert_eq!(bytes.len(), 32);
    let again = PhoneKey::from_bytes(bytes.clone()).expect("a key");
    assert_eq!(again.to_bytes(), bytes);

    for length in [0, 31, 33] {
        let bad = PhoneKey::from_bytes(vec![42; length]).expect_err("no key");
        assert_eq!(bad, BadKey::Length);
        assert_eq!(format!("{bad:?} {bad}"), "Length Length");
    }
}

#[test]
fn a_host_is_kept_by_its_id_and_its_relays() {
    let host = nobody();
    let again = Host::at(host.id(), &host.relays()).expect("the same host");
    assert_eq!((again.id(), again.relays()), (host.id(), host.relays()));

    let bad = |id: Vec<u8>, relays: &[String]| Host::at(id, relays).expect_err("no host");
    assert_eq!(bad(vec![1; 31], &host.relays()), BadHost::Id);
    assert_eq!(
        bad(host.id(), &["http://127.0.0.1/".into()]),
        BadHost::Relay
    );
    assert_eq!(bad(host.id(), &[]), BadHost::NoRelay);
}

#[test]
fn a_text_that_is_no_code_says_which_kind_it_is() {
    let bad = Code::read("Go on.").expect_err("no code");
    assert_eq!(bad, BadCode::NotOne);
    let bad = Code::read("ABCD-EFGH").expect_err("a browser's");
    assert_eq!(bad, BadCode::ForBrowser);
}

/// Everything Kotlin can hold, asked for its text.
#[tokio::test]
async fn no_text_shows_a_key_a_code_a_host_or_an_address() {
    let small = SmallHost::new().await;
    let engine = engine();
    let (key, code, host) = (key(), small.code(), small.found());
    let phone = engine.phone(&key, "0.4.41".into(), Arc::new(Nothing));
    let kept = phone.keep(&host);
    let (standings, relays) = (kept.standings(), kept.relays());
    let told = RelaysTold::Changed {
        host: Arc::clone(&host),
    };
    let answer = crate::Answer {
        status: 200,
        headers: [("Set".into(), "secret words".into())].into(),
        body: b"secret words".to_vec(),
    };
    let request = Request::View {
        path: "/secret words".into(),
    };
    let came = CameOf::Done {
        answer: answer.clone(),
    };
    let texts = [
        format!("{engine:?} {key:?} {code:?} {host:?} {phone:?} {kept:?}"),
        format!("{relays:?} {told:?} "),
        format!("{standings:?} {answer:?} {came:?} {request:?} {:?}", call()),
    ]
    .concat();
    assert_eq!(
        texts,
        "Engine { .. } PhoneKey { .. } Code { .. } Host { .. } Phone { .. } Kept { .. }\
         Relays { .. } Changed { host: Host { .. } } Standings { .. } Answer { status: 200, .. } Done { answer: Answer { status: 200, .. } } \
         Request { .. } Request { .. }"
    );
}

#[tokio::test]
async fn the_host_is_asked_and_answers_and_tells_its_events() {
    let small = SmallHost::new().await;
    let phone = phone(&engine());
    let kept = phone.keep(&small.found());
    let standings = kept.standings();
    let connection = soon(small.welcomes()).await;
    let up = stands(&standings, |standing| {
        matches!(standing, Standing::Up { .. })
    });
    let Standing::Up { welcome, way: _ } = up.await else {
        panic!("it is up");
    };
    assert_eq!((welcome.version.as_str(), welcome.ui), ("0.4.40", None));

    let answers = async {
        let mut asked = asked(&connection).await;
        assert_eq!(asked.head.path, "/api/call/session_send");
        assert_eq!(
            asked.head.press.as_ref().map(|press| &*press.run),
            Some("a run")
        );
        assert_eq!(asked.body, br#"{"text":"Go on."}"#);
        asked.answers(409, Some(4), "null").await;
    };
    let (answer, ()) =
        soon(async { tokio::join!(kept.ask(call(), Some(press()), None), answers) }).await;
    let answer = answer.expect("a refusal is an answer");
    assert_eq!((answer.status, answer.body.as_slice()), (409, &b"null"[..]));
    assert_eq!(answer.headers["Content-Type"], "application/json");

    let answers = async {
        let mut asked = asked(&connection).await;
        assert_eq!(asked.head.path, PRESS_PATH);
        let came = r#"{"press":"done","status":200,"answer":[1]}"#;
        asked.answers(200, Some(42), came).await;
    };
    let (came, ()) = soon(async { tokio::join!(kept.came_of(press()), answers) }).await;
    let Ok(CameOf::Done { answer }) = came else {
        panic!("it was done: {came:?}");
    };
    assert_eq!((answer.status, answer.body.as_slice()), (200, &b"[1]"[..]));
    assert_eq!(answer.headers["Content-Type"], "application/json");

    let tells = async {
        let mut asked = asked(&connection).await;
        let lines = "{\"a\":1}\n{\"b\":2}\n";
        asked.answers(200, None, lines).await;
        asked
    };
    let (events, _open) = soon(async { tokio::join!(kept.events(), tells) }).await;
    let events = events.expect("the host tells them");
    for line in [r#"{"a":1}"#, r#"{"b":2}"#] {
        assert_eq!(soon(events.next()).await, Ok(Some(line.into())));
    }

    revokes(&connection);
    let over = Standing::Over {
        why: ReachError::NotPaired,
    };
    assert_eq!(soon(events.next()).await, Ok(None));
    assert_eq!(stands(&standings, |standing| *standing == over).await, over);
    assert_eq!(soon(standings.next()).await, None);
}

#[tokio::test]
async fn the_app_is_given_where_the_host_is_found_from_now_on_until_the_link_is_over() {
    let small = SmallHost::new().await;
    let engine = engine();
    let phone = phone(&engine);
    let given = small.found();
    let kept = phone.keep(&given);
    let relays = kept.relays();
    let mut met = soon(small.lets_in()).await;

    // As Kotlin gives it up that no longer listens. The host is where the app knows it to be.
    let hasty = timeout(Duration::from_millis(200), relays.next()).await;
    assert!(hasty.is_err(), "it has not moved: {hasty:?}");
    until("it is given up", || engine.open_calls() == 0).await;

    let (one, two) = ("https://127.0.0.1:1/", "https://127.0.0.1:2/");
    met.moves_to(one).await;
    let Some(RelaysTold::Changed { host }) = soon(relays.next()).await else {
        panic!("it has moved");
    };
    assert_eq!((host.id(), host.relays()), (given.id(), vec![one.into()]));
    assert_eq!(moved(&kept.relays()).await, [one], "asked late");
    met.moves_to(two).await;
    assert_eq!(moved(&relays).await, [two]);

    met.revokes();
    assert!(soon(relays.next()).await.is_none());
    assert!(soon(relays.next()).await.is_none());
    let late = kept.relays();
    assert_eq!(moved(&late).await, [two], "it still has to be kept");
    assert!(soon(late.next()).await.is_none());
}

/// It has told nothing, and still waits.
async fn has_nothing_to_tell(relays: &Relays) {
    let told = timeout(Duration::from_millis(200), relays.next()).await;
    assert!(told.is_err(), "{told:?}");
}

/// Whoever listened before may be gone, and the app may have kept what it heard or not.
#[tokio::test]
async fn whoever_listens_anew_hears_where_the_host_is_now_once_it_has_moved() {
    let small = SmallHost::new().await;
    let phone = phone(&engine());
    let given = small.found();
    let kept = phone.keep(&given);
    let mut met = soon(small.lets_in()).await;
    for _ in 0..2 {
        has_nothing_to_tell(&kept.relays()).await;
    }

    let listens = kept.relays();
    let elsewhere = "https://127.0.0.1:1/";
    met.moves_to(elsewhere).await;
    // Given up right after it was told.
    assert_eq!(moved(&kept.relays()).await, [elsewhere]);
    assert_eq!(moved(&kept.relays()).await, [elsewhere]);

    // Back to where the app knew it to be at first.
    assert_eq!(moved(&listens).await, [elsewhere]);
    let [back] = given.relays().try_into().expect("one relay");
    met.moves_to(&back).await;
    assert_eq!(moved(&listens).await, [back.as_str()]);
    let anew = kept.relays();
    assert_eq!(moved(&anew).await, [back.as_str()]);
    has_nothing_to_tell(&anew).await;

    met.revokes();
    assert!(soon(anew.next()).await.is_none());
    let late = kept.relays();
    assert_eq!(
        moved(&late).await,
        [back.as_str()],
        "once, and then the end"
    );
    assert!(soon(late.next()).await.is_none());
}

#[tokio::test]
async fn a_host_that_knows_the_phone_pairs_it_without_asking_and_the_link_ends() {
    let small = SmallHost::new().await;
    let engine = engine();
    let phone = phone(&engine);
    let code = small.code();
    assert_eq!(code.host().id(), small.found().id());
    let pairs = async { tokio::join!(phone.pair(&code, "a phone".into()), small.welcomes()) };
    let (paired, connection) = soon(pairs).await;
    assert!(matches!(paired, Ok(Pair::Known)), "{paired:?}");
    soon(connection.closed()).await;
    until("no call is open", || engine.open_calls() == 0).await;
}

/// Kotlin gives up a question by dropping it, and may give up waiting for how the link stands.
#[tokio::test]
async fn a_question_that_is_given_up_ends_and_the_link_goes_on() {
    let engine = engine();
    let phone = phone(&engine);
    let kept = phone.keep(&nobody());
    let standings = kept.standings();
    let first = soon(standings.next()).await;
    assert_eq!(first, Some(Standing::Reaching { why: None }));

    let mut asks = Box::pin(kept.ask(LISTING, None, None));
    tokio::select! {
        biased;
        answer = &mut asks => panic!("there is no link: {answer:?}"),
        () = until("it waits for a link", || engine.open_calls() == 1) => {}
    }
    drop(asks);
    until("it is given up", || engine.open_calls() == 0).await;

    let sent = soon(kept.ask(call(), None, None)).await;
    assert_eq!(sent, Err(AskError::NotSent));
    assert_eq!(kept.try_now(), Ok(()));
    assert_eq!(kept.end(), Ok(()));
    let last = stands(&standings, |standing| *standing == Standing::Stopped).await;
    assert_eq!(last, Standing::Stopped);
    assert_eq!(soon(standings.next()).await, None);
}

/// As the app does that is locked, and is opened after a while.
#[tokio::test]
async fn a_link_that_begins_at_rest_calls_nobody_before_the_app_wants_it() {
    let small = SmallHost::new().await;
    let phone = phone(&engine());
    let kept = phone.keep_at_rest(&small.found());
    let standings = kept.standings();
    let first = soon(standings.next()).await;
    assert_eq!(first, Some(Standing::Reaching { why: None }));
    let called = timeout(Duration::from_millis(400), small.welcomes()).await;
    assert!(called.is_err(), "the phone calls");

    assert_eq!(kept.try_now(), Ok(()));
    let _connection = soon(small.welcomes()).await;
    let is_up = |standing: &Standing| matches!(standing, Standing::Up { .. });
    stands(&standings, is_up).await;
}

/// As the app does that goes to the background and comes back.
#[tokio::test]
async fn a_phone_that_was_shut_has_ended_its_link_and_keeps_one_again() {
    let small = SmallHost::new().await;
    let phone = phone(&engine());
    let before = phone.keep(&small.found());
    let connection = soon(small.welcomes()).await;
    assert_eq!(soon(phone.shut()).await, Ok(()));
    soon(connection.closed()).await;
    is_stopped(&before).await;

    let again = phone.keep(&small.found());
    let _connection = soon(small.welcomes()).await;
    let is_up = |standing: &Standing| matches!(standing, Standing::Up { .. });
    stands(&again.standings(), is_up).await;
    is_stopped(&before).await;

    assert_eq!(soon(phone.shut()).await, Ok(()));
    is_stopped(&again).await;
    let (pairing, _met) = asks_its_user(&phone, &small).await;
    assert_eq!(pairing.number(), "4821");
}

/// What a phone hears that keeps a link to a host and unpairs from it, where the host answers so.
async fn unpairs(status: u16, body: &str) -> Result<Unpaired, Broken> {
    let small = SmallHost::new().await;
    let phone = phone(&engine());
    let host = small.found();
    let kept = phone.keep(&host);
    let _before = soon(small.welcomes()).await;
    let answers = async {
        let connection = small.welcomes().await;
        let mut asked = asked(&connection).await;
        assert_eq!((asked.head.door, &*asked.head.path), (Door::Leave, "/"));
        let length = u64::try_from(body.len()).expect("a short body");
        asked.answers(status, Some(length), body).await;
        connection
    };
    let (said, _connection) = soon(async { tokio::join!(phone.unpair(&host), answers) }).await;
    is_stopped(&kept).await;
    said
}

#[tokio::test]
async fn a_phone_that_unpairs_ends_its_link_and_says_whether_the_host_confirmed_it() {
    assert_eq!(unpairs(200, "{}").await, Ok(Unpaired::OffTheList));
    let older = unpairs(404, r#"{"error":"Nothing is here."}"#).await;
    assert_eq!(older, Ok(Unpaired::NotConfirmed));
}

/// Kotlin may simply lose a phone and all it had, and its cleaner lets go of them in any order. The
/// host is not always told then, and finds out by itself.
#[tokio::test]
async fn what_kotlin_loses_ends_by_itself() {
    let small = SmallHost::new().await;
    let engine = engine();
    let lookup = Arc::new(Nothing);
    let held = Arc::downgrade(&lookup);
    let phone = engine.phone(&key(), "0.4.41".into(), lookup);
    let kept = phone.keep(&small.found());
    let standings = kept.standings();
    let _connection = soon(small.welcomes()).await;
    let cleaner = std::thread::spawn(move || {
        drop(phone);
        drop(kept);
        drop(standings);
    });
    cleaner.join().expect("no panic");
    // Rust held it for the phone and for the link, so neither is left.
    until("Kotlin's lookup is let go of", || held.strong_count() == 0).await;
}

/// Pairs with `small` up to the number.
async fn asks_its_user(phone: &Phone, small: &SmallHost) -> (Arc<Pairing>, Met) {
    let code = small.code();
    let pairs = async { tokio::join!(phone.pair(&code, "a phone".into()), small.shows("4821")) };
    let (paired, met) = soon(pairs).await;
    let Ok(Pair::Asked { pairing }) = paired else {
        panic!("nobody is asked: {paired:?}");
    };
    (pairing, met)
}

#[tokio::test]
async fn a_pairing_shows_its_number_and_hears_the_yes_however_often_it_is_asked() {
    let small = SmallHost::new().await;
    let phone = phone(&engine());
    let (pairing, mut met) = asks_its_user(&phone, &small).await;
    assert_eq!(
        (&*pairing.number(), &*pairing.host_name()),
        ("4821", "Studio")
    );
    assert_eq!(format!("{pairing:?}"), "Pairing { .. }");

    let hasty = timeout(Duration::from_millis(20), pairing.answered()).await;
    assert!(hasty.is_err(), "nobody has said yes: {hasty:?}");
    met.word(&PairingWord::Paired).await;
    assert_eq!(soon(pairing.answered()).await, Ok(()));
    assert_eq!(pairing.end(), Ok(()));
    assert_eq!(soon(pairing.answered()).await, Ok(()));
}

#[tokio::test]
async fn a_pairing_that_the_app_ends_is_stopped() {
    let small = SmallHost::new().await;
    let phone = phone(&engine());
    let (pairing, _met) = asks_its_user(&phone, &small).await;
    assert_eq!(pairing.end(), Ok(()));
    assert_eq!(soon(pairing.answered()).await, Err(PairError::Stopped));
}
