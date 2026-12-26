//! The places for requests, and the room for their bodies.
//!
//! - **Only what costs something takes a place:** a command, once its head was read and before its
//!   body is, and the look for a file or a document. The listing, the events, asking after a press
//!   and what is refused by its head take none: they hold a stream and little else, and a connection
//!   has only so many of those. By them the phone finds out whether its link is good, and what
//!   became of what it pressed, so they must not wait behind its own commands: it would give up a
//!   link that is good.
//! - **Who waits for a place waits only for a while,** and is then refused, with nothing done.
//! - **A command that never ends keeps its place.** With all of a phone's places held by such, it
//!   can still listen, look at its link and ask after its presses, but has nothing more done until
//!   one of them ends.
//! - **Two things can still hold up those that take no place,** for as long as somebody waits here:
//!   so many calls that wait for a place that no stream is left, and four large bodies that wait
//!   for room, which fill what may be on its way on one connection.
//! - **Each is taken of the phone's own share first, and then of what all phones have.** So one
//!   phone that asks for a lot waits for itself, and holds up the others only as far as its share
//!   goes.
//! - **A share is the phone's, not the connection's.** A command goes on when the connection it
//!   came by ends. Its place and its body's room go with the command, so that a phone cannot get
//!   more done at once by calling again and again.
//! - **A body's room is taken by the length its head names,** before any of it is read.
//! - **A small body needs none** (`RequestLimits::small_body`). tokio's semaphores are fair: who
//!   waits takes all that is free, and whoever comes later waits behind it, however little it
//!   needs. A press would so wait behind large bodies, also behind another phone's. There are only
//!   as many small ones as there are places.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::limits::RequestLimits;

/// What all phones have together, and each has.
pub(in crate::phone) struct Room {
    limits: RequestLimits,
    in_all: Share,
    /// By the device's id: every phone that is in, or has something running still.
    phones: Mutex<HashMap<i64, Share>>,
}

/// Places for requests, and room for bodies in bytes.
#[derive(Clone)]
struct Share {
    requests: Arc<Semaphore>,
    bodies: Arc<Semaphore>,
}

impl Share {
    fn new(requests: usize, bodies: usize) -> Self {
        Self {
            requests: Arc::new(Semaphore::new(requests)),
            bodies: Arc::new(Semaphore::new(bodies)),
        }
    }

    /// Whether anybody but the list it is on has it: a connection, or a permit of it.
    fn is_used(&self) -> bool {
        Arc::strong_count(&self.requests) > 1 || Arc::strong_count(&self.bodies) > 1
    }
}

/// What one connection takes its places and its room from.
pub(super) struct Rooms {
    of_connection: Arc<Semaphore>,
    of_phone: Share,
    in_all: Share,
    /// The longest body that needs no room.
    small: usize,
}

/// A request's place, given back once everybody who holds it has let go.
pub(super) type Place = Arc<[OwnedSemaphorePermit; 3]>;

/// The room for one body, given back in the same way.
pub(super) type BodyRoom = Arc<[OwnedSemaphorePermit; 2]>;

impl Room {
    pub(in crate::phone) fn new(limits: &RequestLimits) -> Self {
        Self {
            limits: *limits,
            in_all: Share::new(limits.in_all, limits.bodies_in_all),
            phones: Mutex::default(),
        }
    }

    /// What a new connection of `device` takes its places and its room from.
    pub(super) fn of(&self, device: i64) -> Rooms {
        let mut phones = self.phones.lock().unwrap_or_else(PoisonError::into_inner);
        phones.retain(|_, share| share.is_used());
        let own = || Share::new(self.limits.of_phone, self.limits.bodies_of_phone);
        Rooms {
            of_connection: Arc::new(Semaphore::new(self.limits.of_connection)),
            of_phone: phones.entry(device).or_insert_with(own).clone(),
            in_all: self.in_all.clone(),
            small: self.limits.small_body,
        }
    }
}

impl Rooms {
    /// Waits for a place for one request.
    pub(super) async fn place(&self) -> Option<Place> {
        let of_connection = taken(&self.of_connection, 1).await?;
        let of_phone = taken(&self.of_phone.requests, 1).await?;
        let in_all = taken(&self.in_all.requests, 1).await?;
        Some(Arc::new([of_connection, of_phone, in_all]))
    }

