//! The endpoint while it is open: one task that takes every call, looks after the phones that are
//! in, and closes everything at the end.
//!
//! - **The task never waits for one caller.** Each is met in a task of its own (`meeting.rs`), and
//!   the checks, which ask the store, have one too: a call that waits to be taken costs memory, and
//!   could then wait for a store that is busy.
//! - **A connection begins at a relay.** A phone knows the host by its ID and its relays, so that
//!   is where it calls. A call straight to the port is dropped without an answer. The port is not
//!   silent for all that, since iroh answers some other packets by itself: whoever finds it can
//!   learn that some program speaks QUIC there, and no more. Direct paths open later, inside the
//!   connection.
//! - **A check looks up every phone that is in**, at once when the paired devices change here, and
//!   every `Limits::check_every` for a revoke by another Swarmed on the data. A phone that was
//!   revoked is closed with "not paired", and with "try again" when that cannot be told, as while
//!   the host key the endpoint is open with is not in its file. A check also keeps the places of
//!   the phones that are paired now.
//! - **A check passes over a phone that is taking itself off the list** (`phones.rs`), looked at again
//!   right before it would close it. Its going sets off a check itself, and one that ran already may
//!   hold an older list. What such a phone hears is said by the request that it made
//!   (`requests/leave.rs`).
//! - **One check at a time** ([`one_at_a_time`]). Of two side by side, the one that read the store
//!   first could be the last to act on it, and a phone paired in between would have no places until
//!   the next one.
//! - **Other relays change nothing for who is connected.** The endpoint stays open and goes over to
//!   them (`moving.rs`).
//! - **At the end a last check comes first.** Revoking the only phone closes the endpoint too, and
//!   that phone has to hear that it is not paired, rather than that the host goes and may be back.
//!   Then every connection is closed before what is at work on it is ended, so that no phone takes
//!   a request that is given up for one that failed. A phone that took itself off the list as the
//!   last one is why the endpoint closes, so before all that it gets its answer.
//! - **A Swarmed that quits waits for no store.** The core gives it a second in all, and a phone that
//!   hears nothing takes half a minute to notice. So from then on what reads or writes the store has
//!   `Limits::leaving` ([`Host::unless_leaving`]), and the phones are told whatever came of it. One
//!   that was revoked at just that moment may so hear that the host goes. It tries again, and hears
//!   there that it is not paired.
//! - **Whoever is still in hears that the host goes,** also when the phone app was turned off, or the
//!   host key is another one now. A phone tries again at once then, for a Swarmed that takes over.
//!   Where none does, that is one try more, and no harm.
//! - **A phone that is connected directly can miss why it was closed** while the relay it began at no
//!   longer runs. iroh says it over one way of the connection alone, and that may be the one through
//!   the relay. The phone then notices that the host is gone after half a minute.

use std::collections::HashSet;
use std::sync::{Arc, Weak};
use std::time::Duration;

use iroh::endpoint::{Incoming, IncomingAddr};
use iroh::{Endpoint, RelayMap};
use swarmed_core::{Core, KEY_BYTES, PhoneConnection, PhoneHostKey, SessionEvent};
use swarmed_protocol::{CloseCode, Welcome};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{Notify, oneshot, watch};
use tokio::task::{AbortHandle, JoinHandle, JoinSet};
use tokio::time::{MissedTickBehavior, sleep, timeout};

use super::endpoint::Limits;
use super::meeting::Call;
use super::moving::Moving;
use super::pairing::Waiting;
use super::phones::{Phone, Phones, close};
use super::places::Places;
use super::requests::{RequestLimits, Room};
use super::way::Noted;
use super::{Wanted, Ways, endpoint, meeting, relay};
use crate::desk::Desk;
use crate::events::devices_changed;
use crate::push::PushService;

/// What every caller is met with.
pub(super) struct Host {
    /// Told when something came in that asks for a check before the next one is due.
    pub(super) check_wanted: Arc<Notify>,
    pub(super) core: Weak<Core>,
    /// What a phone that is in is served from, as browsers are.
    pub(super) desk: Arc<Desk>,
    /// The key callers know it by, and phones have to be paired under.
    pub(super) key: PhoneHostKey,
    pub(super) welcome: Welcome,
    pub(super) places: Places,
    pub(super) phones: Arc<Phones>,
    pub(super) waiting: Waiting,
    /// What phones may ask for at once.
    pub(super) room: Room,
    pub(super) noted: Noted,
    /// The relays phones find this host at, for them to be told.
    pub(super) holds: watch::Receiver<RelayMap>,
    pub(super) limits: Limits,
    pub(super) requests: RequestLimits,
    /// What sends the sample of a notice that a phone asks for.
    pub(super) pushes: PushService,
}

