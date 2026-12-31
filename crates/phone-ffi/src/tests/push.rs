//! What the app asks a host about its notices, and what a push says, as Kotlin has them.

use std::fmt::Debug;
use std::sync::Arc;
use std::time::Duration;

use swarmed_phone as theirs;
use swarmed_protocol::{Door, Method};
use tokio::time::timeout;

use super::host::{SmallHost, asked};
use super::{engine, phone, soon};
use crate::calls::Place;
use crate::{
    AskError, Kept, PushError, PushRegistration, PushStanding, PushTried, Pushed,
    RegisteringAtRest, Waiting, WaitingKind, read_push,
};

const ADDRESS: &str = "https://fcm.googleapis.com/fcm/send/made-up-address-of-no-phone";

fn point(of: u8) -> String {
    theirs::PushKey::new([of; 65]).written()
}

fn registration() -> PushRegistration {
    PushRegistration {
        address: ADDRESS.into(),
        signer: point(4),
        key: point(5),
        secret: theirs::PushSecret::new([7; 16]).written(),
        off: vec![WaitingKind::Finished, WaitingKind::Failed],
    }
}

/// What `asks` comes to on a kept link, where the host answers with `status` and `body`. What it was
/// asked is given to `sees`.
async fn answered<T>(
    (status, body): (u16, &str),
    sees: impl Fn(Method, &str, &[u8]),
    asks: impl AsyncFn(&Kept) -> T,
) -> T {
    let small = SmallHost::new().await;
    let phone = phone(&engine());
    let kept = phone.keep(&small.found());
    let connection = soon(small.welcomes()).await;
    // Only this one waits for a link, and the others are to find one.
    let up = async { tokio::join!(kept.push_standing(), answers(&connection, 200, OFF)) };
    let (stands, _off) = soon(up).await;
    stands.expect("the host says so");

    let host = async {
        let was = answers(&connection, status, body).await;
        sees(was.head.method, &was.head.path, &was.body);
    };
    soon(async { tokio::join!(asks(&kept), host) }).await.0
}

/// How notices stand on a host that has them off.
const OFF: &str = r#"{"on":false,"registered":false}"#;

/// Answers the next request, which has to be at the door for pushes.
async fn answers(
    connection: &iroh::endpoint::Connection,
    status: u16,
    body: &str,
) -> super::host::Asked {
    let mut asked = asked(connection).await;
    assert_eq!(asked.head.door, Door::Push);
    let length = u64::try_from(body.len()).expect("a short body");
    asked.answers(status, Some(length), body).await;
    asked
}

