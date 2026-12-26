//! Who may call, decided before a call is answered.
//!
//! - **A stranger never becomes a connection.** Its call is refused, so that it learns nothing of
//!   this Mac and costs it no handshake. Swarmed says no word to it, not even "not paired".
//! - **The relay names the caller** before the handshake, and that is what this goes by. It lets
//!   nobody in: the connection has to prove the same key, which is then looked up (`meeting.rs`).
//! - **A paired phone is known from memory** (`places.rs`), by keys that were read before the first
//!   call was taken. So while the store cannot be read, or the host key is away, it is not refused,
//!   but hears "try again".
//! - **Any other key is looked up while its call waits.** It may be a phone that another Swarmed on
//!   the data paired seconds ago, which gets in. It may be one the user revoked, which has to hear
//!   that. It may be the key of a pairing code that waits, or of the phone that claimed one, which
//!   are met in `pairing.rs`. Everybody else is refused, also while a code waits, and so is a caller
//!   that cannot be looked up.
//! - **There are few looks at once.** Each takes one of the shared places, and a refused caller
//!   keeps its place for a moment longer (`Limits::refused`). Nobody who holds none is looked up.

use std::time::Duration;

use iroh::EndpointId;
use swarmed_core::PhoneCaller;

use super::places::Place;
use super::serving::Host;

impl Host {
    /// How long the caller the relay names has for its handshake, or none if it is refused.
    pub(super) async fn admits(&self, named: &EndpointId, place: &Place) -> Option<Duration> {
        if place.paired {
            return Some(self.limits.meeting);
        }
        let core = self.core.upgrade()?;
        let (under, key) = (self.key.clone(), *named.as_bytes());
        let looked = tokio::task::spawn_blocking(move || core.phone_caller(&under, &key));
        match looked.await.ok()?.ok()? {
            PhoneCaller::Paired => {
                // So that it has places of its own from now on.
                self.check_wanted.notify_one();
                Some(self.limits.meeting)
            }
            PhoneCaller::Code | PhoneCaller::Asking | PhoneCaller::Revoked => {
                Some(self.limits.handshake)
            }
            PhoneCaller::Unknown => None,
        }
    }
}
