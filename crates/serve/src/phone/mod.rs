//! The way in for the phone app (#857): one iroh endpoint, which a paired phone reaches from any
//! network, through a relay or directly. What it is for, whether it is open and who gets in is
//! the core's to say (`swarmed-core`'s `phone_app.rs`); this opens it, meets who calls, and
//! answers the phones that got in.
//!
//! - **Beside the server for browsers, never in its way.** `follow_remote` runs both loops, with
//!   the same looks ([`next_look`]) and each with a problem of its own: a port another program
//!   holds stops no phone, and an endpoint that cannot open no browser.
//! - **Opened only on a clear yes.** At each look the core is asked ([`look`]). A yes opens the
//!   endpoint, a no closes it, and settings that cannot be read are a no. Where the store or the
//!   host key cannot be read, one that is open stays, since a store that is busy for a moment is
//!   no reason to cut phones off, and one that is closed stays closed. Only another host key closes
//!   it and opens it again.
//! - **Other relays cut nobody off** (`moving.rs`, #861). The open endpoint goes over to them once one
//!   has taken this Mac, and tells the phones that are in (`telling.rs`). A list of which nothing can
//!   be used is no list to go over to: an endpoint that is open stays where it is, and one that is
//!   not stays closed and says why, since the default relays do not stand in for the user's.
//! - **A new list ends the pairing that is open** ([`followed`]), since its code names the old one. So
//!   the list is looked at each time, also while nothing is open: compared only at the next opening,
//!   it would end a pairing whose code names the new one already. Every Swarmed on the data looks, and
//!   only the one that keeps house ends it.
//! - **Opened in one place** (`endpoint.rs`), which turns off what iroh does by itself and
//!   Swarmed never asked for. What a test needs otherwise is in [`Ways`], which nothing outside
//!   this crate can name.
//! - **A connection begins at a relay** (`serving.rs`), and a call straight to the port is dropped.
//!   Direct paths open later, inside a connection that began there.
//! - **A stranger's call is refused** before it is a connection (`door.rs`): it learns nothing of
//!   this Mac and costs it no handshake. Only a paired phone's is taken, that of one the user
//!   revoked, which has to hear it, and that of whoever pairs.
//! - **A phone pairs in two calls** (`pairing.rs`): with the key its code holds, and then with its
//!   own. Neither gets in by them, and the endpoint is open for them also where no phone is paired:
//!   while a code waits, and for two minutes after its end, so that the phone hears how it ended.
//!   Those minutes let nobody else in, and with either switch off it closes at once all the same.
//! - **The host speaks first** (`meeting.rs`), once the whole handshake is through and the caller
//!   has proven its key: welcome, "not paired", or "try again" when that cannot be told.
//!   `swarmed-protocol` has the words. A connection's early data is never looked at: it can be
//!   replayed, and comes before the key is proven.
//! - **A caller gets little until it is in** (`places.rs`, `endpoint.rs`): a few places for all
//!   together, each for a few seconds, no stream, no datagram and a window of
//!   [`endpoint::WINDOW`] bytes. Paired phones have places of their own, so nobody can keep them
//!   out.
//! - **A phone that is in asks for what a paired browser may ask for too** (`requests/`), and is
//!   answered from the same desk (`desk.rs`): the UI's files, agents' documents, commands and
//!   events. Nothing of terminals or of the tasks' browsers and emulators is among it, whatever
//!   `remote_shell` says. Each request has a stream of its own, and who asks is looked up for each.
//! - **A revoked phone is cut off** (`phones.rs`, `serving.rs`): every phone that is in is looked
//!   up again as soon as the paired devices change here, and at every check for a revoke by
//!   another Swarmed on the data. One that cannot be looked up is cut off too, with "try again".
//! - **A phone may take itself off the list,** and no other one (`requests/leave.rs`, #869). It hears
//!   that it is off before it is cut off, also as the last one, with which this closes.
//! - **How a phone is connected** (`way.rs`), directly or through a relay, is noted for the list of
//!   devices.
//! - **How it stands** (`relay.rs`) goes to `Core::phone_connection_set`, in words of our own:
//!   what iroh says of a failure can hold addresses. It also goes to the pairing that is open, by
//!   `Core::phone_pairing_stands`: the command that shows its code is another process, and waits
//!   for a relay. A code names the newest list at once, also while that is not proven. So until the
//!   host is at a relay of that list, the pairing hears that it is connecting, and shows no code that
//!   would lead nowhere.
//! - **A Swarmed that quits tells its phones** (`Core::leave`), which then try again at once and may
//!   find another one. The loop hears it wherever it is ([`follow`]), closes, says so and ends, so
//!   that nothing opens again.
//! - **Nothing is logged**, here or by iroh, whose log calls are compiled out (`endpoint.rs`): no
//!   key, no address and no message.