/// The open endpoint, as the loop in `mod.rs` holds it.
pub(crate) struct Serving {
    /// The key it is open with.
    key: PhoneHostKey,
    /// The list it is to go by.
    newest: watch::Sender<RelayMap>,
    /// The last list that was proven, or the one it was opened with.
    holds: watch::Receiver<RelayMap>,
    stands: watch::Receiver<PhoneConnection>,
    /// Dropped, it tells the task to close everything: also when the loop itself is dropped.
    stop: Option<oneshot::Sender<()>>,
    task: JoinHandle<()>,
}

impl Serving {
    /// Opens the endpoint, or says why it cannot, in words for the user.
    pub(crate) async fn start(
        wanted: Wanted,
        desk: &Arc<Desk>,
        ways: &Ways,
    ) -> Result<Self, String> {
        let core = desk.core();
        let there = core.upgrade().ok_or("Swarmed is quitting")?;
        let events = there.subscribe();
        let relays = endpoint::relay_map(&wanted.relays, ways)?;
        // Before the first call, so that no paired phone is ever taken for a stranger.
        let keys = keys(there, wanted.key.clone()).await?;
        let endpoint = endpoint::open(&wanted.key, &relays, ways).await?;
        let (newest, follows) = watch::channel(relays.clone());
        let (proven, holds) = watch::channel(relays);
        let host = Arc::new(Host {
            check_wanted: Arc::new(Notify::new()),
            core: Weak::clone(core),
            desk: Arc::clone(desk),
            key: wanted.key.clone(),
            welcome: Welcome::new(
                env!("CARGO_PKG_VERSION"),
                desk.files().fingerprint().map(str::to_owned),
            ),
            places: Places::new(&ways.limits, &keys),
            phones: Arc::new(Phones::new(&ways.limits)),
            waiting: Waiting::default(),
            room: Room::new(&ways.requests),
            requests: ways.requests,
            noted: Noted::default(),
            holds: holds.clone(),
            limits: ways.limits,
            pushes: ways.pushes.clone(),
        });
        let (says, stands) = watch::channel(PhoneConnection::Connecting);
        let mut at_work = JoinSet::new();
        at_work.spawn(relay::follow(endpoint.home_relay_status(), says));
        let moving = Moving::new(endpoint.clone(), ways.clone(), follows, proven);
        let checked = Arc::clone(&host);
        let by_themselves = [
            at_work.spawn(moving.follow()),
            at_work.spawn(one_at_a_time(
                ways.limits.check_every,
                Arc::clone(&host.check_wanted),
                move || check(Arc::clone(&checked)),
            )),
        ];
        let open = Open {
            endpoint,
            host,
            events,
            by_themselves,
            at_work,
        };
        let (stop, stopped) = oneshot::channel();
        Ok(Self {
            key: wanted.key,
            newest,
            holds,
            stands,
            stop: Some(stop),
            task: tokio::spawn(open.run(stopped)),
        })
    }

    /// Whether it is open, and callers know it by this key.
    pub(super) fn is_open_with(&self, key: &PhoneHostKey) -> bool {
        self.key == *key && !self.task.is_finished()
    }

    /// Has it go over to `relays`, unless it goes by them already.
    pub(crate) fn goes_by(&self, relays: RelayMap) {
        self.newest.send_if_modified(|newest| {
            let news = *newest != relays;
            *newest = relays;
            news
        });
    }

    /// How the way to the relay stands.
    pub(crate) fn stands(&self) -> PhoneConnection {
        self.stands.borrow().clone()
    }

    /// How it stands for whoever has a code that names the newest list: a relay of an earlier one
    /// takes them nowhere, whether it answers or not.
    pub(super) fn stands_for_a_code(&self) -> PhoneConnection {
        let newest = self.newest.borrow();
        let stands = self.stands();
        let is_of_another = match &stands {
            PhoneConnection::Relay { relay } => {
                !relay.parse().is_ok_and(|relay| newest.contains(&relay))
            }
            _ => *newest != *self.holds.borrow(),
        };
        if is_of_another {
            PhoneConnection::Connecting
        } else {
            stands
        }
    }

