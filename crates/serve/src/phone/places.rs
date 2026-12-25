//! Places for whoever calls, held until the host knows whose the connection is or it is gone.
//!
//! Anybody who learns the host's ID can call, and each call costs a look into the store at least
//! (`door.rs`). So all callers together share a few places, and one more is refused before anything
//! is done for it. That alone would let strangers keep a paired phone out, by holding every place,
//! so each paired phone has places of its own too.
//!
//! **Whose a place is goes by the relay's word.** Every connection begins at a relay
//! (`serving.rs`), which had the caller prove its key and names it before the handshake. The
//! connection has to prove the same key after it (`meeting.rs`), and only that lets anyone in.
//! Should a relay lie, it can fill the places of the phones it names, and the shared ones.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use iroh::EndpointId;
use swarmed_core::KEY_BYTES;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::endpoint::Limits;

/// A place, free again once this is dropped.
pub(super) struct Place {
    /// Whether the caller is a paired phone, as far as the last check knew.
    pub(super) paired: bool,
    _held: OwnedSemaphorePermit,
}

/// The places there are.
pub(super) struct Places {
    shared: Arc<Semaphore>,
    /// How many places each paired phone has of its own.
    each: usize,
    /// The places of the paired phones, by their keys.
    paired: Mutex<HashMap<[u8; KEY_BYTES], Arc<Semaphore>>>,
}

impl Places {
    /// The places there are for a start, with those of the phones with these keys.
    pub(super) fn new(limits: &Limits, keys: &HashSet<[u8; KEY_BYTES]>) -> Self {
        let places = Self {
            shared: Arc::new(Semaphore::new(limits.shared)),
            each: limits.named,
            paired: Mutex::new(HashMap::new()),
        };
        places.keep_for(keys);
        places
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

    /// A place for the caller the relay names, or none when those it may have are taken.
    pub(super) fn take(&self, caller: &EndpointId) -> Option<Place> {
        let own = self.lock().get(caller.as_bytes()).cloned();
        let paired = own.is_some();
        let held = own
            .and_then(|places| places.try_acquire_owned().ok())
            .or_else(|| Arc::clone(&self.shared).try_acquire_owned().ok())?;
        Some(Place {
            paired,
            _held: held,
        })
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<[u8; KEY_BYTES], Arc<Semaphore>>> {
        self.paired.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
