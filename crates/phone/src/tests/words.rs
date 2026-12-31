//! What a host says over a link that is kept: where it is found from now on.

use std::time::Duration;

use iroh::endpoint::SendStream;
use iroh::{Endpoint, RelayUrl, SecretKey};
use swarmed_protocol::{CloseCode, HostWord, frame};
use tokio::time::timeout;

use super::kept::{World, file, nothing_more_was_asked, patient, quick, stands, stands_up, world};
use super::served::{asked, both, closes};
use super::{PATIENCE, Relay, Seen, endpoint_on, found_at, phone, relay, takes, welcomes};
use crate::{Host, Kept, Standing};

/// Good for a relay as far as anyone can see, and nobody is there.
const NOBODY: &str = "https://127.0.0.1:1/";

fn addresses(relays: &[&RelayUrl]) -> Vec<String> {
    relays.iter().map(ToString::to_string).collect()
}

fn word(relays: &[String]) -> Vec<u8> {
    let relays = relays.to_vec();
    let word = HostWord::Relays { relays };
    word.framed().expect("a short list")
}

/// A word as a later version may say it.
fn unknown(body: &str) -> Vec<u8> {
    frame::framed(body.as_bytes(), frame::HOST_WORD).expect("a short word")
}

impl Seen {
    fn stream(&mut self) -> &mut SendStream {
        self.to_phone.as_mut().expect("the host welcomed the phone")
    }

    async fn says(&mut self, bytes: &[u8]) {
        self.stream().write_all(bytes).await.expect("a phone");
    }

    /// Waits until the phone has said that it hears no more.
    async fn is_not_heard(&mut self) {
        let stopped = timeout(PATIENCE, self.stream().stopped()).await;
        let stopped = stopped.expect("the phone says so in time");
        assert!(matches!(stopped, Ok(Some(_))), "{stopped:?}");
    }
}

/// Where the host is found that was found where `known` says.
async fn moves(kept: &Kept, known: &Host) -> Option<Host> {
    let after = timeout(PATIENCE, kept.host_after(known)).await;
    after.expect("the app is told")
}

/// The app is told nothing, and still waits.
async fn is_told_nothing(kept: &Kept, known: &Host) {
    let told = timeout(Duration::from_millis(200), kept.host_after(known)).await;
    assert!(told.is_err(), "{told:?}");
}

/// The host at `relay` on another endpoint with the same key, as another Swarmed on its data has it.
async fn same_host_on(relay: &Relay, key: SecretKey) -> Endpoint {
    endpoint_on(relay.map.clone(), key).await
}

#[tokio::test]
async fn a_told_list_is_used_from_the_next_try_on_and_given_to_the_app_once() {
    let (old, new) = tokio::join!(relay(), relay());
    let key = SecretKey::generate();
    let endpoint = same_host_on(&old, key.clone()).await;
    let host = found_at(&endpoint, &[&old]);
    let kept = phone().with_limits(&quick()).keep(&host);
    let mut seen = takes(&endpoint, welcomes()).await;
    let up = stands_up(&kept).await;
    assert_eq!(kept.host(), host);

    seen.says(&word(&addresses(&[&new.url]))).await;
    let moved = moves(&kept, &host).await.expect("it is told");
    assert_eq!(moved, found_at(&endpoint, &[&new]));
    assert_eq!(kept.host(), moved);
    assert_eq!(moves(&kept, &host).await, Some(moved.clone()), "asked late");
    is_told_nothing(&kept, &moved).await;
    assert_eq!(kept.standing(), up, "the link stays as it is");
    nothing_more_was_asked(&kept, &seen.connection).await;

    // Not at the old relay any more, so whoever gets in looked at the new one.
    endpoint.close().await;
    let there = same_host_on(&new, key).await;
    let again = takes(&there, welcomes()).await;
    stands_up(&kept).await;
    nothing_more_was_asked(&kept, &again.connection).await;
    is_told_nothing(&kept, &moved).await;
}

/// A link to the host at `world` that is up, and what it is found at once `says` was said to it and
/// then a list that is good.
async fn after(world: &World, says: &[Vec<u8>]) -> Vec<String> {
    let (kept, mut seen) = world.up().await;
    seen.says(&says.concat()).await;
    seen.says(&word(&[NOBODY.into()])).await;
    let moved = moves(&kept, &world.host).await.expect("it is told");
    nothing_more_was_asked(&kept, &seen.connection).await;
    moved.relay_addresses()
}