    /// Waits until that has changed.
    pub(super) async fn stands_anew(&mut self) {
        if self.stands.changed().await.is_err() {
            // The task has ended, which the next look finds.
            std::future::pending::<()>().await;
        }
    }

    /// Closes it, and waits until its port is free again. Given up halfway, it goes on closing, and
    /// can be waited for again.
    pub(crate) async fn stop(&mut self) {
        drop(self.stop.take());
        if !self.task.is_finished() {
            let _ended = (&mut self.task).await;
        }
    }
}

/// The open endpoint, as its task has it.
struct Open {
    endpoint: Endpoint,
    host: Arc<Host>,
    events: Receiver<SessionEvent>,
    /// What goes over to other relays, and the checks.
    by_themselves: [AbortHandle; 2],
    /// The callers being met, the phones that are in, those two, and the watch on the relay.
    at_work: JoinSet<()>,
}

/// What the task has to do next.
enum Next {
    Check,
    Take(Box<Incoming>),
    Nothing,
}

impl Open {
    async fn run(mut self, mut stopped: oneshot::Receiver<()>) {
        while let Some(next) = self.next(&mut stopped).await {
            self.go_on(next);
        }
        self.close().await;
    }

    fn go_on(&mut self, next: Next) {
        match next {
            Next::Check => self.host.check_wanted.notify_one(),
            Next::Take(incoming) => self.take(*incoming),
            Next::Nothing => {}
        }
    }

    /// Waits for what comes next, or none once it is to close.
    ///
    /// Calls come last: however many there are, the host still hears that it is to close, or that
    /// a phone was revoked.
    async fn next(&mut self, stopped: &mut oneshot::Receiver<()>) -> Option<Next> {
        tokio::select! {
            biased;
            _ = stopped => None,
            event = self.events.recv() => after(&event),
            Some(_) = self.at_work.join_next() => Some(Next::Nothing),
            call = self.endpoint.accept() => call.map(|incoming| Next::Take(Box::new(incoming))),
        }
    }

    /// Has a caller met, if it comes through a relay and there is a place for it.
    fn take(&mut self, incoming: Incoming) {
        let IncomingAddr::Relay {
            endpoint_id: named, ..
        } = incoming.remote_addr()
        else {
            // Not refused, which would be an answer. It would also end the call of a phone that
            // calls by every way it knows at once, before the relay has brought it.
            incoming.ignore();
            return;
        };
        let Some(place) = self.host.places.take(&named) else {
            incoming.refuse();
            return;
        };
        let call = Call {
            incoming,
            named,
            place,
        };
        self.at_work
            .spawn(meeting::meet(Arc::clone(&self.host), call));
    }

    /// Tells every phone why, and gives the port back.
    async fn close(mut self) {
        // Phones hear of no other relay any more. And what a check that still runs has read is older
        // than what the last one will.
        for task in &self.by_themselves {
            task.abort();
        }
        let last_words = async {
            self.host.phones.none_leaves().await;
            check(Arc::clone(&self.host)).await;
        };
        self.host.unless_leaving(last_words).await;
        self.host.phones.end_all(CloseCode::Going);
        self.host.waiting.end(CloseCode::Going);
        self.at_work.shutdown().await;
        // One that came in meanwhile.
        self.host.phones.end_all(CloseCode::Going);
        let told = timeout(self.host.limits.closing, self.endpoint.close());
        // Beside it: what waits for the store would keep the words above from going out.
        let _told = tokio::join!(told, self.host.unless_leaving(self.host.notes_the_end()));
    }
}

impl Host {
    /// Does `work`, which waits for the store. Once Swarmed quits it is waited for no longer than a
    /// moment: what it does then goes on without anybody.
    async fn unless_leaving(&self, work: impl Future<Output = ()>) {
        let leaving = self.core.upgrade().map(|core| core.phones_leaving());
        let given_up = async {
            match leaving {
                Some(leaving) => leaving.await,
                // Without a core nothing is read or written.
                None => std::future::pending().await,
            }
            sleep(self.limits.leaving).await;
        };
        tokio::select! {
            () = work => {}
            () = given_up => {}
        }
    }
}

/// The keys of the phones paired now, or why they cannot be read, for the user.
async fn keys(core: Arc<Core>, under: PhoneHostKey) -> Result<HashSet<[u8; KEY_BYTES]>, String> {
    let read = tokio::task::spawn_blocking(move || core.phone_app_keys(&under));
    let read = read
        .await
        .map_err(|_| "the paired phones cannot be told".to_string())?;
    read.map_err(|error| error.to_string())
}

