//! What the app keeps of a host: its key for it and where it is found, and the code that gives both
//! a beginning.
//!
//! None of these waits for anything, so each is made on the thread that asks. A panic is caught all
//! the same, so that Kotlin hears of a bug here as it does everywhere else.

use std::fmt;
use std::sync::Arc;

use crate::calls::{Place, caught};

/// The secret key by which one host knows the phone.
///
/// Rust wipes its own copy from memory. Those made on the way to Kotlin and back are not wiped.
#[derive(uniffi::Object)]
pub struct PhoneKey(pub(crate) swarmed_phone::PhoneKey);

/// Where a host is found: its ID and its relays. The app keeps both, and shows and logs neither.
#[derive(uniffi::Object)]
pub struct Host(pub(crate) swarmed_phone::Host);

/// A pairing code, as a host shows it. Whoever has it can answer in the phone's place.
#[derive(uniffi::Object)]
pub struct Code(pub(crate) swarmed_phone::Code);

/// Why there is no key.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
#[error("{self:?}")]
pub enum BadKey {
    /// There are not 32 bytes.
    Length,
    /// It broke off with a bug.
    Broke {
        /// The file and the line, such as `key.rs:88`.
        place: String,
    },
}

/// What is wrong with a host's ID or relays.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
#[error("{self:?}")]
pub enum BadHost {
    /// The ID is no public key.
    Id,
    /// A relay's address is not one the phone connects to: anything but `https`.
    Relay,
    /// There is no relay to look for the host at.
    NoRelay,
    /// It broke off with a bug.
    Broke {
        /// The file and the line, such as `host.rs:88`.
        place: String,
    },
}

/// Why a text is no code that pairs the phone app.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
#[error("{self:?}")]
pub enum BadCode {
    /// It is from a newer Swarmed: the user updates the app.
    Newer,
    /// It pairs a browser, and not the phone app.
    ForBrowser,
    /// It is something else, or a part of it is missing.
    NotOne,
    /// It broke off with a bug.
    Broke {
        /// The file and the line, such as `code.rs:88`.
        place: String,
    },
}

#[uniffi::export]
impl PhoneKey {
    /// A new key, from the system's random numbers.
    #[uniffi::constructor]
    pub fn generate() -> Result<Arc<Self>, BadKey> {
        let key = caught(swarmed_phone::PhoneKey::generate)?;
        Ok(Arc::new(Self(key)))
    }

    /// The key that [`PhoneKey::to_bytes`] gave.
    #[uniffi::constructor]
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Arc<Self>, BadKey> {
        let bytes = bytes.try_into().map_err(|_bytes| BadKey::Length)?;
        let key = caught(|| swarmed_phone::PhoneKey::from_bytes(&bytes))?;
        Ok(Arc::new(Self(key)))
    }

    /// The secret itself, 32 bytes, for the app to keep.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        self.0.to_bytes().into()
    }
}

#[uniffi::export]
impl Host {
    /// The host with this ID, 32 bytes, on whichever of `relays` it is connected to.
    #[uniffi::constructor]
    pub fn at(id: Vec<u8>, relays: &[String]) -> Result<Arc<Self>, BadHost> {
        let id = id.try_into().map_err(|_id| BadHost::Id)?;
        let host = caught(|| swarmed_phone::Host::new(&id, relays))??;
        Ok(Arc::new(Self(host)))
    }

    /// The host's ID, 32 bytes, by which the app knows the host.
    #[must_use]
    pub fn id(&self) -> Vec<u8> {
        self.0.id().into()
    }

    /// The addresses of the relays.
    #[must_use]
    pub fn relays(&self) -> Vec<String> {
        self.0.relay_addresses()
    }
}

#[uniffi::export]
impl Code {
    /// Reads a code as it was scanned, pasted or typed.
    #[uniffi::constructor]
    pub fn read(text: &str) -> Result<Arc<Self>, BadCode> {
        let code = caught(|| swarmed_phone::Code::read(text))??;
        Ok(Arc::new(Self(code)))
    }

    /// The host that shows the code.
    #[must_use]
    pub fn host(&self) -> Arc<Host> {
        Arc::new(Host(self.0.host().clone()))
    }
}

impl From<swarmed_phone::BadHost> for BadHost {
    fn from(bad: swarmed_phone::BadHost) -> Self {
        match bad {
            swarmed_phone::BadHost::Id => Self::Id,
            swarmed_phone::BadHost::Relay => Self::Relay,
            swarmed_phone::BadHost::NoRelay => Self::NoRelay,
        }
    }
}

impl From<swarmed_phone::BadCode> for BadCode {
    fn from(bad: swarmed_phone::BadCode) -> Self {
        match bad {
            swarmed_phone::BadCode::Newer => Self::Newer,
            swarmed_phone::BadCode::ForBrowser => Self::ForBrowser,
            swarmed_phone::BadCode::NotOne => Self::NotOne,
        }
    }
}

impl From<Place> for BadKey {
    fn from(Place(place): Place) -> Self {
        Self::Broke { place }
    }
}

impl From<Place> for BadHost {
    fn from(Place(place): Place) -> Self {
        Self::Broke { place }
    }
}

impl From<Place> for BadCode {
    fn from(Place(place): Place) -> Self {
        Self::Broke { place }
    }
}

impl fmt::Debug for PhoneKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PhoneKey").finish_non_exhaustive()
    }
}

impl fmt::Debug for Host {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Host").finish_non_exhaustive()
    }
}

impl fmt::Debug for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Code").finish_non_exhaustive()
    }
}