    /// Waits for room for a body of `length` bytes.
    pub(super) async fn for_body(&self, length: usize) -> Option<BodyRoom> {
        // None at all is given at once, whoever waits.
        let length = if length <= self.small { 0 } else { length };
        let length = u32::try_from(length).ok()?;
        let of_phone = taken(&self.of_phone.bodies, length).await?;
        let in_all = taken(&self.in_all.bodies, length).await?;
        Some(Arc::new([of_phone, in_all]))
    }
}

/// Waits for `count` of what `share` has. None is never the answer, since nobody closes one.
async fn taken(share: &Arc<Semaphore>, count: u32) -> Option<OwnedSemaphorePermit> {
    Arc::clone(share).acquire_many_owned(count).await.ok()
}

#[cfg(test)]
mod tests {
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use super::*;

    /// What `wanted` gives without waiting.
    fn now<T>(wanted: impl Future<Output = Option<T>>) -> Option<T> {
        match pin!(wanted).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(given) => given,
            Poll::Pending => None,
        }
    }

    fn room() -> Room {
        Room::new(&RequestLimits {
            of_connection: 2,
            of_phone: 3,
            in_all: 4,
            bodies_of_phone: 10,
            bodies_in_all: 15,
            small_body: 0,
            ..RequestLimits::default()
        })
    }

    #[test]
    fn a_connection_a_phone_and_all_phones_each_have_their_places() {
        let room = room();
        let (first, second) = (room.of(1), room.of(1));
        let one = now(first.place()).expect("the first");
        let _two = now(first.place()).expect("the second");
        assert!(now(first.place()).is_none(), "the connection has two");
        let _three = now(second.place()).expect("the phone's third");
        assert!(now(second.place()).is_none(), "the phone has three");

        let other = room.of(2);
        let _four = now(other.place()).expect("another phone's");
        assert!(now(other.place()).is_none(), "all have four");
        drop(one);
        assert!(now(other.place()).is_some());
    }

    #[test]
    fn a_body_takes_room_of_its_phone_and_of_all() {
        let room = room();
        let (first, second) = (room.of(1), room.of(2));
        let large = now(first.for_body(8)).expect("fits");
        assert!(now(first.for_body(3)).is_none(), "the phone has ten");
        let _other = now(second.for_body(7)).expect("another phone's");
        assert!(now(first.for_body(1)).is_none(), "all have fifteen");
        // Whoever still holds it, such as the command that works on it, keeps it.
        let held = Arc::clone(&large);
        drop(large);
        assert!(now(first.for_body(1)).is_none());
        drop(held);
        assert!(now(first.for_body(8)).is_some());
    }

    #[test]
    fn a_small_body_is_let_past_large_ones_that_wait() {
        let room = Room::new(&RequestLimits {
            small_body: 2,
            ..room().limits
        });
        let (first, second, third) = (room.of(1), room.of(2), room.of(3));
        let _large = now(first.for_body(8)).expect("fits");
        let mut of_phone = pin!(first.for_body(8));
        let mut in_all = pin!(second.for_body(8));
        let mut context = Context::from_waker(Waker::noop());
        assert!(of_phone.as_mut().poll(&mut context).is_pending());
        assert!(in_all.as_mut().poll(&mut context).is_pending());
        assert!(now(third.for_body(3)).is_none(), "it waits behind them");
        for rooms in [&first, &second, &third] {
            assert!(now(rooms.for_body(2)).is_some());
        }
    }

    #[test]
    fn what_still_runs_counts_after_its_connection_has_ended() {
        let room = room();
        let first = room.of(1);
        let runs = [now(first.place()), now(first.place())];
        assert!(runs.iter().all(Option::is_some));
        drop(first);
        let _other = room.of(2);
        let again = room.of(1);
        let _third = now(again.place()).expect("one is left");
        assert!(now(again.place()).is_none());
        drop(runs);
        assert!(now(again.place()).is_some());
    }

    #[test]
    fn a_phone_that_is_gone_is_not_kept() {
        let room = room();
        for device in 0..10 {
            drop(room.of(device));
        }
        assert_eq!(room.phones.lock().expect("not poisoned").len(), 1);
    }
}