/// What an event of the core's asks for, or none once the core has gone.
fn after(event: &Result<SessionEvent, RecvError>) -> Option<Next> {
    let check = match event {
        Ok(event) => devices_changed(&event.event),
        // What was missed may have been a revoke.
        Err(RecvError::Lagged(_)) => true,
        Err(RecvError::Closed) => return None,
    };
    Some(if check { Next::Check } else { Next::Nothing })
}

/// Runs `check` at once, `every` so often, and whenever one is `wanted`, but never two side by side.
/// However often one was asked for while another ran, one more comes after it.
async fn one_at_a_time<F: Future<Output = ()>>(
    every: Duration,
    wanted: Arc<Notify>,
    check: impl Fn() -> F,
) {
    let mut due = tokio::time::interval(every);
    due.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = due.tick() => {}
            () = wanted.notified() => {}
        }
        check().await;
    }
}

/// Looks up every phone that is in, and ends the connection of each that may no longer be. Also
/// keeps the places of the phones that are paired now.
async fn check(host: Arc<Host>) {
    let Some(core) = host.core.upgrade() else {
        return;
    };
    let phones = host.phones.all();
    let under = host.key.clone();
    let looked = tokio::task::spawn_blocking(move || {
        let ending = ending(&core, &under, phones);
        (core.phone_app_keys(&under), ending)
    });
    let Ok((keys, ending)) = looked.await else {
        host.phones.end_all(CloseCode::TryAgain);
        return;
    };
    // Those that cannot be read leave the places as they were.
    if let Ok(keys) = keys {
        host.places.keep_for(&keys);
    }
    for (phone, code) in ending {
        if !host.phones.is_leaving(&phone.key) {
            close(&phone.connection, code);
        }
    }
}

/// Those among the connections `phones` that are to end, and with what.
fn ending(core: &Core, under: &PhoneHostKey, phones: Vec<Phone>) -> Vec<(Phone, CloseCode)> {
    let ends = phones.into_iter().filter_map(|phone| {
        let why = match meeting::device(core, under, &phone.key) {
            Ok(device) if device == phone.device => return None,
            // Paired anew since, as another device.
            Ok(_) => CloseCode::TryAgain,
            Err(why) => why,
        };
        Some((phone, why))
    });
    ends.collect()
}

#[cfg(test)]
mod tests {
    use tokio::sync::Semaphore;
    use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

    use super::*;

    /// A check that says when it starts, and ends once it is let.
    async fn slow(starts: UnboundedSender<()>, ends: Arc<Semaphore>) {
        starts.send(()).expect("is heard");
        ends.acquire().await.expect("is let").forget();
    }

    /// Waits for the check that is to start now.
    async fn starts(started: &mut UnboundedReceiver<()>, what: &str) {
        let start = timeout(Duration::from_secs(20), started.recv()).await;
        assert_eq!(start.ok().flatten(), Some(()), "none started {what}");
    }

    /// Sees that no other check starts. The test has one thread, which runs whatever is ready each
    /// time this gives way, so one that was going to start has by then.
    async fn none_starts(started: &mut UnboundedReceiver<()>, what: &str) {
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
        assert!(started.try_recv().is_err(), "one started {what}");
    }

    #[tokio::test]
    async fn checks_never_run_side_by_side_and_what_came_in_meanwhile_gets_one_more() {
        let wanted = Arc::new(Notify::new());
        let ends = Arc::new(Semaphore::new(0));
        let (starting, mut started) = unbounded_channel();
        let let_go = Arc::clone(&ends);
        let check = move || slow(starting.clone(), Arc::clone(&let_go));
        // None is due again while the test runs.
        let hour = Duration::from_secs(3600);
        let mut checks = JoinSet::new();
        checks.spawn(one_at_a_time(hour, Arc::clone(&wanted), check));
        starts(&mut started, "at once").await;

        wanted.notify_one();
        none_starts(&mut started, "beside the first").await;
        wanted.notify_one();
        none_starts(&mut started, "beside the first").await;
        ends.add_permits(1);
        starts(&mut started, "for both").await;
        ends.add_permits(1);
        none_starts(&mut started, "for nothing").await;
        wanted.notify_one();
        starts(&mut started, "for one more").await;
    }
}
