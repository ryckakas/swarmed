//! Going over to other relays while phones are connected (#861). It is one task, which lives and ends
//! with the open endpoint and is given each new list.
//!
//! In this order, which a further change begins again with the newest list. Once phones were told, the
//! last step comes before that:
//!
//! 1. **Prove the list.** Nothing else happens until one of its relays has taken this Mac. An address
//!    can be a good one and lead nowhere, as after a typing mistake: told of that list, every phone
//!    would swap one that works for one that does not, and would have to scan a code again.
//! 2. **Put in the relays that are new.**
//! 3. **Tell the phones** ([`Moving::holds`], which `telling.rs` goes by).
//! 4. **Wait a moment** (`Limits::relays_overlap`), for a phone that calls just then by what it knew,
//!    or until there is a newer list.
//! 5. **Take out every relay that is not in the list,** whichever list it came from. A phone that is
//!    connected through one stays: iroh ends no connection for this.
//!
//! **While a list waits to be proven, the endpoint has only the relays of the list that holds,** which
//! is the one phones were told. The wait lasts for as long as the new list leads nowhere. With a relay
//! of an earlier list still there, iroh could keep the host at that one all the while, where no phone
//! looks for it any more. So a newer list cuts the moment of step 4 short, and never step 5. A phone
//! that calls just then by what it knew has less time for it.
//!
//! **How a list is proven.** By the host's own endpoint, if the relay it is at is in the new list.
//! Otherwise by a second one that knows the new list alone (`endpoint.rs`). Both are watched at once.
//! The second one is there only while a change waits to be proven. It tries for a moment, and again
//! after pauses that grow.
//!
//! **Why nothing is put in before that.** iroh chooses the one relay a host is at, its home, by how
//! fast each answers a request for `/ping`, and not by whether it takes this Mac. A web server that
//! answers every path does well there, and so does a relay that is too old for this iroh or turns
//! this Mac away. Whenever the relays change, iroh chooses anew without regard to where it is. So one
//! address that leads nowhere could take the host off a relay that works, and no phone would find it.
//! The host is connected to its home alone: a connection to any other relay goes after 60 seconds in
//! which nothing was sent over it. So a relay that is only in the list does not have phones find the
//! host there. One that takes connections and never answers is dialled again and again for as long as
//! the endpoint is open, also once it has left the list: iroh starts those 60 seconds anew while an
//! attempt lasts. All this was read in the source of iroh 1.7.0. Two things were tried with it: the
//! choice of a relay that takes nobody, and those dials, for five minutes.
//!
//! **What stays open:** a list with a good relay and one that only answers `/ping`. The good one
//! proves the list, and iroh may still choose the other. An endpoint that is opened with such a list
//! has the same. How the way in stands then names that relay (`relay.rs`), and once its address is
//! taken from the list the host is back.

use std::sync::Arc;

use iroh::endpoint::RelayStatus;
use iroh::{Endpoint, RelayMap, RelayUrl, Watcher};
use tokio::sync::watch;
use tokio::time::{sleep, timeout};

use super::endpoint::{self, Ways, copy_of};

/// The endpoint's relays, as they follow the list.
pub(super) struct Moving {
    endpoint: Endpoint,
    ways: Ways,
    /// The list there is now.
    newest: watch::Receiver<RelayMap>,
    /// The list phones find this host by: the last one that was proven, or the one the endpoint was
    /// opened with.
    holds: watch::Sender<RelayMap>,
    /// The relays the endpoint has.
    has: RelayMap,
}

impl Moving {
    /// Follows `newest` with an `endpoint` that was opened with `holds`.
    pub(super) fn new(
        endpoint: Endpoint,
        ways: Ways,
        newest: watch::Receiver<RelayMap>,
        holds: watch::Sender<RelayMap>,
    ) -> Self {
        let has = copy_of(&holds.borrow());
        Self {
            endpoint,
            ways,
            newest,
            holds,
            has,
        }
    }

