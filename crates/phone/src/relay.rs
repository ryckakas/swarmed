//! What the way to the relay says of a try that nobody answered.
//!
//! A host that does not answer may be asleep, and then its user has to wake it. When no relay was
//! reached either, nothing is known of the host, and it is never blamed for that.
//!
//! - **It is followed during the try,** and not read at its end. While iroh dials a relay again it
//!   says nothing of the time before, and so a glance at the wrong moment would find no failure. One
//!   that was seen stands until a relay is reached.
//! - **Nothing known is not "no relay", for a while.** For about its first 3 seconds an endpoint has
//!   no relay to name, also where all is well. Until then it stays [`Unreached::NoAnswer`].
//! - **No relay named for long is none reached** (`Limits::named`). iroh looks for the nearest one
//!   when it starts, for 5 seconds at most, and names none if none answers. So on a phone that has
//!   no network a new endpoint never says that anything failed.
//! - **A refusal or a failure may show late.** iroh drops what a dial came to before it has named the
//!   relay, so it may show only with the next dial, up to about ten seconds after the first.
//!   `Limits::connect` has to be long enough for that.
//! - **Only what kind of failure it is counts.** iroh's words for it name addresses, and a relay's
//!   reason for turning somebody away is a stranger's text.

use std::convert::Infallible;
use std::future::pending;
use std::time::Duration;

use iroh::Watcher;
use iroh::endpoint::RelayStatus;
use tokio::time::timeout;

use crate::phone::{ReachError, Unreached};

/// How the way to the relay stood when it was last heard of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Relay {
    /// Nothing is known: none is named yet, or it is dialled for the first time.
    #[default]
    Unknown,
    Reached,
    /// It could not be reached, or turned the phone away, or there was none to name.
    Failed,
    /// It takes none of the versions of its protocol that this iroh speaks.
    Refuses,
}

impl Relay {
    /// What `tried` comes to. How the relay stands meanwhile is in `self`, also when `tried` is
    /// broken off: as the status says, or failed if that names none for as long as is given with it.
    pub(crate) async fn beside<T>(
        &mut self,
        status: (impl Watcher<Value = Vec<RelayStatus>>, Duration),
        tried: impl Future<Output = T>,
    ) -> T {
        tokio::select! {
            biased;
            never = self.follows(status) => match never {},
            came = tried => came,
        }
    }

    /// Follows `status`. It never ends by itself, since `tried` is to go on in any case.
    async fn follows(
        &mut self,
        (mut status, named): (impl Watcher<Value = Vec<RelayStatus>>, Duration),
    ) -> Infallible {
        let names_none = status.get().is_empty();
        if names_none && timeout(named, status.updated()).await.is_err() {
            self.hears(Self::Failed);
        }
        self.hears(Self::of(&status.get()));
        while status.updated().await.is_ok() {
            self.hears(Self::of(&status.get()));
        }
        pending().await
    }

    /// What iroh says of the relay now. There is one, or none before iroh has chosen it.
    fn of(status: &[RelayStatus]) -> Self {
        let Some(relay) = status.first() else {
            return Self::Unknown;
        };
        if relay.is_connected() {
            Self::Reached
        } else if relay.is_protocol_incompatible() {
            Self::Refuses
        } else if relay.last_error().is_some() {
            Self::Failed
        } else {
            Self::Unknown
        }
    }

    /// Goes by `now`, unless that says nothing.
    fn hears(&mut self, now: Self) {
        if now != Self::Unknown {
            *self = now;
        }
    }

    /// The same `error`, or what kept the phone from the relay if that is why nobody answered.
    pub(crate) fn explains(self, error: ReachError) -> ReachError {
        match (error, self) {
            (ReachError::NotReached(Unreached::NoAnswer), Self::Failed) => {
                ReachError::NotReached(Unreached::NoRelay)
            }
            (ReachError::NotReached(Unreached::NoAnswer), Self::Refuses) => {
                ReachError::NotReached(Unreached::RelayRefuses)
            }
            (error, _) => error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Relay;
    use crate::phone::{ReachError, Unreached};

    /// How it stands after it was `heard` of, one after the other.
    fn after(heard: &[Relay]) -> Relay {
        let mut relay = Relay::default();
        for now in heard {
            relay.hears(*now);
        }
        relay
    }

    #[test]
    fn a_failure_stands_while_the_relay_is_dialled_again_and_until_it_is_reached() {
        use Relay::{Failed, Reached, Refuses, Unknown};
        assert_eq!(after(&[Unknown, Unknown]), Unknown);
        assert_eq!(after(&[Unknown, Failed, Unknown]), Failed);
        assert_eq!(after(&[Failed, Unknown, Refuses, Unknown]), Refuses);
        assert_eq!(after(&[Failed, Unknown, Reached]), Reached);
        assert_eq!(after(&[Reached, Unknown]), Reached);
        assert_eq!(after(&[Reached, Failed]), Failed);
    }

    #[test]
    fn only_a_try_that_nobody_answered_is_explained_by_the_relay() {
        use Unreached::{NoAnswer, NoRelay, Phone, Refused, RelayRefuses, Silent};
        let relays = [
            (Relay::Unknown, NoAnswer),
            (Relay::Reached, NoAnswer),
            (Relay::Failed, NoRelay),
            (Relay::Refuses, RelayRefuses),
        ];
        for (relay, unreached) in relays {
            let explained = relay.explains(ReachError::NotReached(NoAnswer));
            assert_eq!(explained, ReachError::NotReached(unreached));
        }
        let others = [Phone, Refused, Silent].map(ReachError::NotReached);
        for other in [ReachError::NotPaired, ReachError::TryAgain]
            .iter()
            .chain(&others)
        {
            assert_eq!(&Relay::Failed.explains(other.clone()), other);
        }
    }
}
