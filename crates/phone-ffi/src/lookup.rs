//! Looking up the relays' names, which Kotlin does: Android's own lookup is Java's, and iroh can ask
//! nobody there (`crates/phone`, `names.rs`).
//!
//! - **What Kotlin throws says nothing here.** An exception it did not mean to throw comes with its
//!   text, which may hold a name or an address, so that text is dropped at once.
//! - **What Kotlin gives is checked.** An address that is none makes the lookup fail, and no more.
//! - **Kotlin's object lives as long as its phone,** since UniFFI keeps it from being collected
//!   while Rust holds it. It holds no phone itself, so the two do not keep each other.
//! - **The first answer of all crosses alone** ([`Engine::first_answer`](crate::Engine::first_answer)),
//!   before there is a phone. An answer, whether it found something or not, is a struct that Kotlin
//!   passes by value through JNA. JNA keeps one description of each kind of struct, and up to 5.19.1
//!   it leaves the size in it to be filled in by the first call that needs it, in place and without
//!   a lock ([its issue 1752](https://github.com/java-native-access/jna/issues/1752)). Where two
//!   first answers meet, one can be copied with a wrong size: Rust then reads and frees what is none
//!   of its own, and the app is gone. The wrong size can also stay for as long as the process lives.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use swarmed_phone::{LookUp, Names, NotFound};
use tokio::time::timeout;

/// How long [`Engine::first_answer`](crate::Engine::first_answer) waits, which the app's start does
/// with it. Kotlin answers at once, so this counts only should it never answer.
pub(crate) const FIRST_ANSWER: Duration = Duration::from_secs(5);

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

/// Waits until `lookup` has answered once, whatever it says, and no longer than `limit`. Says
/// whether an answer came. Without one the app is no worse off than it would be had nobody asked.
pub(crate) async fn one_answer(lookup: Arc<dyn Lookup>, limit: Duration) -> bool {
    let answer = timeout(limit, lookup.addresses(String::new(), Family::V4)).await;
    answer.is_ok()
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
