//! Looking up names by Kotlin, with a stand-in for it.

use std::future::pending;
use std::net::IpAddr;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Weak};
use std::time::Duration;

use swarmed_phone::{Family as Asked, Names, NotFound};
use tokio::time::timeout;
use uniffi::{LiftReturn, RustCallStatus, UnexpectedUniFFICallbackError};

use super::PATIENCE;
use crate::UniFfiTag;
use crate::lookup::ByKotlin;
use crate::{Family, Lookup, LookupError};

type Found = Result<Vec<Vec<u8>>, LookupError>;

/// Answers every lookup with the same.
struct Says(Found);

#[async_trait::async_trait]
impl Lookup for Says {
    async fn addresses(&self, name: String, family: Family) -> Found {
        assert_eq!((name.as_str(), family), ("relay.example", Family::V6));
        self.0.clone()
    }
}

async fn finds(found: Found) -> Result<Vec<IpAddr>, NotFound> {
    let names = ByKotlin::new(Arc::new(Says(found)));
    names.look_up("relay.example".into(), Asked::V6).await
}

#[tokio::test]
async fn the_addresses_kotlin_finds_are_read_from_their_bytes() {
    let loopback = [[0; 15].as_slice(), &[1]].concat();
    let found = finds(Ok(vec![vec![127, 0, 0, 1], loopback])).await;
    let addresses = ["127.0.0.1", "::1"].map(|address| address.parse().expect("an address"));
    assert_eq!(found, Ok(addresses.to_vec()));
}

#[tokio::test]
async fn bytes_that_are_no_address_make_the_lookup_fail() {
    for length in [0, 1, 3, 5, 15, 17] {
        let found = finds(Ok(vec![vec![127, 0, 0, 1], vec![1; length]])).await;
        assert_eq!(found, Err(NotFound), "{length}");
    }
}

#[tokio::test]
async fn a_failure_of_kotlins_is_one() {
    assert_eq!(finds(Err(LookupError::NotFound)).await, Err(NotFound));
}

/// As UniFFI hands over an exception that Kotlin did not mean to throw.
#[test]
fn an_exception_nobody_meant_is_a_failure_that_says_nothing() {
    let text = "java.lang.SecurityException: relay.example is 192.0.2.7";
    let status = RustCallStatus::error(text);
    let nothing = uniffi::RustBuffer::new();
    let lifted = <Found as LiftReturn<UniFfiTag>>::lift_foreign_return(nothing, status);
    assert_eq!(lifted, Err(LookupError::NotFound));

    let error = LookupError::from(UnexpectedUniFFICallbackError::new(text));
    assert_eq!(format!("{error:?} {error}"), "NotFound NotFound");
}

/// Never answers, and says when it was given up.
struct Waits(Sender<()>);

struct GivenUp(Sender<()>);

impl Drop for GivenUp {
    fn drop(&mut self) {
        self.0.send(()).expect("somebody asks");
    }
}

#[async_trait::async_trait]
impl Lookup for Waits {
    async fn addresses(&self, _: String, _: Family) -> Found {
        let _given_up = GivenUp(self.0.clone());
        pending().await
    }
}

#[tokio::test]
async fn a_lookup_that_is_given_up_is_given_up_in_kotlin() {
    let (waits, given_up) = channel();
    let names = ByKotlin::new(Arc::new(Waits(waits)));
    let looks_up = names.look_up("relay.example".into(), Asked::V4);
    let found = timeout(Duration::from_millis(20), looks_up).await;
    assert!(found.is_err(), "{found:?}");
    given_up.recv_timeout(PATIENCE).expect("it was given up");
}

#[tokio::test]
async fn once_it_ends_kotlins_object_is_let_go_of_and_nothing_is_found() {
    let lookup = Arc::new(Says(Ok(vec![vec![127, 0, 0, 1]])));
    let held: Weak<Says> = Arc::downgrade(&lookup);
    let names = ByKotlin::new(lookup);
    assert!(!names.has_ended());
    names.ends();
    assert!(names.has_ended());
    assert!(held.upgrade().is_none(), "it is still held");
    let found = names.look_up("relay.example".into(), Asked::V6).await;
    assert_eq!(found, Err(NotFound));
}
