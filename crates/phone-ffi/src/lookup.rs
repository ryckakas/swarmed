//! Looking up the relays' names, which Kotlin does: Android's own lookup is Java's, and iroh can ask
//! nobody there (`crates/phone`, `names.rs`).
//!
//! - **What Kotlin throws says nothing here.** An exception it did not mean to throw comes with its
//!   text, which may hold a name or an address, so that text is dropped at once.
//! - **What Kotlin gives is checked.** An address that is none makes the lookup fail, and no more.
//! - **Kotlin's object is let go of once the phone closes.** UniFFI keeps it from being collected
//!   for as long as Rust holds it, whoever else has forgotten the phone.

use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};

use swarmed_phone::{LookUp, Names, NotFound};

/// What looks up names for a [`Phone`](crate::Phone), implemented in Kotlin.
#[uniffi::export(foreign)]
#[async_trait::async_trait]
pub trait Lookup: Send + Sync {
    /// The addresses `name` has in `family`, each as its 4 or 16 bytes.
    ///
    /// The coroutine is cancelled once nobody waits for it any more, after 3 seconds at the latest.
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

/// Kotlin's lookup as `crates/phone` asks it, until the phone closes.
pub(crate) struct ByKotlin(Mutex<Option<Arc<dyn Lookup>>>);

impl ByKotlin {
    pub(crate) const fn new(lookup: Arc<dyn Lookup>) -> Self {
        Self(Mutex::new(Some(lookup)))
    }

    /// Lets go of Kotlin's object. From now on nothing is found.
    pub(crate) fn ends(&self) {
        let lookup = self.lock().take();
        // Kotlin hears of it, and that may take as long as it likes.
        drop(lookup);
    }

    pub(crate) fn has_ended(&self) -> bool {
        self.lock().is_none()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Arc<dyn Lookup>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Names for ByKotlin {
    fn look_up(&self, name: String, family: swarmed_phone::Family) -> LookUp {
        let lookup = self.lock().clone();
        Box::pin(async move {
            let lookup = lookup.ok_or(NotFound)?;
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
