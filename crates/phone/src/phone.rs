//! The phone, as one host knows it, and reaching that host.

use std::fmt;
use std::sync::Arc;

use swarmed_protocol::Hello;

use crate::call::{Caller, Limits};
use crate::host::Host;
use crate::key::PhoneKey;
use crate::link::Link;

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
        /// The Swarmed version of the host.
        host_version: String,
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
    /// No relay led to the host, or nothing answered there.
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

impl Phone {
    /// The phone with this key, in an app of this version. Nothing opens before
    /// [`Phone::reach`] or [`Phone::pair`].
    #[must_use]
    pub fn new(key: PhoneKey, app_version: impl Into<String>) -> Self {
        let caller = Caller::new(key, app_version.into(), Limits::default());
        Self {
            caller: Arc::new(caller),
        }
    }

    /// The same phone with other time limits, so that a test need not wait for the real ones.
    #[cfg(all(test, feature = "loopback"))]
    pub(crate) fn with_limits(self, limits: Limits) -> Self {
        let (key, version) = (self.caller.key().clone(), self.caller.version().into());
        Self {
            caller: Arc::new(Caller::new(key, version, limits)),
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
        let (call, hello) = self.caller.call(&mut earlier, host).await?;
        match hello {
            Hello::Welcome(welcome) => self.caller.welcomed(call, welcome).await,
            Hello::NotPaired => Err(ReachError::NotPaired),
            // A phone whose pairing still waits for the user's yes is not in yet.
            Hello::Pair(_) | Hello::TryAgain => Err(ReachError::TryAgain),
        }
    }

    /// Ends the connection and closes the endpoint. Reaching a host opens a new one, and so does a
    /// call of [`Phone::reach`] that was waiting for another.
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
