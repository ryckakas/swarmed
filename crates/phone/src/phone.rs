//! The phone, as one host knows it, and reaching that host.

use std::fmt;
use std::sync::Arc;

use swarmed_protocol::Older;

use crate::call::{Caller, Limits};
use crate::host::Host;
use crate::key::PhoneKey;
use crate::link::Link;
use crate::names::{LooksUp, Names};

/// The phone, as one host knows it.
///
/// The app has one for each host, counting all its processes together. A relay passes what comes
/// for a key only to the endpoint that connected with it last, so a second `Phone` with the same
/// key would cut the first off from the relay until the second closes.
pub struct Phone {
    /// Shared with a [`Pairing`](crate::Pairing), which calls again by itself.
    pub(crate) caller: Arc<Caller>,
}

/// Why a host was not reached.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReachError {
    /// The phone was paired with the host once and is not any more: it was revoked. The app forgets
    /// what it holds of the host. One the host never knew hears [`Unreached::Refused`].
    #[error("the host no longer knows this phone")]
    NotPaired,
    /// The host answered and cannot say now, or said something this version does not know. The
    /// pairing stands.
    #[error("the host cannot answer now")]
    TryAgain,
    /// The two speak no protocol number in common. The pairing stands.
    #[error("this app and the host, Swarmed {host_version}, are too far apart in version")]
    VersionsDoNotFit {
        /// Which of the two has to be updated.
        older: Side,
        /// The Swarmed version of the host, as `0.4.41`, or empty if it said none.
        host_version: String,
        /// The protocol numbers that the host speaks, for the app to keep ([`fit`](crate::fit)).
        host_speaks: Vec<u32>,
    },
    /// The host did not come to say anything. It may be asleep, offline, on a major version of iroh
    /// this app cannot talk to, or not take this phone. The pairing stands.
    #[error("the host was not reached")]
    NotReached(Unreached),
}

/// One of the two sides of a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The phone app.
    App,
    /// The host.
    Host,
}

/// How far the phone came towards a host it heard no word from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreached {
    /// The phone could not open a connection of any kind.
    Phone,
    /// No relay was reached, or none was found for some seconds, so nothing is known of the host. The
    /// phone may be on a network that leads nowhere or keeps relays out, or the relays are down.
    NoRelay,
    /// A relay does not take this app's version of iroh. That one of the two has to be updated says
    /// nothing of the host.
    RelayRefuses,
    /// Nothing answered where the host should be. As long as it is not known whether a relay was
    /// reached, it is this too.
    NoAnswer,
    /// The host is there and does not take this phone now. It may not know the phone, or have no
    /// room for a moment.
    ///
    /// Nobody has proven anything at that point, and a relay could say it too. So this never counts
    /// as "not paired": the app keeps everything, tries again, and offers to pair again if it stays
    /// that way.
    Refused,
    /// The host connected, and then said nothing.
    Silent,
}

/// By the app's own numbers beside a host's.
impl From<Older> for Side {
    fn from(older: Older) -> Self {
        match older {
            Older::Ours => Self::App,
            Older::Theirs => Self::Host,
        }
    }
}

impl Phone {
    /// The phone with this key, in an app of this version. Nothing opens before
    /// [`Phone::reach`] or [`Phone::pair`].
    ///
    /// iroh looks up the relays' names, by the name servers of the system. On Android it could ask
    /// none, so there is only [`Phone::with_names`].
    #[cfg(not(target_os = "android"))]
    #[must_use]
    pub fn new(key: PhoneKey, app_version: impl Into<String>) -> Self {
        Self::looking_up(key, app_version.into(), LooksUp::Iroh)
    }

    /// The same as `Phone::new`, with the relays' names looked up by `names` alone.
    #[must_use]
    pub fn with_names(
        key: PhoneKey,
        app_version: impl Into<String>,
        names: Arc<dyn Names>,
    ) -> Self {
        Self::looking_up(key, app_version.into(), LooksUp::App(names))
    }

    fn looking_up(key: PhoneKey, app_version: String, looks_up: LooksUp) -> Self {
        let caller = Caller::new(key, app_version, looks_up, Arc::new(Limits::default()));
        Self {
            caller: Arc::new(caller),
        }
    }

    /// The same phone with other time limits, so that a test need not wait for the real ones.
    #[cfg(all(test, feature = "loopback"))]
    pub(crate) fn with_limits(self, limits: &Limits) -> Self {
        let (key, version) = (self.caller.key().clone(), self.caller.version().into());
        let looks_up = self.caller.looks_up().clone();
        Self {
            caller: Arc::new(Caller::new(key, version, looks_up, Arc::new(*limits))),
        }
    }

    /// Reaches `host`, and is through once it said welcome and the two agreed on a number.
    ///
    /// **Calling again ends what was there.** A phone has one connection at a time, and a
    /// connection begins at a relay: beside an open one, which may have become direct, a new call
    /// would not start there. So the [`Link`] of an earlier call ends first, as by [`Link::end`],
    /// and this holds also when the new call then fails. A [`Pairing`](crate::Pairing) that waits
    /// for its yes ends too.
    ///
    /// **Of two calls at the same time, the later waits** for the earlier to have its answer, and
    /// then ends the [`Link`] that one got. An app that no longer wants the earlier call drops it,
    /// and the later goes on at once.
    pub async fn reach(&self, host: &Host) -> Result<Link, ReachError> {
        self.caller.next_turn();
        let mut earlier = self.caller.earlier.lock().await;
        // It begins now, whatever the app has asked for while this waited.
        let turn = self.caller.turn();
        self.caller.reach(turn, &mut earlier, host).await
    }

    /// Ends the connection and closes the endpoint, and what goes on opens none after it. Reaching a
    /// host opens a new one, and so does a call of [`Phone::reach`] that was waiting for another.
    pub async fn close(&self) {
        self.caller.next_turn();
        self.caller.close().await;
    }
}

impl fmt::Debug for Phone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Phone")
            .field("version", &self.caller.version())
            .finish_non_exhaustive()
    }
}
