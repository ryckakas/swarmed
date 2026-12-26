//! Looking up the relays' names, which Kotlin does: Android's own lookup is Java's, and iroh can ask
//! nobody there (`crates/phone`, `names.rs`).
//!
//! - **What Kotlin throws says nothing here.** An exception it did not mean to throw comes with its
//!   text, which may hold a name or an address, so that text is dropped at once.
//! - **What Kotlin gives is checked.** An address that is none makes the lookup fail, and no more.
//! - **Kotlin's object lives as long as its phone,** since UniFFI keeps it from being collected
//!   while Rust holds it. It holds no phone itself, so the two do not keep each other.

use std::net::IpAddr;
use std::sync::Arc;

use swarmed_phone::{LookUp, Names, NotFound};

/// What looks up names for a [`Phone`](crate::Phone), implemented in Kotlin.
#[uniffi::export(foreign)]
#[async_trait::async_trait]
pub trait Lookup: Send + Sync {
    /// The addresses `name` has in `family`, each as its 4 or 16 bytes.
    ///
    /// The coroutine is cancelled once nobody waits for it any more: after 5 seconds at the latest,
    /// and by iroh usually after 3.
    async fn addresses(&self, name: String, family: Family) -> Result<Vec<Vec<u8>>, LookupError>;
}

/// Which addresses of a name are looked up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Family {
    /// Those of IPv4, which are A records.
    V4,
    /// Those of IPv6, which are AAAA records.
    V6,
}

/// Why a lookup gave no address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, uniffi::Error)]
#[error("{self:?}")]
pub enum LookupError {
    /// There is none to be had now, for whatever reason.
    NotFound,
}

/// Kotlin threw something else, or its answer could not be read. Without this, UniFFI would panic.
impl From<uniffi::UnexpectedUniFFICallbackError> for LookupError {
    fn from(_text: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::NotFound
    }
}

impl From<swarmed_phone::Family> for Family {
    fn from(family: swarmed_phone::Family) -> Self {
        match family {
            swarmed_phone::Family::V4 => Self::V4,
            swarmed_phone::Family::V6 => Self::V6,
        }
    }
}

/// Kotlin's lookup as `crates/phone` asks it.
pub(crate) struct ByKotlin(pub(crate) Arc<dyn Lookup>);

impl Names for ByKotlin {
    fn look_up(&self, name: String, family: swarmed_phone::Family) -> LookUp {
        let lookup = Arc::clone(&self.0);
        Box::pin(async move {
            let found = lookup.addresses(name, family.into()).await;
            let found = found.map_err(|LookupError::NotFound| NotFound)?;
            let found: Option<Vec<IpAddr>> = found.iter().map(|bytes| address(bytes)).collect();
            found.ok_or(NotFound)
        })
    }
}

fn address(bytes: &[u8]) -> Option<IpAddr> {
    let v4 = <[u8; 4]>::try_from(bytes).map(IpAddr::from);
    let v6 = <[u8; 16]>::try_from(bytes).map(IpAddr::from);
    v4.or(v6).ok()
}
