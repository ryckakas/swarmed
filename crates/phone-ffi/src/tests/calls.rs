//! What becomes of calls that break, and of those that are given up.

use std::collections::BTreeSet;
use std::panic::resume_unwind;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use tokio::task::yield_now;

use super::{PATIENCE, engine, soon, until};
use crate::calls::{Held, Place, caught};
use crate::{Broken, Trial};

/// Says on which thread it was dropped.
struct Notes(Sender<Option<String>>);

impl Drop for Notes {
    fn drop(&mut self) {
        let name = thread::current().name().map(String::from);
        self.0.send(name).expect("somebody asks");
    }
}

fn notes() -> (Notes, Receiver<Option<String>>) {
    let (notes, dropped) = channel();
    (Notes(notes), dropped)
}

fn was_dropped_by_the_runtime(dropped: &Receiver<Option<String>>) {
    let name = dropped.recv_timeout(PATIENCE).expect("it is dropped");
    assert_eq!(name.as_deref(), Some("swarmed"));
}

#[tokio::test]
async fn a_panic_comes_out_as_its_place_and_without_its_text() {
    let engine = engine();
    let broken = soon(engine.tries(Trial::Panics)).await;
    let error = broken.expect_err("it panics");
    let told = format!("{error:?} {error}");
    assert!(!told.contains("text"), "{told}");
    let Broken::Broke { place } = error;
    let line = place.strip_prefix("calls.rs:").expect("the file alone");
    assert!(line.parse::<u32>().is_ok(), "{place}");

    until("the call is over", || engine.open_calls() == 0).await;
    let again = soon(engine.tries(Trial::Panics)).await;
    assert_eq!(again, Err(Broken::Broke { place }));
}

#[tokio::test]
async fn a_panic_after_a_wait_is_found_on_whichever_thread_it_happens() {
    let engine = engine();
    let mut places = BTreeSet::new();
    for _ in 0..50 {
        let broken = soon(engine.runs().call(breaks_in_the_end())).await;
        places.insert(broken.expect_err("it panics").0);
    }
    assert_eq!(Vec::from_iter(places), [format!("calls.rs:{BREAKS}")]);
}

/// The line on which the next one breaks.
const BREAKS: u32 = line!() + 7;

async fn breaks_in_the_end() {
    yield_now().await;
    // As iroh does where it looks for Android's context.
    let quiet = caught(|| panic!("caught by who made it"));
    yield_now().await;
    assert_eq!(quiet, Ok(()), "this is what breaks it");
}

/// Its path begins wherever that was built, such as in somebody's home folder.
#[test]
fn a_panic_of_somebody_elses_names_no_path_either() {
    let broken = caught(|| [1, 2].chunks(usize::from(false)).count());
    let Place(place) = broken.expect_err("chunks of nothing");
    assert!(!place.contains(['/', '\\']), "{place}");

    let theirs = caught(|| (0..3).step_by(usize::from(false)).count());
    let Place(place) = theirs.expect_err("steps of nothing");
    let line = place.strip_prefix("step_by.rs:").expect("the file alone");
    assert!(line.parse::<u32>().is_ok(), "{place}");
}

#[test]
fn a_panic_that_passed_no_hook_has_no_place() {
    let earlier = caught(|| panic!("this one has"));
    assert_ne!(earlier, Err(Place("unknown".into())));
    let raw = caught(|| resume_unwind(Box::new("this one has none")));
    assert_eq!(raw, Err::<(), _>(Place("unknown".into())));
}

#[tokio::test]
async fn a_call_that_is_given_up_ends_in_here_too() {
    let engine = engine();
    let (notes, dropped) = notes();
    let mut call = Box::pin(engine.runs().call(async move {
        let _notes = notes;
        std::future::pending::<()>().await;
    }));
    let mut waits = Box::pin(engine.tries(Trial::Waits));
    tokio::select! {
        biased;
        _ = &mut call => panic!("it waits for ever"),
        _ = &mut waits => panic!("it waits for ever"),
        () = until("both run", || engine.open_calls() == 2) => {}
    }
    assert!(dropped.try_recv().is_err(), "it still runs");
    drop(call);
    drop(waits);
    was_dropped_by_the_runtime(&dropped);
    until("neither runs", || engine.open_calls() == 0).await;
}

/// Kotlin's cleaner has a thread of its own, on which nothing of Tokio's works.
#[test]
fn what_kotlin_lets_go_of_ends_within_the_runtime() {
    let engine = engine();
    let (notes, dropped) = notes();
    let held = Held::new(engine.runs().clone(), Arc::new(notes));
    let cleaner = thread::spawn(move || drop(held));
    cleaner.join().expect("no panic");
    was_dropped_by_the_runtime(&dropped);
}

#[test]
fn what_has_no_answer_says_where_it_broke_and_no_more() {
    let held = Held::new(engine().runs().clone(), Arc::new(()));
    assert_eq!(held.tells(|()| ()), Ok(()));

    let broken = held.tells(|()| panic!("this text must not come out"));
    let error = broken.expect_err("it panics");
    let told = format!("{error:?} {error}");
    assert!(!told.contains("text"), "{told}");
    let place = format!("calls.rs:{}", line!() - 4);
    assert_eq!(error, Broken::Broke { place });
}

/// Kotlin's threads and iroh's all go through the one runtime, however often the app starts it.
#[test]
fn there_is_one_runtime() {
    let (first, second) = (engine(), engine());
    let id = |engine: &crate::Engine| {
        let handle = engine.runs().within(tokio::runtime::Handle::current);
        handle.id()
    };
    assert_eq!(id(&first), id(&second));
}
