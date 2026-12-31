//! The door for notices, asked as the app asks it.

use swarmed_phone::{AskError, Link, PushAddress, PushError, PushKey, PushStanding, PushTried};
use swarmed_protocol::{Door, Method, PUSH_END_PATH, PUSH_TRY_PATH};

use super::{Paired, Request, asks, page, within};
use crate::page::Page;
use crate::push_door::LONGEST;
use crate::pushes::{ANOTHER_KEY, NO_ADDRESS, NOT_REGISTERED, OFF, TOO_SOON, registration};

async fn stand(link: &Link) -> PushStanding {
    within(link.push_standing()).await.expect("how they stand")
}

/// The key that notices are signed with, on a host that has them on.
async fn signer(link: &Link) -> PushKey {
    stand(link).await.key.expect("a key")
}

fn refused<T>(status: u16, error: &str) -> Result<T, PushError> {
    let error = error.to_owned();
    Err(AskError::Refused { status, error }.into())
}

/// Has a phone register with a stand-in with this `page`, and end that again.
async fn registers_and_ends(page: Option<Page>) {
    let paired = Paired::with(page).await;
    let link = paired.link().await;
    let standing = stand(&link).await;
    assert!(standing.on && !standing.registered);
    let to = registration(&standing.key.expect("a key"), "a");
    assert_eq!(within(link.push_register(&to)).await, Ok(()));
    assert!(stand(&link).await.registered);
    assert_eq!(within(link.push_end()).await, Ok(()));
    assert!(!stand(&link).await.registered);
}

/// Each has its own way to answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_registers_for_notices_and_ends_that_with_a_page_or_without() {
    tokio::join!(registers_and_ends(None), registers_and_ends(Some(page())));
}

/// So the app is seen to ask anew once it is refused, as it has to.
#[tokio::test(flavor = "multi_thread")]
async fn how_notices_stand_changes_while_a_phone_is_connected_and_ends_no_link() {
    let paired = Paired::with(None).await;
    let link = paired.link().await;
    let before = registration(&signer(&link).await, "a");
    paired.stand_in.hears("off");
    let registers = within(link.push_register(&before)).await;
    assert_eq!(registers, refused(409, OFF));
    assert!(!stand(&link).await.on);

    paired.stand_in.hears("on");
    paired.stand_in.hears("rekey");
    let registers = within(link.push_register(&before)).await;
    assert_eq!(registers, refused(409, ANOTHER_KEY));
    let now = registration(&signer(&link).await, "b");
    assert_eq!(within(link.push_register(&now)).await, Ok(()));

    paired.stand_in.hears("gone");
    assert_eq!(within(link.push_try()).await, Ok(PushTried::Gone));
    assert!(!stand(&link).await.registered);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sample_is_for_a_registered_phone_and_can_miss_google() {
    let paired = Paired::with(None).await;
    let link = paired.link().await;
    assert_eq!(within(link.push_try()).await, refused(409, NOT_REGISTERED));
    let to = registration(&signer(&link).await, "a");
    within(link.push_register(&to)).await.expect("registers");
    paired.stand_in.hears("nosample");
    assert_eq!(within(link.push_try()).await, Ok(PushTried::NotReached));
    assert_eq!(within(link.push_try()).await, refused(429, TOO_SOON));
}

#[tokio::test(flavor = "multi_thread")]
async fn it_can_be_a_host_from_before_there_were_notices() {
    for page in [None, Some(page())] {
        let paired = Paired::with(page).await;
        paired.stand_in.hears("keep");
        let link = paired.link().await;
        let standing = within(link.push_standing()).await;
        assert_eq!(standing.err(), Some(PushError::TooOld));
        assert_eq!(within(link.push_try()).await, Err(PushError::TooOld));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_no_question_about_notices_is_refused_as_by_a_real_host() {
    let paired = Paired::with(None).await;
    let link = paired.link().await;
    let ask = |method, path: &str| Request::new(Door::Push, method, path);
    for (request, status) in [
        (ask(Method::Get, "/1"), 404),
        (ask(Method::Get, PUSH_END_PATH), 405),
        (ask(Method::Get, PUSH_TRY_PATH), 405),
        (ask(Method::Post, "/"), 400),
        (ask(Method::Post, "/").with_body("{}"), 400),
        (
            ask(Method::Post, "/").with_body(vec![b' '; LONGEST + 1]),
            413,
        ),
    ] {
        let asked = format!("{request:?}");
        assert_eq!(asks(&link, request).await.status, status, "{asked}");
    }
    let mut elsewhere = registration(&signer(&link).await, "a");
    elsewhere.address = PushAddress::new("https://example.com/wp/a");
    let registers = within(link.push_register(&elsewhere)).await;
    assert_eq!(registers, refused(400, NO_ADDRESS));
}
