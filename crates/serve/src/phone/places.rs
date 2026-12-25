//! Places for whoever calls, held until the host knows whose the connection is or it is gone.
//!
//! Anybody who learns the host's ID can call, and each call costs a handshake and some memory. So
//! all strangers together have a few places, and one more is refused before anything is done for
//! it. That alone would let strangers keep a paired phone out, by holding every place, so each
//! paired phone has places of its own too.
//!
//! **Only a caller through a relay gets one of those**, since only there is it known who calls
//! before the handshake: the relay had the caller prove its key, and names it. A phone looks for
//! the host at its relays, so that is how it comes. The name is taken for this and for nothing
//! else: who gets in is decided by the key the connection itself proves (`meeting.rs`). Should a
//! relay lie, it can fill the places of the phones it names, and those of strangers.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use iroh::endpoint::IncomingAddr;
use swarmed_core::KEY_BYTES;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::endpoint::Limits;

/// A place, free again once this is dropped.
pub(super) type Place = OwnedSemaphorePermit;

/// The places there are.
pub(super) struct Places {
    strangers: Arc<Semaphore>,
    /// How many places each paired phone has.
    each: usize,
    /// The places of the paired phones, by their keys.
    paired: Mutex<HashMap<[u8; KEY_BYTES], Arc<Semaphore>>>,
}

impl Places {
    pub(super) fn new(limits: &Limits) -> Self {
        Self {
            strangers: Arc::new(Semaphore::new(limits.strangers)),
            each: limits.named,
            paired: Mutex::new(HashMap::new()),
        }
    }

    /// Keeps places for the phones with these keys, and for no others. A phone that had some
    /// keeps them as they are, taken ones too.
    pub(super) fn keep_for(&self, keys: &HashSet<[u8; KEY_BYTES]>) {
        let mut paired = self.lock();
        paired.retain(|key, _| keys.contains(key));
        for key in keys {
            let places = || Arc::new(Semaphore::new(self.each));
            paired.entry(*key).or_insert_with(places);
        }
    }

    /// A place for whoever calls from `caller`, or none when those it may have are taken.
    pub(super) fn take(&self, caller: &IncomingAddr) -> Option<Place> {
        let own = self.own(caller);
        own.and_then(|places| places.try_acquire_owned().ok())
            .or_else(|| Arc::clone(&self.strangers).try_acquire_owned().ok())
    }

    /// The places of the paired phone the relay says is calling.
    fn own(&self, caller: &IncomingAddr) -> Option<Arc<Semaphore>> {
        let IncomingAddr::Relay { endpoint_id, .. } = caller else {
            return None;
        };
        self.lock().get(endpoint_id.as_bytes()).cloned()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<[u8; KEY_BYTES], Arc<Semaphore>>> {
        self.paired.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
