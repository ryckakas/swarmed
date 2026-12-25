//! Places for whoever calls, held until the host knows whose the connection is or it is gone.
//!
//! Anybody who learns the host's ID can call, and each call costs a handshake and some memory. So
//! all strangers together have a few places, and one more is refused before anything is done for
//! it. That alone would let strangers keep a paired phone out, by holding every place, so each
//! paired phone has places of its own too. Who has one of those also has longer to finish its
//! handshake: a paired phone may be on a slow network, and it keeps out nobody but itself.
//!
//! **Whose a place is goes by the relay's word.** Every connection begins at a relay
//! (`serving.rs`), which had the caller prove its key and names it before the handshake. The name
//! is taken for this and for nothing else: who gets in is decided by the key the connection itself
//! proves (`meeting.rs`). Should a relay lie, it can fill the places of the phones it names, and
//! those of strangers.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use iroh::EndpointId;
use swarmed_core::KEY_BYTES;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::endpoint::Limits;

/// A place, free again once this is dropped.
pub(super) struct Place {
    /// How long whoever has it may take to finish its handshake.
    pub(super) handshake: Duration,
    _held: OwnedSemaphorePermit,
}

/// The places there are.
pub(super) struct Places {
    strangers: Arc<Semaphore>,
    /// The places of the paired phones, by their keys.
    paired: Mutex<HashMap<[u8; KEY_BYTES], Arc<Semaphore>>>,
    limits: Limits,
}

impl Places {
    pub(super) fn new(limits: &Limits) -> Self {
        Self {
            strangers: Arc::new(Semaphore::new(limits.strangers)),
            paired: Mutex::new(HashMap::new()),
            limits: *limits,
        }
    }

    /// Keeps places for the phones with these keys, and for no others. A phone that had some
    /// keeps them as they are, taken ones too.
    pub(super) fn keep_for(&self, keys: &HashSet<[u8; KEY_BYTES]>) {
        let mut paired = self.lock();
        paired.retain(|key, _| keys.contains(key));
        for key in keys {
            let places = || Arc::new(Semaphore::new(self.limits.named));
            paired.entry(*key).or_insert_with(places);
        }
    }

    /// A place for the caller the relay names, or none when those it may have are taken.
    pub(super) fn take(&self, caller: &EndpointId) -> Option<Place> {
        let own = self.lock().get(caller.as_bytes()).cloned();
        own.and_then(|places| place(places, self.limits.meeting))
            .or_else(|| place(Arc::clone(&self.strangers), self.limits.handshake))
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<[u8; KEY_BYTES], Arc<Semaphore>>> {
        self.paired.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One of `places`, for a caller that may take as long as `handshake` over its own.
fn place(places: Arc<Semaphore>, handshake: Duration) -> Option<Place> {
    let held = places.try_acquire_owned().ok()?;
    Some(Place {
        handshake,
        _held: held,
    })
}
