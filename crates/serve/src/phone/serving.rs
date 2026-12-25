//! The endpoint while it is open: one task that takes every call, looks after the phones that are
//! in, and closes everything at the end.
//!
//! - **The task never waits for one caller.** Each is met in a task of its own (`meeting.rs`), and
//!   so is each check, which asks the store: a call that waits to be taken costs memory, and could
//!   then wait for a store that is busy.
//! - **A connection begins at a relay.** A phone knows the host by its ID and its relays, so that
//!   is where it calls. A call straight to the port is dropped without an answer: whoever finds
//!   the port learns nothing from calling it. Direct paths open later, inside the connection.
//! - **A check looks up every phone that is in**, at once when the paired devices change here, and
//!   every `Limits::check_every` for a revoke by another Swarmed on the data. A phone that is no
//!   longer paired is closed with "not paired", and with "try again" when that cannot be told, as
//!   while the host key the endpoint is open with is not in its file.
//! - **At the end a last check comes first.** Revoking the only phone closes the endpoint too, and
//!   that phone has to hear that it is not paired, rather than that the host goes and may be back.

use std::sync::{Arc, Weak};

use iroh::Endpoint;
use iroh::endpoint::{Connection, Incoming, IncomingAddr};
use swarmed_core::agent::AgentEvent;
use swarmed_core::{Core, DEVICES_CHANGED, PhoneConnection, PhoneHostKey, SessionEvent};
use swarmed_protocol::{CloseCode, Welcome};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{oneshot, watch};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{Interval, MissedTickBehavior, timeout};

use super::endpoint::Limits;
use super::phones::{Phone, Phones, close};
use super::places::Places;
use super::{Wanted, Ways, endpoint, meeting, relay};
use crate::Assets;

/// What every caller is met with.
pub(super) struct Host {
    pub(super) core: Weak<Core>,
    /// The key callers know it by, and phones have to be paired under.
    pub(super) key: PhoneHostKey,
    pub(super) welcome: Welcome,
    pub(super) places: Places,
    pub(super) phones: Phones,
    pub(super) limits: Limits,
}

/// The open endpoint, as the loop in `mod.rs` holds it.
pub(super) struct Serving {
    wanted: Wanted,
    stands: watch::Receiver<PhoneConnection>,
    /// Dropped, it tells the task to close everything: also when the loop itself is dropped.
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl Serving {
    /// Opens the endpoint, or says why it cannot, in words for the user.
    pub(super) async fn start(
        wanted: Wanted,
        core: &Weak<Core>,
        assets: &Arc<dyn Assets>,
        ways: &Ways,
    ) -> Result<Self, String> {
        let events = core.upgrade().ok_or("Swarmed is quitting")?.subscribe();
        let endpoint = endpoint::open(&wanted, ways).await?;
        let host = Arc::new(Host {
            core: Weak::clone(core),
            key: wanted.key.clone(),
            welcome: Welcome::new(env!("CARGO_PKG_VERSION"), assets.fingerprint()),
            places: Places::new(&ways.limits),
            phones: Phones::new(&ways.limits),
            limits: ways.limits,
        });
        let mut checks = tokio::time::interval(ways.limits.check_every);
        checks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let (says, stands) = watch::channel(PhoneConnection::Connecting);
        let mut at_work = JoinSet::new();
        at_work.spawn(relay::follow(endpoint.home_relay_status(), says));
        let open = Open {
            endpoint,
            host,
            events,
            checks,
            at_work,
        };
        let (stop, stopped) = oneshot::channel();
        Ok(Self {
            wanted,
            stands,
            stop,
            task: tokio::spawn(open.run(stopped)),
        })
    }

    /// Whether it is open, with just this.
    pub(super) fn with(&self, wanted: &Wanted) -> bool {
        self.wanted == *wanted && !self.task.is_finished()
    }

    /// How the way to the relay stands.
    pub(super) fn stands(&self) -> PhoneConnection {
        self.stands.borrow().clone()
    }

    /// Waits until that has changed.
    pub(super) async fn stands_anew(&mut self) {
        if self.stands.changed().await.is_err() {
            // The task has ended, which the next look finds.
            std::future::pending::<()>().await;
        }
    }

    /// Closes it, and waits until its port is free again.
    pub(super) async fn stop(self) {
        drop(self.stop);
        let _ended = self.task.await;
    }
}

/// The open endpoint, as its task has it.
struct Open {
    endpoint: Endpoint,
    host: Arc<Host>,
    events: Receiver<SessionEvent>,
    checks: Interval,
    /// The callers being met, the phones that are in, the checks, and the watch on the relay.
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
            Next::Check => drop(self.at_work.spawn(check(Arc::clone(&self.host)))),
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
            _ = self.checks.tick() => Some(Next::Check),
            Some(_) = self.at_work.join_next() => Some(Next::Nothing),
            call = self.endpoint.accept() => call.map(|incoming| Next::Take(Box::new(incoming))),
        }
    }

    /// Has a caller met, if it comes through a relay and there is a place for it.
    fn take(&mut self, incoming: Incoming) {
        let IncomingAddr::Relay { endpoint_id, .. } = incoming.remote_addr() else {
            // Not refused, which would be an answer. It would also end the call of a phone that
            // calls by every way it knows at once, before the relay has brought it.
            incoming.ignore();
            return;
        };
        let Some(place) = self.host.places.take(&endpoint_id) else {
            incoming.refuse();
            return;
        };
        if let Ok(accepting) = incoming.accept() {
            let host = Arc::clone(&self.host);
            self.at_work.spawn(meeting::meet(host, accepting, place));
        }
    }

    /// Tells every phone why, and gives the port back.
    async fn close(mut self) {
        check(Arc::clone(&self.host)).await;
        self.host.phones.end_all(CloseCode::Going);
        self.at_work.shutdown().await;
        let _told = timeout(self.host.limits.closing, self.endpoint.close()).await;
    }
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

fn devices_changed(event: &AgentEvent) -> bool {
    matches!(event, AgentEvent::ConfigChanged { kind } if kind == DEVICES_CHANGED)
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
    for (connection, code) in ending {
        close(&connection, code);
    }
}

/// The connections among `phones` that are to end, and with what.
fn ending(core: &Core, under: &PhoneHostKey, phones: Vec<Phone>) -> Vec<(Connection, CloseCode)> {
    let ends = phones.into_iter().filter_map(|phone| {
        let why = match core.phone_app(under, &phone.key) {
            Ok(Some(device)) if device.id == phone.device => return None,
            Ok(None) => CloseCode::NotPaired,
            // Paired anew since, as another device, or it cannot be told.
            Ok(Some(_)) | Err(_) => CloseCode::TryAgain,
        };
        Some((phone.connection, why))
    });
    ends.collect()
}
