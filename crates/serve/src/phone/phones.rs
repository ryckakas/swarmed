//! The phones that are in: every connection of a paired phone, by the device it is, and which way
//! each goes (`way.rs`).
//!
//! **A phone that takes itself off the list is marked as leaving** ([`Leaving`]), from before its row
//! goes until it was told. A phone without a row is one nobody knows, so a check (`serving.rs`)
//! would cut it off with "try again" before it had its answer. The mark is on the key the phone
//! proved: a phone that was paired anew with this host has another one, and is another phone here.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use iroh::endpoint::{Connection, VarInt};
use swarmed_core::{KEY_BYTES, PhoneWay};
use swarmed_protocol::CloseCode;
use tokio::sync::watch;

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
    /// The keys of those that are leaving.
    leaving: watch::Sender<HashSet<[u8; KEY_BYTES]>>,
    of_one_phone: usize,
    in_all: usize,
}

impl Phones {
    pub(super) fn new(limits: &Limits) -> Self {
        Self {
            kept: Mutex::new(Vec::new()),
            leaving: watch::Sender::default(),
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

    /// Whether the phone with this key has a connection that is open.
    pub(super) fn is_in(&self, key: &[u8; KEY_BYTES]) -> bool {
        let its_own = |kept: &Kept| kept.phone.key == *key && kept.is_open();
        self.lock().iter().any(its_own)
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

    /// Marks `phone` as leaving, until what this gives is dropped. None if it is marked already.
    pub(super) fn leaves(self: &Arc<Self>, phone: &Phone) -> Option<Leaving> {
        let key = phone.key;
        let is_first = self.leaving.send_if_modified(|leaving| leaving.insert(key));
        is_first.then(|| Leaving {
            phones: Arc::clone(self),
            phone: phone.clone(),
            is_off: false,
        })
    }

    /// Whether the phone with this key is leaving. Then what its connections end with is for
    /// [`Leaving`] to say.
    pub(super) fn is_leaving(&self, key: &[u8; KEY_BYTES]) -> bool {
        self.leaving.borrow().contains(key)
    }

    /// Waits until no phone is leaving.
    pub(super) async fn none_leaves(&self) {
        let mut leaving = self.leaving.subscribe();
        // It fails only with what sends it gone, which this holds.
        let _none = leaving.wait_for(HashSet::is_empty).await;
    }

    /// Ends the connections of the phone with this key that `goes` says, as those of one that is
    /// not paired any more.
    fn end_of(&self, key: &[u8; KEY_BYTES], goes: impl Fn(&Kept) -> bool) {
        let mut kept = self.lock();
        for gone in kept.extract_if(.., |kept| kept.phone.key == *key && goes(kept)) {
            close(&gone.phone.connection, CloseCode::NotPaired);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Kept>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A phone that takes itself off the list, while it does.
///
/// Dropped once the phone is off, it ends the connection that asked, as one that is not paired any
/// more: so a phone that its answer did not reach learns it all the same. Dropped before that, it
/// leaves everything as it was.
pub(super) struct Leaving {
    phones: Arc<Phones>,
    /// By the connection that asked.
    phone: Phone,
    is_off: bool,
}

impl Leaving {
    /// The same phone, now that it is off the list. Its other connections end at once.
    pub(super) fn off(mut self) -> Self {
        self.is_off = true;
        let asked = &self.phone.connection;
        self.phones.end_of(&self.phone.key, |kept| !kept.is(asked));
        self
    }
}

impl Drop for Leaving {
    fn drop(&mut self) {
        // First, so that no check comes in between with a word of its own.
        if self.is_off {
            self.phones.end_of(&self.phone.key, |_| true);
        }
        let leaving = &self.phones.leaving;
        leaving.send_if_modified(|leaving| leaving.remove(&self.phone.key));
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
