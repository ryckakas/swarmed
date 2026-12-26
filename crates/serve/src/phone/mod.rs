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
//!   no reason to cut phones off, and one that is closed stays closed. Another host key, or other
//!   relays, close it and open it again.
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
//! - **How a phone is connected** (`way.rs`), directly or through a relay, is noted for the list of
//!   devices.
//! - **How it stands** (`relay.rs`) goes to `Core::phone_connection_set`, in words of our own:
//!   what iroh says of a failure can hold addresses. It also goes to the pairing that is open, by
//!   `Core::phone_pairing_stands`: the command that shows its code is another process, and waits
//!   for a relay.
//! - **Nothing is logged**, here or by iroh, whose log calls are compiled out (`endpoint.rs`): no
//!   key, no address and no message.

mod door;
mod endpoint;
mod meeting;
mod pairing;
mod phones;
mod places;
mod relay;
mod requests;
mod serving;
mod talk;
mod way;

use std::sync::Arc;

use swarmed_core::{Core, Error, PhoneConnection, PhoneHostKey, SessionEvent};
use tokio::sync::broadcast::Receiver;
use tokio::time::{Interval, MissedTickBehavior};

pub(crate) use self::endpoint::Ways;
#[cfg(test)]
pub(crate) use self::endpoint::{Limits, Nameservers, open};
#[cfg(test)]
pub(crate) use self::meeting::proven;
#[cfg(test)]
pub(crate) use self::requests::RequestLimits;
pub(crate) use self::serving::Serving;
use crate::desk::Desk;
use crate::{LOOK_EVERY, may_change_serving, next_look};

/// What the endpoint opens with: another of either is another endpoint.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Wanted {
    pub(crate) key: PhoneHostKey,
    /// The addresses of the relays it connects to.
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

/// Asks the core whether the endpoint is to be open now. Blocks on files and the store.
fn look(core: &Core) -> Look {
    match wanted(core) {
        Ok(Some(wanted)) => Look::Open(wanted),
        Ok(None) => Look::Closed,
        Err(error @ Error::HostKeyUnusable { .. }) => Look::HostKey(error.to_string()),
        Err(error) => Look::Unclear(error.to_string()),
    }
}

fn wanted(core: &Core) -> Result<Option<Wanted>, Error> {
    if !core.phone_endpoint_wanted()? {
        return Ok(None);
    }
    // Gone since it was asked is as good as never there: the phones went with it.
    let key = core.phone_host_key()?;
    Ok(key.map(|key| Wanted {
        key,
        relays: core.phone_relays(),
    }))
}

/// Keeps the way in for phones open while the core wants it, for as long as the core is there.
pub(crate) async fn follow(desk: Arc<Desk>, ways: Ways) {
    let Some(mut heard) = desk.core().upgrade().map(|core| core.subscribe()) else {
        return;
    };
    let mut looks = tokio::time::interval(LOOK_EVERY);
    looks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut way_in = WayIn {
        desk,
        ways,
        serving: None,
        problem: None,
    };
    while way_in.turn(&mut looks, &mut heard).await {
        way_in.say().await;
    }
    way_in.close().await;
}

/// The way in, open or not.
struct WayIn {
    /// What this way in shares with the server for browsers.
    desk: Arc<Desk>,
    ways: Ways,
    serving: Option<Serving>,
    /// What the last look found wrong, which is said before how the relay stands.
    problem: Option<PhoneConnection>,
}

impl WayIn {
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
        let found = tokio::task::spawn_blocking(move || look(&core))
            .await
            .unwrap_or_else(|_| Look::Unclear("whether it is wanted cannot be told".to_string()));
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

    /// Opens the endpoint, unless it is open with just this. One that cannot be opened is tried
    /// again at the next look.
    async fn open(&mut self, wanted: Wanted) {
        if self.serving.as_ref().is_some_and(|now| now.with(&wanted)) {
            return;
        }
        self.close().await;
        match Serving::start(wanted, &self.desk, &self.ways).await {
            Ok(serving) => self.serving = Some(serving),
            Err(why) => self.problem = Some(PhoneConnection::CouldNotOpen(why)),
        }
    }

    async fn close(&mut self) {
        if let Some(serving) = self.serving.take() {
            serving.stop().await;
        }
    }

    /// Tells the core how the way in stands. The same as before is told to nobody but a pairing that
    /// was started since.
    async fn say(&self) {
        let relay = || self.serving.as_ref().map(Serving::stands);
        let stands = self.problem.clone().or_else(relay).unwrap_or_default();
        let Some(core) = self.desk.core().upgrade() else {
            return;
        };
        core.phone_connection_set(stands.clone());
        // Where it cannot be written, the next look says it again.
        let said = tokio::task::spawn_blocking(move || core.phone_pairing_stands(&stands));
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