    /// Goes over to each new list, until none can come any more.
    pub(super) async fn follow(mut self) {
        while self.newest_followed().await {}
    }

    /// Goes over to the newest list, and waits for the next. Says `false` once none can come.
    async fn newest_followed(&mut self) -> bool {
        let list = self.newest.borrow_and_update().clone();
        let there = self.goes_over(&list).await;
        there.is_none() || self.newest.changed().await.is_ok()
    }

    /// Goes over to `list`, or as far as it came before there was a newer one, which is none.
    async fn goes_over(&mut self, list: &RelayMap) -> Option<()> {
        if *self.holds.borrow() != *list {
            tokio::select! {
                biased;
                () = newer(&mut self.newest) => return None,
                () = proven(&self.endpoint, list, &self.ways) => {}
            }
        }
        self.puts_in(list).await;
        self.holds.send_if_modified(|holds| {
            let news = holds != list;
            holds.clone_from(list);
            news
        });
        let gone = self.not_in(list);
        if gone.is_empty() {
            return Some(());
        }
        let there = tokio::select! {
            biased;
            () = newer(&mut self.newest) => None,
            () = sleep(self.ways.limits.relays_overlap) => Some(()),
        };
        // Also before a newer list, which may wait to be proven for ever.
        for relay in gone {
            self.endpoint.remove_relay(&relay).await;
            self.has.remove(&relay);
        }
        there
    }

    async fn puts_in(&self, list: &RelayMap) {
        let mut new: Vec<_> = list.relays();
        new.retain(|relay| !self.has.contains(&relay.url));
        for relay in new {
            let url = relay.url.clone();
            self.has.insert(url.clone(), Arc::clone(&relay));
            self.endpoint.insert_relay(url, relay).await;
        }
    }

    /// The relays the endpoint has that are not in `list`.
    fn not_in(&self, list: &RelayMap) -> Vec<RelayUrl> {
        let mut has: Vec<_> = self.has.urls();
        has.retain(|relay| !list.contains(relay));
        has
    }
}

/// Waits until there is a newer list. Where none can come any more, the endpoint is about to close.
async fn newer(newest: &mut watch::Receiver<RelayMap>) {
    if newest.changed().await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// Waits until one of the relays in `list` has taken this Mac.
async fn proven(endpoint: &Endpoint, list: &RelayMap, ways: &Ways) {
    tokio::select! {
        // First, so that no second endpoint is opened where this says it already.
        biased;
        () = is_at_one_of(endpoint, list) => {}
        () = another_is(list, ways) => {}
    }
}

/// Waits until `endpoint` is connected to a relay in `list`.
async fn is_at_one_of(endpoint: &Endpoint, list: &RelayMap) {
    let mut status = endpoint.home_relay_status();
    let there = |relay: &RelayStatus| relay.is_connected() && list.contains(relay.url());
    while !status.get().iter().any(there) {
        if status.updated().await.is_err() {
            // The endpoint is gone, and this soon after it.
            std::future::pending::<()>().await;
        }
    }
}

/// Tries with one endpoint after the other until one is connected to a relay in `list`.
async fn another_is(list: &RelayMap, ways: &Ways) {
    let mut pause = ways.limits.pause;
    while !one_is(list, ways).await {
        sleep(pause).await;
        pause = ways.limits.longest_pause.min(pause * 2);
    }
}

/// Whether a relay in `list` takes an endpoint opened for this alone, which is gone afterwards.
async fn one_is(list: &RelayMap, ways: &Ways) -> bool {
    let Ok(proves) = endpoint::open_to_prove(list, ways).await else {
        return false;
    };
    let taken = timeout(ways.limits.proving, proves.online()).await;
    // iroh waits here for its own tasks to end, with no limit of its own. A list that was proven is
    // not held up by that, nor the next try. An endpoint that is given up can leave an idle task
    // behind in Swarmed, and nothing at a relay.
    timeout(ways.limits.closing, proves.close()).await.ok();
    taken.is_ok()
}
