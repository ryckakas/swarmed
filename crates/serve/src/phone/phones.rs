//! The phones that are in: every connection of a paired phone, by the device it is.
//!
//! #859 takes a phone's requests on its connection, and #860 reads from it how the phone is
//! connected (`Connection::paths`).

use std::sync::{Mutex, MutexGuard, PoisonError};

use iroh::endpoint::{Connection, VarInt};
use swarmed_core::KEY_BYTES;
use swarmed_protocol::CloseCode;

use super::endpoint::Limits;

/// One connection of a paired phone.
#[derive(Clone)]
pub(super) struct Phone {
    /// The device's id in the list of paired devices.
    pub(super) device: i64,
    /// The key it proved.
    pub(super) key: [u8; KEY_BYTES],
    pub(super) connection: Connection,
}

/// Every connection of a phone that is in, the oldest first.
pub(super) struct Phones {
    kept: Mutex<Vec<Phone>>,
    of_one_phone: usize,
    in_all: usize,
}

impl Phones {
    pub(super) fn new(limits: &Limits) -> Self {
        Self {
            kept: Mutex::new(Vec::new()),
            of_one_phone: limits.of_one_phone,
            in_all: limits.in_all,
        }
    }

    /// Keeps `phone`. A device that has as many as it may loses its oldest, which most likely is
    /// one it left behind on another network. With no room for any more, says so.
    pub(super) fn keep(&self, phone: Phone) -> Result<(), CloseCode> {
        let mut kept = self.lock();
        kept.retain(|other| other.connection.close_reason().is_none());
        let of_device = |other: &&Phone| other.device == phone.device;
        if kept.iter().filter(of_device).count() >= self.of_one_phone
            && let Some(oldest) = kept.iter().position(|other| of_device(&other))
        {
            close(&kept.remove(oldest).connection, CloseCode::Done);
        }
        if kept.len() >= self.in_all {
            return Err(CloseCode::TryAgain);
        }
        kept.push(phone);
        Ok(())
    }

    /// Lets go of `connection`, which has ended.
    pub(super) fn forget(&self, connection: &Connection) {
        let ended = connection.stable_id();
        self.lock()
            .retain(|phone| phone.connection.stable_id() != ended);
    }

    /// Every connection there is now.
    pub(super) fn all(&self) -> Vec<Phone> {
        self.lock().clone()
    }

    /// Ends every connection with `code`.
    pub(super) fn end_all(&self, code: CloseCode) {
        for phone in self.lock().drain(..) {
            close(&phone.connection, code);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Phone>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Ends `connection` with `code`, and with no words: they would tell a stranger something.
pub(super) fn close(connection: &Connection, code: CloseCode) {
    connection.close(VarInt::from_u32(code.number()), b"");
}
