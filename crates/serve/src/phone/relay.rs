//! How the way to the relay stands, from what iroh says of it, as the user reads it.
//!
//! iroh connects to the nearest relay and tries again by itself, for ever, after a pause that
//! grows to 16 seconds. While it tries again after a failure, it stands as the failure left it: the
//! user is told of a change, not of each attempt. Before the first failure or success, iroh may
//! have no relay to name at all, as on a machine that is offline: after [`PATIENCE`] that counts as
//! none answering.
//!
//! What iroh says of a failure can hold an address of this machine or the relay's, and what a relay
//! gives as its reason is a stranger's text, so the words here are our own.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use iroh::Watcher;
use iroh::endpoint::RelayStatus;
use swarmed_core::PhoneConnection;
use tokio::sync::watch;
use tokio::time::timeout;

/// How long no word of any relay is taken for "still connecting".
const PATIENCE: Duration = Duration::from_secs(20);

/// What iroh says of the relay now.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Heard {
    /// Connected to this one.
    Connected(String),
    /// This one takes none of the versions of its protocol this iroh speaks.
    Refuses(String),
    /// It failed, for this reason.
    Failed(String),
    /// Nothing yet, or it is being tried.
    Nothing,
}

/// Says in `stands` how the relay stands, whenever `status` changes it, until the endpoint is gone.
pub(super) async fn follow(
    mut status: impl Watcher<Value = Vec<RelayStatus>>,
    stands: watch::Sender<PhoneConnection>,
) {
    let mut waited = false;
    loop {
        let heard = heard(&status.get());
        stands.send_if_modified(|now| {
            let next = after(now, heard, waited, seconds_now());
            let changed = *now != next;
            *now = next;
            changed
        });
        let updated = timeout(PATIENCE, status.updated()).await;
        waited = updated.is_err();
        if matches!(updated, Ok(Err(_))) {
            return;
        }
    }
}

/// What the relays' `status` comes to. There is one, or none before iroh has chosen it.
fn heard(status: &[RelayStatus]) -> Heard {
    let found = status.iter().find(|relay| relay.is_connected());
    let Some(relay) = found.or_else(|| status.first()) else {
        return Heard::Nothing;
    };
    let address = relay.url().to_string();
    if relay.is_connected() {
        Heard::Connected(address)
    } else if relay.is_protocol_incompatible() {
        Heard::Refuses(address)
    } else if relay.auth_denied_reason().is_some() {
        Heard::Failed(format!("the relay {address} turned this host away"))
    } else if relay.last_error().is_some() {
        Heard::Failed(format!("the relay {address} could not be reached"))
    } else {
        Heard::Nothing
    }
}

/// How it stands after `heard`, when it stood as `before`. `waited` is whether nothing was heard
/// for [`PATIENCE`]. Since when there is no relay stays the moment the last one went.
fn after(before: &PhoneConnection, heard: Heard, waited: bool, now: i64) -> PhoneConnection {
    let since = match before {
        PhoneConnection::NoRelay { since, .. } | PhoneConnection::RelayRefuses { since, .. } => {
            Some(*since)
        }
        _ => None,
    };
    match heard {
        Heard::Connected(relay) => PhoneConnection::Relay { relay },
        Heard::Refuses(relay) => PhoneConnection::RelayRefuses {
            since: since.unwrap_or(now),
            relay,
        },
        Heard::Failed(why) => PhoneConnection::NoRelay {
            since: since.unwrap_or(now),
            why,
        },
        Heard::Nothing if since.is_some() => before.clone(),
        Heard::Nothing if waited => PhoneConnection::NoRelay {
            since: now,
            why: "no relay has answered: this machine may be offline".to_string(),
        },
        Heard::Nothing => PhoneConnection::Connecting,
    }
}

fn seconds_now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| {
        i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
    })
}

#[cfg(test)]
mod tests {
    use swarmed_core::PhoneConnection;

    use super::{Heard, after};

    const RELAY: &str = "https://relay.example/";

    fn no_relay(since: i64, why: &str) -> PhoneConnection {
        PhoneConnection::NoRelay {
            since,
            why: why.to_string(),
        }
    }

    #[test]
    fn a_relay_that_failed_stands_as_failed_while_it_is_tried_again_since_the_first_time() {
        let connected = after(
            &PhoneConnection::Connecting,
            Heard::Connected(RELAY.to_string()),
            false,
            10,
        );
        let relay = RELAY.to_string();
        assert_eq!(connected, PhoneConnection::Relay { relay });

        let failed = after(&connected, Heard::Failed("gone".to_string()), false, 20);
        assert_eq!(failed, no_relay(20, "gone"));
        assert_eq!(after(&failed, Heard::Nothing, false, 30), failed);
        assert_eq!(after(&failed, Heard::Nothing, true, 40), failed);
        // For another reason it is the same outage still.
        let relay = RELAY.to_string();
        let refuses = after(&failed, Heard::Refuses(relay.clone()), false, 50);
        assert_eq!(refuses, PhoneConnection::RelayRefuses { since: 20, relay });
        let failed = after(&refuses, Heard::Failed("gone".to_string()), false, 60);
        assert_eq!(failed, no_relay(20, "gone"));
    }

    #[test]
    fn with_no_word_of_any_relay_it_is_connecting_for_a_while_and_then_there_is_none() {
        let first = after(&PhoneConnection::Connecting, Heard::Nothing, false, 10);
        assert_eq!(first, PhoneConnection::Connecting);
        let later = after(&first, Heard::Nothing, true, 30);
        assert!(
            matches!(&later, PhoneConnection::NoRelay { since: 30, why } if why.contains("offline"))
        );
    }

    #[test]
    fn a_relay_lost_without_a_reason_is_connecting_again() {
        let relay = RELAY.to_string();
        let before = PhoneConnection::Relay { relay };
        let lost = after(&before, Heard::Nothing, false, 10);
        assert_eq!(lost, PhoneConnection::Connecting);
    }
}