mod door;
mod endpoint;
mod meeting;
mod moving;
mod pairing;
mod phones;
mod places;
mod relay;
mod requests;
mod serving;
mod talk;
mod telling;
mod way;

use std::collections::BTreeSet;
use std::sync::Arc;

use swarmed_core::phone_words::NO_USABLE_RELAY;
use swarmed_core::{Core, Error, PhoneConnection, PhoneHostKey, SessionEvent};
use tokio::sync::broadcast::Receiver;
use tokio::time::{Interval, MissedTickBehavior};

#[cfg(test)]
pub(crate) use self::endpoint::{Limits, Nameservers, open, open_to_prove};
pub(crate) use self::endpoint::{Ways, relay_map};
#[cfg(test)]
pub(crate) use self::meeting::proven;
#[cfg(test)]
pub(crate) use self::requests::RequestLimits;
pub(crate) use self::serving::Serving;
use crate::desk::Desk;
use crate::{LOOK_EVERY, may_change_serving, next_look};

/// What the endpoint opens with.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Wanted {
    pub(crate) key: PhoneHostKey,
    /// The addresses of the relays it goes by. None where the user names some that cannot be used.
    pub(crate) relays: Vec<String>,
}

/// What a look at whether the endpoint is to be open found.
enum Look {
    Open(Wanted),
    Closed,
    /// The host key cannot be used: why.
    HostKey(String),
    /// The store cannot be read, so it cannot be told: why.
    Unclear(String),
}

/// The relays a pairing code names, in whatever order: the last list that had any, or none before the
/// first look.
type Followed = Option<BTreeSet<String>>;

/// Asks the core whether the endpoint is to be open now, with these relays. Blocks on files and the
/// store.
fn look(core: &Core, relays: Vec<String>) -> Look {
    match wanted(core, relays) {
        Ok(Some(wanted)) => Look::Open(wanted),
        Ok(None) => Look::Closed,
        Err(error @ Error::HostKeyUnusable { .. }) => Look::HostKey(error.to_string()),
        Err(error) => Look::Unclear(error.to_string()),
    }
}

fn wanted(core: &Core, relays: Vec<String>) -> Result<Option<Wanted>, Error> {
    if !core.phone_endpoint_wanted()? {
        return Ok(None);
    }
    // Gone since it was asked is as good as never there: the phones went with it.
    let key = core.phone_host_key()?;
    Ok(key.map(|key| Wanted { key, relays }))
}

/// Ends the pairing that is open if `relays` are others than those `known`, and gives those known from
/// now on. Blocks on the store.
///
/// Only the Swarmed that keeps house ends it. One beside it only notes the list, which it goes by
/// should it keep house later: it may look long after the change, as while the system slows it down,
/// and the pairing open by then names the new list.
///
/// The first look of a process has nothing to compare with, and only notes them. No relay at all is no
/// other list: the code still leads to where the endpoint stays. Where the pairing cannot be ended,
/// the next look tries again.
///
/// A pairing started after the change and before the look that finds it names the new list, and is
/// ended all the same. That can only be within `LOOK_EVERY`, or longer where that look comes late, and
/// the user is told to start again.
fn followed(core: &Core, relays: &[String], known: Followed) -> Followed {
    if relays.is_empty() {
        return known;
    }
    let relays = relays.iter().cloned().collect();
    let changed = known.as_ref().is_some_and(|known| *known != relays);
    if changed && core.house_here() && core.phone_pairing_relays_changed().is_err() {
        return known;
    }
    Some(relays)
}

/// Keeps the way in for phones open while the core wants it, for as long as the core is there and
/// Swarmed does not quit.
///
/// It may be waiting for the store when that begins, or for an endpoint that opens or closes. All of
/// that can be given up at any point: what blocks goes on without anybody, and an endpoint that is
/// closing does so by itself and is waited for here.
pub(crate) async fn follow(desk: Arc<Desk>, ways: Ways) {
    let begun = desk.core().upgrade();
    let begun = begun.map(|core| (core.subscribe(), core.phones_leaving()));
    let Some((heard, leaving)) = begun else {
        return;
    };
    let mut way_in = WayIn {
        desk,
        ways,
        serving: None,
        problem: None,
        followed: None,
    };
    tokio::select! {
        biased;
        () = leaving => {}
        () = way_in.follows(heard) => {}
    }
    way_in.close().await;
    // Also for an endpoint that was only about to open.
    way_in.told();
}

/// The way in, open or not.
struct WayIn {
    /// What this way in shares with the server for browsers.
    desk: Arc<Desk>,
    ways: Ways,
    serving: Option<Serving>,
    /// What the last look found wrong, which is said before how the relay stands.
    problem: Option<PhoneConnection>,
    followed: Followed,
}

