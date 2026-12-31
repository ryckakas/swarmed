//! What the app asks a host about its notices, of one that knows of them, one that is too old, and one
//! that goes meanwhile.

use swarmed_protocol::{CloseCode, Door, Method};

use super::kept::{World, nothing_more_was_asked, patient, quick, stands_up, world};
use super::served::{Asked, asked, both, closes};
use crate::{
    AskError, Kept, PushAddress, PushError, PushKey, PushRegistration, PushSecret, PushTried,
};

/// How notices stand on a host that has them off.
const OFF: &str = r#"{"on":false,"registered":false}"#;

const ADDRESS: &str = "https://fcm.googleapis.com/wp/a-phone";

pub(super) fn registration() -> PushRegistration {
    let mut point = [7; 65];
    point[0] = 4;
    let mut host = point;
    host[1] = 8;
    PushRegistration {
        address: PushAddress::new(ADDRESS),
        signer: PushKey::new(host),
        key: PushKey::new(point),
        secret: PushSecret::new([9; 16]),
        off: [].into(),
    }
}

/// Each of the four things that the app asks, one after the other: what came of it.
async fn all_asked(kept: &Kept) -> [Result<(), PushError>; 4] {
    [
        kept.push_standing().await.map(drop),
        kept.push_register(&registration()).await,
        kept.push_end().await,
        kept.push_try().await.map(drop),
    ]
}

/// Answers all four with `status` and `body`.
async fn all_answered(world: &World, status: u16, body: &str) -> [Result<(), PushError>; 4] {
    let (kept, seen) = world.up().await;
    let answers = async {
        for _ in 0..4 {
            asked(&seen.connection).await.answers(status, body).await;
        }
    };
    both(all_asked(&kept), answers).await.0
}

#[track_caller]
fn is_at(asked: &Asked, method: Method, path: &str) {
    let head = &asked.head;
    assert_eq!((head.door, head.method), (Door::Push, method));
    assert_eq!(head.path, path);
    assert!(head.press.is_none() && head.headers.is_empty());
}

#[tokio::test]
async fn each_is_asked_at_the_door_for_pushes_and_its_answer_read() {
    let world = world(&quick()).await;
    let (kept, seen) = world.up().await;
    let host = async {
        let standing = asked(&seen.connection).await;
        is_at(&standing, Method::Get, "/");
        assert_eq!(standing.head.length, 0);
        standing.answers(200, OFF).await;

        let registers = asked(&seen.connection).await;
        is_at(&registers, Method::Post, "/");
        let read = PushRegistration::read(&registers.body);
        assert_eq!(read, Ok(registration()));
        registers.answers(200, "{}").await;

        let ends = asked(&seen.connection).await;
        is_at(&ends, Method::Post, "/end");
        assert_eq!(ends.head.length, 0);
        ends.answers(200, "{}").await;

        let tries = asked(&seen.connection).await;
        is_at(&tries, Method::Post, "/try");
        assert_eq!(tries.head.length, 0);
        let gone = serde_json::to_string(&PushTried::Gone).expect("JSON");
        tries.answers(200, &gone).await;
    };
    let app = async {
        let standing = kept.push_standing().await.expect("is told");
        assert!(!standing.on && standing.key.is_none() && !standing.registered);
        kept.push_register(&registration())
            .await
            .expect("registers");
        kept.push_end().await.expect("ends");
        kept.push_try().await
    };
    assert_eq!(both(app, host).await.0, Ok(PushTried::Gone));
}

#[tokio::test]
async fn a_host_that_is_too_old_is_told_from_one_that_refuses() {
    let quick = quick();
    let (old, newer) = tokio::join!(world(&quick), world(&quick));
    let (by_old, by_newer) = tokio::join!(
        all_answered(&old, 404, r#"{"error":"Nothing is here."}"#),
        all_answered(&newer, 409, r#"{"error":"Notices are off."}"#),
    );
    assert_eq!(by_old, [const { Err(PushError::TooOld) }; 4]);
    let no = AskError::Refused {
        status: 409,
        error: "Notices are off.".to_owned(),
    };
    let no = Err(PushError::Asked(no));
    assert_eq!(by_newer, [no.clone(), no.clone(), no.clone(), no]);
}

#[tokio::test]
async fn how_they_stand_is_asked_once_more_of_a_host_that_went_and_what_does_something_is_not() {
    let world = world(&quick()).await;
    let (kept, seen) = world.up().await;
    let goes = async {
        asked(&seen.connection).await;
        closes(&seen.connection, CloseCode::Going);
        let seen = world.takes().await;
        asked(&seen.connection).await.answers(200, OFF).await;
        seen
    };
    let (standing, seen) = both(kept.push_standing(), goes).await;
    assert!(!standing.expect("is told").on);

    let goes = async {
        asked(&seen.connection).await;
        closes(&seen.connection, CloseCode::Going);
        world.takes().await
    };
    let to = registration();
    let (registered, seen) = both(kept.push_register(&to), goes).await;
    assert_eq!(registered, Err(AskError::NoAnswer.into()));
    stands_up(&kept).await;
    nothing_more_was_asked(&kept, &seen.connection).await;
}

#[tokio::test]
async fn nothing_is_sent_without_a_link() {
    let world = world(&patient()).await;
    let kept = world.phone.keep(&world.host);
    let not_sent = || Err(PushError::Asked(AskError::NotSent));
    assert_eq!(kept.push_register(&registration()).await, not_sent());
    assert_eq!(kept.push_end().await, not_sent());
    assert_eq!(kept.push_try().await.map(drop), not_sent());
}

#[test]
fn no_debug_tells_where_a_phone_gets_its_pushes() {
    let written = format!("{:?}", registration());
    let as_json = serde_json::to_value(registration()).expect("JSON");
    for secret in ["address", "signer", "key", "secret"] {
        let secret = as_json[secret].as_str().expect("is written");
        assert!(!written.contains(secret), "{written}");
    }
    assert!(!written.contains("a-phone"), "{written}");
}