#[tokio::test]
async fn how_notices_stand_comes_with_the_key_as_text() {
    let key = point(4);
    let body = format!(r#"{{"on":true,"key":"{key}","registered":true}}"#);
    let at = |method, path: &str, _: &[u8]| assert_eq!((method, path), (Method::Get, "/"));
    let stands = answered((200, &body), at, async |kept| kept.push_standing().await);
    let on = PushStanding {
        on: true,
        key: Some(key),
        registered: true,
    };
    assert_eq!(stands.await, Ok(on));

    let off = answered((200, OFF), at, async |kept| kept.push_standing().await);
    let nothing = PushStanding {
        on: false,
        key: None,
        registered: false,
    };
    assert_eq!(off.await, Ok(nothing));
}

/// Sees that the host was told all that [`registration`] has.
#[track_caller]
fn is_the_registration(method: Method, path: &str, body: &[u8]) {
    assert_eq!((method, path), (Method::Post, "/"));
    let read = theirs::PushRegistration::read(body).expect("a registration");
    let given = registration();
    assert_eq!(read.address.as_str(), given.address);
    assert_eq!(read.signer.written(), given.signer);
    assert_eq!(read.key.written(), given.key);
    assert_eq!(read.secret.written(), given.secret);
    let off = [theirs::WaitingKind::Failed, theirs::WaitingKind::Finished];
    assert_eq!(read.off, off.into());
}

#[tokio::test]
async fn a_registration_reaches_the_host_with_all_that_it_has() {
    let done = answered((200, "{}"), is_the_registration, async |kept| {
        kept.push_register(registration()).await
    });
    assert_eq!(done.await, Ok(()));
}

fn begins(kept: &Kept) -> Arc<RegisteringAtRest> {
    let begun = kept.push_register_at_rest(registration());
    begun.expect("a registration")
}

/// What comes of telling the host at rest, where it answers so and stays until the phone is gone.
async fn answered_at_rest(small: &SmallHost, kept: &Kept, status: u16, body: &str) -> Told {
    let host = async {
        let connection = small.welcomes().await;
        let was = answers(&connection, status, body).await;
        is_the_registration(was.head.method, &was.head.path, &was.body);
        connection.closed().await;
    };
    let begun = begins(kept);
    soon(async { tokio::join!(begun.answered(), host) }).await.0
}

type Told = Result<(), PushError>;

const fn because(why: AskError) -> Told {
    Err(PushError::Asked { why })
}

#[tokio::test]
async fn a_link_at_rest_tells_the_host_and_hears_how_it_refuses() {
    let small = SmallHost::new().await;
    let engine = engine();
    let phone = phone(&engine);
    let kept = phone.keep_at_rest(&small.found());
    assert_eq!(answered_at_rest(&small, &kept, 200, "{}").await, Ok(()));
    let nothing_here = r#"{"error":"Nothing is here."}"#;
    let old = answered_at_rest(&small, &kept, 404, nothing_here);
    assert_eq!(old.await, Err(PushError::TooOld));
    let off = r#"{"error":"Notices are off."}"#;
    let refused = AskError::Refused {
        status: 409,
        error: "Notices are off.".into(),
    };
    let newer = answered_at_rest(&small, &kept, 409, off);
    assert_eq!(newer.await, because(refused));

    let unreadable = PushRegistration {
        key: String::new(),
        ..registration()
    };
    let unreadable = kept.push_register_at_rest(unreadable);
    assert_eq!(unreadable.map(|_begun| ()), Err(PushError::Unreadable));
}

#[tokio::test]
async fn a_link_that_is_wanted_leaves_it_to_the_app_and_so_does_one_that_is_woken() {
    let small = SmallHost::new().await;
    let engine = engine();
    let wanted = phone(&engine).keep(&small.found());
    let told = soon(begins(&wanted).answered()).await;
    assert_eq!(told, because(AskError::NotSent));

    let small = SmallHost::new().await;
    let kept = phone(&engine).keep_at_rest(&small.found());
    let host = async {
        let connection = small.welcomes().await;
        let _asked = asked(&connection).await;
        assert_eq!(kept.try_now(), Ok(()));
        small.welcomes().await
    };
    let begun = begins(&kept);
    let (told, _up) = soon(async { tokio::join!(begun.answered(), host) }).await;
    assert_eq!(told, because(AskError::NoAnswer));
}

/// As the system stops the job: the app ends it, and still hears what came of it.
#[tokio::test]
async fn an_app_that_ends_telling_the_host_at_rest_hears_whether_it_had_gone_out() {
    let small = SmallHost::new().await;
    let kept = phone(&engine()).keep_at_rest(&small.found());
    let before = begins(&kept);
    assert_eq!(before.end(), Ok(()));
    let told = soon(before.answered()).await;
    assert_eq!(told, because(AskError::NotSent));

    let begun = begins(&kept);
    let connection = soon(small.welcomes()).await;
    let _asked = soon(asked(&connection)).await;
    let given_up = timeout(Duration::from_millis(50), begun.answered()).await;
    assert!(given_up.is_err(), "nobody answered: {given_up:?}");
    assert_eq!(connection.close_reason(), None, "that ends nothing");
    assert_eq!(before.end(), Ok(()));
    assert_eq!(connection.close_reason(), None, "nor does one that is over");
    assert_eq!(begun.end(), Ok(()));
    // The goodbye alone takes two seconds.
    let told = timeout(Duration::from_millis(500), begun.answered()).await;
    assert_eq!(told, Ok(because(AskError::NoAnswer)));
    soon(connection.closed()).await;

    let again = answered_at_rest(&small, &kept, 200, "{}").await;
    assert_eq!(again, Ok(()));
    assert_eq!(begun.end(), Ok(()));
    let told = soon(begun.answered()).await;
    assert_eq!(told, because(AskError::NoAnswer), "the answer stays");
}

#[tokio::test]
async fn telling_the_host_at_rest_ends_once_kotlin_lets_go_of_it() {
    let small = SmallHost::new().await;
    let engine = engine();
    let phone = phone(&engine);
    let kept = phone.keep_at_rest(&small.found());
    let host = async {
        let connection = small.welcomes().await;
        let _asked = asked(&connection).await;
        connection
    };
    let begun = begins(&kept);
    let connection = soon(host).await;
    drop(begun);
    soon(connection.closed()).await;
    let again = answered_at_rest(&small, &kept, 200, "{}").await;
    assert_eq!(again, Ok(()));
}

#[tokio::test]
async fn notices_end_and_a_sample_is_asked_for() {
    let ends = |method, path: &str, _: &[u8]| assert_eq!((method, path), (Method::Post, "/end"));
    let ended = answered((200, "{}"), ends, async |kept| kept.push_end().await);
    assert_eq!(ended.await, Ok(()));

    let sample = |method, path: &str, _: &[u8]| assert_eq!((method, path), (Method::Post, "/try"));
    let gone = r#"{"outcome":"gone"}"#;
    let tried = answered((200, gone), sample, async |kept| kept.push_try().await);
    assert_eq!(tried.await, Ok(PushTried::Gone));
}

#[tokio::test]
async fn a_host_that_is_too_old_is_told_from_one_that_refuses() {
    let register = async |kept: &Kept| kept.push_register(registration()).await;
    let nothing_here = r#"{"error":"Nothing is here."}"#;
    let old = answered((404, nothing_here), |_, _, _| (), register);
    assert_eq!(old.await, Err(PushError::TooOld));

    let off = r#"{"error":"Notices are off."}"#;
    let refused = answered((409, off), |_, _, _| (), register);
    let why = AskError::Refused {
        status: 409,
        error: "Notices are off.".into(),
    };
    assert_eq!(refused.await, Err(PushError::Asked { why }));
}

/// A link that has ended sends nothing, so whatever came of it is not from a host.
#[tokio::test]
async fn a_registration_that_is_none_is_a_failure_of_its_own_and_is_not_sent() {
    let small = SmallHost::new().await;
    let kept = phone(&engine()).keep(&small.found());
    assert_eq!(kept.end(), Ok(()));
    let not_sent = PushError::Asked {
        why: AskError::NotSent,
    };
    let sound = soon(kept.push_register(registration())).await;
    assert_eq!(sound, Err(not_sent.clone()));
    assert_eq!(soon(kept.push_end()).await, Err(not_sent.clone()));
    assert_eq!(soon(kept.push_try()).await, Err(not_sent));

    let marked = || String::from("made-up-mark");
    let secret = registration().secret;
    for broken in [
        PushRegistration {
            signer: marked(),
            ..registration()
        },
        PushRegistration {
            key: secret,
            ..registration()
        },
        PushRegistration {
            secret: point(5),
            ..registration()
        },
        PushRegistration {
            secret: String::new(),
            ..registration()
        },
    ] {
        let error = soon(kept.push_register(broken)).await;
        let error = error.expect_err("it is no registration");
        assert_eq!(error, PushError::Unreadable);
        assert_eq!(format!("{error:?} {error}"), "Unreadable Unreadable");
    }
}

#[test]
fn every_case_keeps_its_name() {
    fn alike<T: Debug + Copy, O: Debug + From<T>>(cases: &[T]) {
        for their in cases {
            assert_eq!(format!("{:?}", O::from(*their)), format!("{their:?}"));
        }
    }
    alike::<_, PushTried>(&[
        theirs::PushTried::Sent,
        theirs::PushTried::Gone,
        theirs::PushTried::NotReached,
        theirs::PushTried::Unknown,
    ]);
    let kinds = [
        theirs::WaitingKind::NeedsYou,
        theirs::WaitingKind::Failed,
        theirs::WaitingKind::Finished,
    ];
    alike::<_, WaitingKind>(&kinds);
    alike::<_, theirs::WaitingKind>(&kinds.map(WaitingKind::from));
    for (their, ours) in [
        (theirs::Pushed::Sample, Pushed::Sample),
        (theirs::Pushed::NotPaired, Pushed::NotPaired),
        (theirs::Pushed::SomethingWaits, Pushed::SomethingWaits),
        (theirs::Pushed::Unknown, Pushed::Unknown),
    ] {
        assert_eq!(Pushed::from(their), ours);
    }
    let why = theirs::AskError::NoAnswer;
    let asked = PushError::from(theirs::PushError::Asked(why));
    let why = AskError::NoAnswer;
    assert_eq!(asked, PushError::Asked { why });

    let place = || String::from("push.rs:88");
    let why = AskError::Broke { place: place() };
    assert_eq!(PushError::from(Place(place())), PushError::Asked { why });
}

fn roses() -> theirs::Waiting {
    theirs::Waiting {
        session: 12,
        title: "Water the roses".into(),
        repository: Some("garden".into()),
        task: "water-the-roses".into(),
        kind: theirs::WaitingKind::NeedsYou,
        since: 1_798_279_200,
        quiet: true,
    }
}

#[test]
fn a_push_keeps_all_that_it_says() {
    let waits = theirs::Waits {
        number: 7,
        waits: vec![roses()],
        more: 3,
    };
    let written = swarmed_protocol::Push::Waits(waits).written(1);
    let read = read_push(written.into()).expect("nothing breaks");
    let roses = Waiting {
        session: 12,
        title: "Water the roses".into(),
        repository: Some("garden".into()),
        task: "water-the-roses".into(),
        kind: WaitingKind::NeedsYou,
        since: 1_798_279_200,
        quiet: true,
    };
    let waits = Pushed::Waits {
        number: 7,
        waits: vec![roses],
        more: 3,
    };
    assert_eq!(read, waits);

    for unreadable in [&b""[..], b"{}", b"\xff"] {
        assert_eq!(read_push(unreadable.into()), Ok(Pushed::SomethingWaits));
    }
}

/// Kotlin has no number that is as high, and would take it for one below zero.
#[test]
fn more_than_kotlin_can_count_is_as_many_as_it_can() {
    let waits = theirs::Waits {
        number: 7,
        waits: Vec::new(),
        more: usize::MAX,
    };
    let Pushed::Waits { more, .. } = theirs::Pushed::Waits(waits).into() else {
        panic!("a list stays one");
    };
    assert_eq!(more, i64::MAX);
}

#[test]
fn no_text_shows_an_address_a_key_a_secret_or_a_name() {
    let standing = PushStanding {
        on: true,
        key: Some(point(4)),
        registered: false,
    };
    let pushed = Pushed::Waits {
        number: 7,
        waits: vec![roses().into()],
        more: 0,
    };
    let texts = format!("{:?} {standing:?} {pushed:?}", registration());
    assert_eq!(
        texts,
        "PushRegistration { .. } PushStanding { on: true, registered: false, .. } \
         Waits { number: 7, waits: [Waiting { session: 12, kind: NeedsYou, since: 1798279200, .. }], \
         more: 0 }"
    );
}
