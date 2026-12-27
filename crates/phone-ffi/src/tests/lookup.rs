//! Looking up names by Kotlin, with a stand-in for it.

use std::future::pending;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

use swarmed_phone::{Family as Asked, Names, NotFound};
use tokio::time::{sleep, timeout};
use uniffi::{LiftReturn, RustCallStatus, UnexpectedUniFFICallbackError};

use super::{PATIENCE, engine, soon};
use crate::UniFfiTag;
use crate::lookup::{ByKotlin, one_answer};
use crate::{Broken, Family, Lookup, LookupError};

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
    let names = ByKotlin(Arc::new(Says(found)));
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
    let names = ByKotlin(Arc::new(Waits(waits)));
    let looks_up = names.look_up("relay.example".into(), Asked::V4);
    let found = timeout(Duration::from_millis(20), looks_up).await;
    assert!(found.is_err(), "{found:?}");
    given_up.recv_timeout(PATIENCE).expect("it was given up");
}

/// Takes its time to answer, and counts what it was asked and what it answered.
#[derive(Default)]
struct Counts {
    asked: AtomicU32,
    answered: AtomicU32,
    /// The most that were asked and not yet answered at one moment.
    at_once: AtomicU32,
}

#[async_trait::async_trait]
impl Lookup for Counts {
    async fn addresses(&self, _: String, _: Family) -> Found {
        let asked = self.asked.fetch_add(1, Ordering::SeqCst) + 1;
        let open = asked - self.answered.load(Ordering::SeqCst);
        self.at_once.fetch_max(open, Ordering::SeqCst);
        sleep(Duration::from_millis(20)).await;
        self.answered.fetch_add(1, Ordering::SeqCst);
        Err(LookupError::NotFound)
    }
}

/// On a thread that knows nothing of Tokio, as the one is that loads the library.
#[test]
fn the_first_answer_is_asked_for_once_and_waited_for() {
    let counts = Arc::new(Counts::default());
    let lookup: Arc<dyn Lookup> = Arc::<Counts>::clone(&counts);
    assert_eq!(engine().first_answer(lookup), Ok(true));
    assert_eq!(counts.asked.load(Ordering::SeqCst), 1);
    assert_eq!(counts.answered.load(Ordering::SeqCst), 1);
}

/// Should the library ever be loaded on two threads at once.
#[test]
fn two_first_answers_never_meet() {
    let counts = Arc::new(Counts::default());
    let together = Barrier::new(2);
    let loads = || {
        let lookup: Arc<dyn Lookup> = Arc::<Counts>::clone(&counts);
        let engine = engine();
        together.wait();
        engine.first_answer(lookup)
    };
    thread::scope(|threads| {
        let other = threads.spawn(loads);
        assert_eq!(loads(), Ok(true));
        assert_eq!(other.join().expect("no panic"), Ok(true));
    });
    assert_eq!(counts.answered.load(Ordering::SeqCst), 2);
    assert_eq!(counts.at_once.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_first_answer_that_never_comes_is_given_up() {
    let (waits, given_up) = channel();
    let first = one_answer(Arc::new(Waits(waits)), Duration::from_millis(20));
    assert!(!soon(first).await, "nobody answered");
    given_up.recv_timeout(PATIENCE).expect("it was given up");
}

struct Breaks;

/// The line on which the next one breaks.
const BREAKS: u32 = line!() + 5;

#[async_trait::async_trait]
impl Lookup for Breaks {
    async fn addresses(&self, _: String, _: Family) -> Found {
        panic!("this text must not come out");
    }
}

#[test]
fn a_first_answer_that_breaks_says_where_and_no_more() {
    let broken = engine().first_answer(Arc::new(Breaks));
    let place = format!("lookup.rs:{BREAKS}");
    assert_eq!(broken, Err(Broken::Broke { place }));
}
