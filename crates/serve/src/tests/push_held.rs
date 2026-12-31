//! A push that is held back while somebody uses the Mac, from the core to what a phone reads, with what
//! stands in for Google's push service between the two, and a program in place of macOS's `ioreg`. All
//! that decides whether one is held back is in the core's tests, which give the time in.

use swarmed_phone::WaitingKind;
use tokio::time::sleep;

use super::push_told::{AS_LONG, Told};
use super::push_world::{listed, stands, untouched_for, waits};
use crate::push::LOOKED_EVERY;

/// Somebody touched the Mac so long ago, in seconds, that it is asked again after three.
const USED: u64 = 117;

/// Nobody has touched it for long enough.
const LEFT: u64 = 120;

/// Side by side, since each has to wait for as long as a push would take.
#[tokio::test]
async fn what_waits_goes_in_one_push_once_nobody_is_at_the_mac() {
    let (pressing, finished) = (Told::new().await, Told::new().await);
    let asks = waits(&pressing.host, "asks", "waiting");
    waits(&pressing.host, "finished", "idle");
    waits(&finished.host, "finished", "idle");
    let mut sends = Vec::new();
    for told in [&pressing, &finished] {
        untouched_for(&told.host.paths, USED);
        sends.push(told.sends());
    }
    // One look after the five seconds at least, and time for a push.
    sleep(LOOKED_EVERY * 2 + AS_LONG).await;
    for told in [&pressing, &finished] {
        told.google.is_left_alone("somebody is at the Mac");
    }
    waits(&pressing.host, "failed", "errored");
    for told in [&pressing, &finished] {
        untouched_for(&told.host.paths, LEFT);
    }

    let push = pressing.google.next(0).await;
    assert_eq!(push.header("Urgency"), "high");
    let all = pressing.phone.waits(&push);
    let kinds = [
        ("asks", WaitingKind::NeedsYou),
        ("failed", WaitingKind::Failed),
        ("finished", WaitingKind::Finished),
    ];
    assert_eq!(listed(&all), kinds);
    let quiet: Vec<bool> = all.waits.iter().map(|one| one.quiet).collect();
    assert_eq!(quiet, [false, false, true], "it was shown on the Mac");
    let push = finished.google.next(0).await;
    assert_eq!(push.header("Urgency"), "normal");
    assert!(finished.phone.waits(&push).waits[0].quiet);
    sleep(AS_LONG).await;
    assert_eq!(finished.google.came().len(), 1);

    // Back at the Mac they answer it there, and the phone's notice goes though they stay.
    untouched_for(&pressing.host.paths, USED);
    stands(&pressing.host, asks, "working");
    waits(&pressing.host, "asks too", "waiting");
    let push = pressing.google.next(1).await;
    assert_eq!(push.header("Urgency"), "normal");
    assert_eq!(listed(&pressing.phone.waits(&push)), kinds[1..]);
    sleep(AS_LONG).await;
    assert_eq!(pressing.google.came().len(), 2);
}