/// The first that the app hears of is the good one, so none before it changed anything.
#[tokio::test]
async fn a_list_that_names_nothing_new_or_good_and_a_word_nobody_knows_change_nothing() {
    let world = world(&quick()).await;
    let long = format!("{NOBODY}{}/", "a".repeat(200));
    let same = world.relay.url.to_string();
    let says = [
        word(&[]),
        word(&["http://127.0.0.1:1/".into()]),
        word(&[long]),
        word(&[same.clone(), same]),
        unknown(r#"{"word":"relays"}"#),
        unknown(r#"{"word":"moved","relays":["https://127.0.0.1:2/"]}"#),
        unknown("HTTP/1.1 200 OK"),
        unknown(""),
    ];
    assert_eq!(after(&world, &says).await, [NOBODY]);
}

/// What the host says so is the last it can say, and the link is as good as before.
async fn ends_the_hearing(world: &World, bytes: &[u8], ends: bool) {
    let (kept, mut seen) = world.up().await;
    seen.says(bytes).await;
    if ends {
        seen.stream().finish().expect("it is open");
    } else {
        seen.is_not_heard().await;
    }
    is_told_nothing(&kept, &world.host).await;
    nothing_more_was_asked(&kept, &seen.connection).await;
    assert_eq!(seen.connection.close_reason(), None);
}

#[tokio::test]
async fn a_word_over_the_limit_or_cut_short_and_the_streams_end_leave_the_link_alone() {
    let patient = patient();
    let (long, cut, end) = tokio::join!(world(&patient), world(&patient), world(&patient));
    let over = u32::try_from(frame::HOST_WORD + 1).expect("a short word");
    let over = over.to_be_bytes();
    tokio::join!(
        ends_the_hearing(&long, &over, false),
        ends_the_hearing(&cut, b"\0\0\0\x40{\"word\"", true),
        ends_the_hearing(&end, b"", true),
    );
}

#[tokio::test]
async fn a_word_changes_nothing_of_another_host() {
    let quick = quick();
    let (one, two) = tokio::join!(world(&quick), world(&quick));
    let ((kept, mut seen), (other, seen_other)) = tokio::join!(one.up(), two.up());
    seen.says(&word(&[NOBODY.into()])).await;
    let moved = moves(&kept, &one.host).await.expect("it is told");
    assert_eq!(moved.id(), one.host.id());
    is_told_nothing(&other, &two.host).await;

    closes(&seen_other.connection, CloseCode::NotUnderstood);
    let again = two.takes().await;
    stands_up(&other).await;
    nothing_more_was_asked(&other, &again.connection).await;
}

#[tokio::test]
async fn a_request_under_way_when_a_word_comes_gets_its_answer() {
    let world = world(&patient()).await;
    let (kept, mut seen) = world.up().await;
    let host = async {
        let asked = asked(&seen.connection).await;
        seen.says(&word(&[NOBODY.into()])).await;
        moves(&kept, &world.host).await.expect("it is told");
        asked.answers(200, "{}").await;
    };
    let file = file();
    let (answer, ()) = both(kept.ask(&file), host).await;
    assert_eq!(answer.map(|answer| answer.status), Ok(200));
}

/// Nothing comes after the end, but what came before it is not lost on an app that asks only then.
#[tokio::test]
async fn once_the_link_is_over_the_app_hears_the_last_list_and_then_that_there_is_no_more() {
    let world = world(&patient()).await;
    let (kept, mut seen) = world.up().await;
    seen.says(&word(&[NOBODY.into()])).await;
    let moved = moves(&kept, &world.host).await.expect("it is told");
    let (after, ()) = both(kept.host_after(&moved), async { kept.end() }).await;
    assert_eq!(after, None);
    stands(&kept, &Standing::Stopped).await;
    // Which of the two it sees first, the list or the end, is left to chance.
    for _ in 0..20 {
        assert_eq!(moves(&kept, &world.host).await, Some(moved.clone()));
        assert_eq!(moves(&kept, &moved).await, None);
    }
}
