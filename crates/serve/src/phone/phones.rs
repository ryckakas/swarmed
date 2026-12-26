//! The phones that are in: every connection of a paired phone, by the device it is, and which way
//! each goes (`way.rs`).

use std::sync::{Mutex, MutexGuard, PoisonError};

use iroh::endpoint::{Connection, VarInt};
use swarmed_core::{KEY_BYTES, PhoneWay};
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

/// One of them, as it is kept.
struct Kept {
    phone: Phone,
    /// Which way it goes, once that is known and the phone has been welcomed.
    way: Option<PhoneWay>,
}

/// Every connection of a phone that is in, the oldest first.
pub(super) struct Phones {
    kept: Mutex<Vec<Kept>>,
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
        kept.retain(Kept::is_open);
        let of_device = |other: &&Kept| other.phone.device == phone.device;
        if kept.iter().filter(of_device).count() >= self.of_one_phone
            && let Some(oldest) = kept.iter().position(|other| of_device(&other))
        {
            close(&kept.remove(oldest).phone.connection, CloseCode::Done);
        }
        if kept.len() >= self.in_all {
            return Err(CloseCode::TryAgain);
        }
        kept.push(Kept { phone, way: None });
        Ok(())
    }

    /// Lets go of `connection`, which has ended.
    pub(super) fn forget(&self, connection: &Connection) {
        self.lock().retain(|kept| !kept.is(connection));
    }

    /// Notes that `connection` goes this way now.
    pub(super) fn goes(&self, connection: &Connection, way: PhoneWay) {
        let mut kept = self.lock();
        if let Some(kept) = kept.iter_mut().find(|kept| kept.is(connection)) {
            kept.way = Some(way);
        }
    }

    /// Which way the phone with this key is connected: the way of its newest connection. None once
    /// it has none.
    pub(super) fn way(&self, key: &[u8; KEY_BYTES]) -> Option<PhoneWay> {
        let kept = self.lock();
        let its_own = kept.iter().rev().filter(|kept| kept.phone.key == *key);
        its_own
            .filter(|kept| kept.is_open())
            .find_map(|kept| kept.way)
    }

    /// Every connection there is now.
    pub(super) fn all(&self) -> Vec<Phone> {
        self.lock().iter().map(|kept| kept.phone.clone()).collect()
    }

    /// Ends every connection with `code`.
    pub(super) fn end_all(&self, code: CloseCode) {
        for kept in self.lock().drain(..) {
            close(&kept.phone.connection, code);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Kept>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Kept {
    fn is(&self, connection: &Connection) -> bool {
        self.phone.connection.stable_id() == connection.stable_id()
    }

    fn is_open(&self) -> bool {
        self.phone.connection.close_reason().is_none()
    }
}

/// Ends `connection` with `code`, and with no words: they would tell a stranger something.
pub(super) fn close(connection: &Connection, code: CloseCode) {
    connection.close(VarInt::from_u32(code.number()), b"");
}
