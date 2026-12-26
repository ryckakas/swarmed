//! Looking up the relays' names: by iroh, or by the app where iroh cannot (#863).
//!
//! - **On Android the app does it** ([`Names`]). iroh would ask Android which name servers there
//!   are, for which it has to be handed the app's context as raw pointers, and it would then speak to
//!   those servers itself. Android's own lookup takes none of that, and follows the network by
//!   itself.
//! - **So a [`Phone`](crate::Phone) cannot be made there without it:** what would leave it to iroh is
//!   not in a build for Android, which could then find no relay.
//! - **Nobody else is ever asked.** A lookup that fails has failed, and no public server is tried.
//! - **Only addresses are looked up.** iroh asks for texts where it looks for a host by its ID in
//!   n0's DNS, which the phone never does. So that fails here, without a word to anybody.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use iroh::dns::{BoxIter, DnsError, DnsResolver, Resolver, TxtRecordData};
use tokio::time::timeout;

/// How long a lookup may take. iroh gives one up after 3 seconds, so this counts only should it
/// ever wait longer.
const LIMIT: Duration = Duration::from_secs(5);

/// What looks up names for a [`Phone`](crate::Phone).
pub trait Names: Send + Sync + 'static {
    /// The addresses `name` has in `family`.
    ///
    /// What this gives is dropped once nobody waits for it any more, which has to give the lookup
    /// up.
    fn look_up(&self, name: String, family: Family) -> LookUp;
}

/// A lookup that goes on, from [`Names::look_up`].
pub type LookUp = Boxed<Result<Vec<IpAddr>, NotFound>>;

type Boxed<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Which addresses of a name are looked up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Those of IPv4, which are A records.
    V4,
    /// Those of IPv6, which are AAAA records.
    V6,
}

/// A lookup that gave no address, for whatever reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("no address was found")]
pub struct NotFound;

/// Who looks up names for one phone.
#[derive(Clone)]
pub(crate) enum LooksUp {
    /// iroh, by the name servers the system names.
    #[cfg(not(target_os = "android"))]
    Iroh,
    App(Arc<dyn Names>),
}

impl LooksUp {
    pub(crate) fn resolver(&self) -> DnsResolver {
        match self {
            #[cfg(not(target_os = "android"))]
            Self::Iroh => DnsResolver::builder()
                .with_system_defaults()
                .disable_fallback()
                .build(),
            Self::App(names) => by_app(Arc::clone(names), LIMIT),
        }
    }
}

/// A resolver that has `names` look everything up, each within `limit`.
pub(crate) fn by_app(names: Arc<dyn Names>, limit: Duration) -> DnsResolver {
    DnsResolver::custom(ByApp { names, limit })
}

/// Hands iroh's lookups to the app.
struct ByApp {
    names: Arc<dyn Names>,
    limit: Duration,
}

impl ByApp {
    /// What the app finds for `name`, as far as it `fits` the family that was asked for.
    fn finds<A: Send + 'static>(
        &self,
        name: String,
        family: Family,
        fits: fn(IpAddr) -> Option<A>,
    ) -> Boxed<Result<BoxIter<A>, DnsError>> {
        let found = found(Arc::clone(&self.names), self.limit, name, family);
        Box::pin(async move {
            let found: Vec<A> = found.await.into_iter().filter_map(fits).collect();
            any(found).ok_or_else(failed)
        })
    }
}

/// The addresses that `names` has in time, or none.
async fn found(
    names: Arc<dyn Names>,
    limit: Duration,
    name: String,
    family: Family,
) -> Vec<IpAddr> {
    let found = timeout(limit, names.look_up(name, family)).await;
    found.unwrap_or(Err(NotFound)).unwrap_or_default()
}

impl Resolver for ByApp {
    fn lookup_ipv4(&self, name: String) -> Boxed<Result<BoxIter<Ipv4Addr>, DnsError>> {
        self.finds(name, Family::V4, |address| match address {
            IpAddr::V4(address) => Some(address),
            IpAddr::V6(_) => None,
        })
    }

    fn lookup_ipv6(&self, name: String) -> Boxed<Result<BoxIter<Ipv6Addr>, DnsError>> {
        self.finds(name, Family::V6, |address| match address {
            IpAddr::V6(address) => Some(address),
            IpAddr::V4(_) => None,
        })
    }

    fn lookup_txt(&self, _name: String) -> Boxed<Result<BoxIter<TxtRecordData>, DnsError>> {
        Box::pin(std::future::ready(Err(failed())))
    }

    /// Nothing is kept here.
    fn clear_cache(&self) {}

    /// iroh wants a new one after each larger change of the network. The app's own follows that by
    /// itself.
    fn reset(&self) -> Box<dyn Resolver> {
        Box::new(Self {
            names: Arc::clone(&self.names),
            limit: self.limit,
        })
    }
}

/// iroh wants this of a resolver. It says nothing of what the app gave.
impl fmt::Debug for ByApp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ByApp").finish_non_exhaustive()
    }
}

/// The addresses for iroh, unless there are none.
fn any<A: Send + 'static>(found: Vec<A>) -> Option<BoxIter<A>> {
    if found.is_empty() {
        return None;
    }
    Some(Box::new(found.into_iter()))
}

/// A lookup that failed, for iroh, which treats every reason alike.
fn failed() -> DnsError {
    DnsError::NoResponse {
        meta: <_>::default(),
    }
}
