//! Where a host is found: its ID and the relays it may be connected to.

use std::collections::HashSet;
use std::fmt;

use iroh::{EndpointAddr, EndpointId, RelayUrl, TransportAddr};
use swarmed_protocol::{MOST_RELAYS, RELAY_LENGTH};

/// A host as its pairing code names it.
///
/// The ID is the host's public key, which proves on every connection that it is this host. It is
/// not shown in `Debug`: whoever has it can learn the host's addresses.
#[derive(Clone, PartialEq, Eq)]
pub struct Host {
    id: EndpointId,
    relays: Vec<RelayUrl>,
}

/// What is wrong with a host's ID or relays, as they came from outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BadHost {
    /// The ID is no public key.
    #[error("the host's ID is not one")]
    Id,
    /// A relay's address is not one the phone connects to: anything but `https`.
    #[error("the address of one of the host's relays is not one")]
    Relay,
    /// There is no relay to look for the host at.
    #[error("the host names no relay")]
    NoRelay,
}

impl Host {
    /// The host with this ID, on whichever of `relays` it is connected to.
    pub fn new(id: &[u8; 32], relays: &[String]) -> Result<Self, BadHost> {
        let id = EndpointId::from_bytes(id).map_err(|_| BadHost::Id)?;
        let relays = relays
            .iter()
            .map(|address| relay(address))
            .collect::<Result<Vec<_>, _>>()?;
        if relays.is_empty() {
            return Err(BadHost::NoRelay);
        }
        Ok(Self { id, relays })
    }

    /// The host's ID, for the app to keep and to know the host by. It is shown and logged nowhere.
    #[must_use]
    pub fn id(&self) -> [u8; 32] {
        *self.id.as_bytes()
    }

    /// The addresses of the relays, for the app to keep.
    #[must_use]
    pub fn relay_addresses(&self) -> Vec<String> {
        self.relays.iter().map(ToString::to_string).collect()
    }

    /// The same host on the relays it says it is found at from now on, or none if that changes
    /// nothing: they are the ones it has, in whatever order, or not one of them can be used. So the
    /// phone always has a relay to look at.
    ///
    /// An address that cannot be used costs only itself, unlike in [`Host::new`]: the host may be
    /// newer, and name one that this version does not know what to do with.
    pub(crate) fn told(&self, addresses: &[String]) -> Option<Self> {
        let mut named = HashSet::new();
        let relays: Vec<_> = addresses
            .iter()
            .filter_map(|address| told_relay(address))
            .filter(|relay| named.insert(relay.clone()))
            .take(MOST_RELAYS)
            .collect();
        let has: HashSet<_> = self.relays.iter().collect();
        let changes = !relays.is_empty() && has != relays.iter().collect();
        changes.then_some(Self {
            id: self.id,
            relays,
        })
    }

    pub(crate) fn relays(&self) -> &[RelayUrl] {
        &self.relays
    }

    /// The host on every relay it named: it is connected to one of them, and iroh asks at each.
    pub(crate) fn address(&self) -> EndpointAddr {
        EndpointAddr::from_parts(
            self.id,
            self.relays.iter().cloned().map(TransportAddr::Relay),
        )
    }
}

impl fmt::Debug for Host {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Host").finish_non_exhaustive()
    }
}

fn relay(address: &str) -> Result<RelayUrl, BadHost> {
    let relay: RelayUrl = address.parse().map_err(|_| BadHost::Relay)?;
    if relay.scheme() != "https" || !allowed(&relay) {
        return Err(BadHost::Relay);
    }
    Ok(relay)
}

/// The relay at an address that a host told over its link, if the phone would connect to it.
fn told_relay(address: &str) -> Option<RelayUrl> {
    if address.len() > RELAY_LENGTH {
        return None;
    }
    let relay = relay(address).ok()?;
    let names_nobody = relay.username().is_empty() && relay.password().is_none();
    names_nobody.then_some(relay)
}

/// Whether the phone may connect to `relay`, as far as this build goes.
#[cfg(not(feature = "loopback"))]
const fn allowed(_relay: &RelayUrl) -> bool {
    true
}

/// With `loopback` on, a relay's certificate is not checked, so only one on this machine is taken:
/// such a build can never reach a real one.
#[cfg(feature = "loopback")]
fn allowed(relay: &RelayUrl) -> bool {
    relay
        .host_str()
        .and_then(|host| host.parse::<std::net::Ipv4Addr>().ok())
        .is_some_and(|address| address.is_loopback())
}
