//! The key a host knows a phone by.

use std::fmt;

use iroh::SecretKey;

/// A phone's secret key, whose public half a host learns at pairing.
///
/// The app keeps it encrypted, and hands it over as bytes. `Debug` shows neither half, and the
/// bytes are wiped from memory once it is dropped.
#[derive(Clone)]
pub struct PhoneKey(SecretKey);

impl PhoneKey {
    /// A new key, from the system's random numbers.
    #[must_use]
    pub fn generate() -> Self {
        Self(SecretKey::generate())
    }

    /// The key [`PhoneKey::to_bytes`] gave.
    #[must_use]
    pub fn from_bytes(bytes: &[u8; 32]) -> Self {
        Self(SecretKey::from_bytes(bytes))
    }

    /// The secret itself, for the app to keep.
    #[must_use]
    pub fn to_bytes(&self) -> [u8; 32] {
        self.0.to_bytes()
    }

    /// The public half, by which the host knows the phone.
    #[must_use]
    pub fn public(&self) -> [u8; 32] {
        *self.0.public().as_bytes()
    }

    pub(crate) fn secret(&self) -> SecretKey {
        self.0.clone()
    }
}

impl fmt::Debug for PhoneKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PhoneKey").finish_non_exhaustive()
    }
}