impl WayIn {
    /// Looks again and again, until the core has gone.
    async fn follows(&mut self, mut heard: Receiver<SessionEvent>) {
        let mut looks = tokio::time::interval(LOOK_EVERY);
        looks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        while self.turn(&mut looks, &mut heard).await {
            self.say().await;
        }
    }

    /// Waits for the next look, and does it, or for how the relay stands to change. Says `false`
    /// once the core has gone.
    async fn turn(&mut self, looks: &mut Interval, heard: &mut Receiver<SessionEvent>) -> bool {
        tokio::select! {
            goes_on = next_look(looks, heard, may_change_serving) => goes_on && self.look().await,
            () = stands_anew(self.serving.as_mut()) => true,
        }
    }

    async fn look(&mut self) -> bool {
        let Some(core) = self.desk.core().upgrade() else {
            return false;
        };
        let known = self.followed.clone();
        let looked = tokio::task::spawn_blocking(move || {
            let relays = core.phone_relays();
            let known = followed(&core, &relays, known);
            (known, look(&core, relays))
        });
        let found = if let Ok((known, found)) = looked.await {
            self.followed = known;
            found
        } else {
            Look::Unclear("whether it is wanted cannot be told".to_string())
        };
        self.problem = None;
        match found {
            Look::Open(wanted) => self.open(wanted).await,
            Look::Closed => self.close().await,
            Look::HostKey(why) => self.problem = Some(PhoneConnection::HostKey(why)),
            Look::Unclear(why) if self.serving.is_none() => {
                self.problem = Some(PhoneConnection::CouldNotOpen(why));
            }
            Look::Unclear(_) => {}
        }
        true
    }

    /// Has the endpoint be open with just this. One that is open under this key goes over to the
    /// relays by itself. One that cannot be opened is tried again at the next look.
    async fn open(&mut self, wanted: Wanted) {
        let open = self.serving.as_ref();
        if let Some(open) = open.filter(|open| open.is_open_with(&wanted.key)) {
            self.goes_over(open, &wanted.relays);
            return;
        }
        self.close().await;
        if let Err(why) = self.start(wanted).await {
            self.problem = Some(PhoneConnection::CouldNotOpen(why));
        }
    }

    /// Has the `open` endpoint go over to `relays`. Without any it stays where it is.
    fn goes_over(&self, open: &Serving, relays: &[String]) {
        let relays = relay_map(relays, &self.ways).ok();
        if let Some(relays) = relays.filter(|relays| !relays.is_empty()) {
            open.goes_by(relays);
        }
    }

    /// Opens the endpoint, unless there is no relay to go to, or this Swarmed is quitting.
    async fn start(&mut self, wanted: Wanted) -> Result<(), String> {
        if wanted.relays.is_empty() {
            return Err(NO_USABLE_RELAY.to_string());
        }
        let core = self.desk.core().upgrade();
        if !core.is_some_and(|core| core.phone_endpoint_opens()) {
            return Ok(());
        }
        let started = Serving::start(wanted, &self.desk, &self.ways).await;
        if started.is_err() {
            self.told();
        }
        self.serving = Some(started?);
        Ok(())
    }

    /// Closes the endpoint, if it is open. Given up halfway, it can be asked for again.
    async fn close(&mut self) {
        if let Some(serving) = &mut self.serving {
            serving.stop().await;
            self.serving = None;
            self.told();
        }
    }

    /// Says that no endpoint is open any more, so that quitting waits for none.
    fn told(&self) {
        if let Some(core) = self.desk.core().upgrade() {
            core.phones_told();
        }
    }

    /// Tells the core how the way in stands. The same as before is told to nobody but a pairing that
    /// was started since.
    async fn say(&self) {
        let of_serving = |stands: fn(&Serving) -> PhoneConnection| {
            let serving = || self.serving.as_ref().map(stands);
            self.problem.clone().or_else(serving).unwrap_or_default()
        };
        let Some(core) = self.desk.core().upgrade() else {
            return;
        };
        core.phone_connection_set(of_serving(Serving::stands));
        let for_a_code = of_serving(Serving::stands_for_a_code);
        // Where it cannot be written, the next look says it again.
        let said = tokio::task::spawn_blocking(move || core.phone_pairing_stands(&for_a_code));
        let _written = said.await;
    }
}

/// Waits until how the relay of `serving` stands has changed; for ever when nothing is open.
async fn stands_anew(serving: Option<&mut Serving>) {
    match serving {
        Some(serving) => serving.stands_anew().await,
        None => std::future::pending().await,
    }
}
