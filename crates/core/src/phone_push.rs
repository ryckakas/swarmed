//! Telling a paired phone that sessions wait, while its app is closed or locked (#874). The app drops
//! its connection as it is put away, so the host sends a push: an encrypted message that Google's push
//! service, the one that Android has, hands to the phone. What stands in one is in `push.rs` of
//! `swarmed-protocol`. All that is decided is decided here, and `swarmed-serve` sends it (`push/`).
//!
//! - **Off by default, and three settings have to be on:** `remote_access` and `remote_phone` too,
//!   without which no phone is paired that counts. This process has to keep house (`presence.rs`), so
//!   that one sends for a data directory. Settings that cannot be read are off. Agents cannot turn it
//!   on, not even by a proposal (`configure.rs`).
//! - **A phone has to register** ([`Core::phone_push_register`]): it says where it gets its pushes and
//!   what they are encrypted with. That is in its row of the store and goes with it, as the phone is
//!   revoked or unpairs itself. Turning `remote_push` off keeps it and sends nothing, so that turning
//!   it on again needs nothing on the phone.
//! - **A phone that is revoked is told so by one last push** (#876), so that its app forgets this host
//!   though it is closed. What that takes is kept apart from the phones that are paired, for seven days
//!   at most, and is good for nothing else: `phone_push/last.rs`.
//! - **A push says all that waits,** and is sent when that is something else than the phone was last
//!   told, also to take a notice away. What that is: `phone_push/waiting.rs`. When: `phone_push/due.rs`,
//!   and after a failure `phone_push/tries.rs`. Nothing goes to a phone that is connected, which sees
//!   it for itself.
//! - **While somebody uses this Mac, what is new waits** (#876): a Swarmed with a window shows it here
//!   already, and a phone that sounds beside it would only be a second one. Once this Mac is locked, or
//!   nobody has touched it for two minutes (`phone_push/at_mac.rs`), or no Swarmed has a window any more
//!   ([`Core::window_open`]), all that still waits goes in one push. What was answered by then was never
//!   told. What the phone shows and waits no more is taken away meanwhile. `remote_push_always` turns
//!   the waiting off. If any of it cannot be told, the push goes: one too many is better than one that
//!   never comes.
//! - **Nothing that was said is in it.** Names, a kind and a time, and as the title of a session that
//!   has none of its own the beginning of the user's first message.
//! - **It goes to Google's push service and nowhere else** (`phone_push/address.rs`), and nobody can
//!   read it there (`phone_push/sealing.rs`). Google learns that a phone has the app, that this Mac
//!   sends to it and when, and whether it is urgent (`phone_push/message.rs`).
//! - **What only the phone and this host may know** is its address, its key and its secret, and the
//!   host's own signing key (`phone_push/signing.rs`). None of them is in a log, an event, an error or
//!   a `Debug`, nor told to an agent or a page. Front ends hear of a phone only whether it gets
//!   notices, or that they stopped ([`PhonePush`]).
//! - **An address stops working** when the app is installed anew or Google drops it, and when the
//!   signing key is another. Nobody here can mend that: the phone registers again by itself, once its
//!   user opens the app. The list of devices says so until then. So the phone says which key its
//!   address is for, and one for another key than there is now is not taken.
//! - **A signing key that is there and cannot be used** is left as it is, and no other is made: the user
//!   may have it from a backup, and every address there is hangs on it. The list says what to do.
//! - **No clock of its own.** The time is given in ([`PhonePushTime`]), so that tests need not wait.

mod address;
mod at_mac;
mod due;
mod kept;
mod last;
mod message;
mod sealing;
mod sending;
mod signing;
mod tries;
mod waiting;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use swarmed_protocol::{PushRegistration, PushStanding};

pub(crate) use at_mac::AtMac;
pub(crate) use last::LastPush;
pub use message::PhonePushMessage;
pub(crate) use sending::Phones;
pub use tries::PHONE_PUSH_ANSWER_WITHIN;

use crate::error::{Error, Result};
use crate::pairing::hex;
use crate::{Core, KEY_BYTES, PhoneHostKey, Settings};
use signing::SigningKey;

/// How it stands with the notices of a phone app while it is closed or locked.
///
/// Nothing of where they go, which is told to no front end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhonePush {
    /// They are sent to it.
    On,
    /// They were, and cannot be any more until its user opens the app, which registers it again.
    Lost,
    /// They were, and cannot be to any phone: the file of the signing key is there and cannot be used.
    /// Opening the app does not help until the user has deleted it.
    UnusableKey,
}

/// A moment, by both clocks that count here.
#[derive(Debug, Clone, Copy)]
pub struct PhonePushTime {
    /// By the clock that nobody sets, for how long something lasts.
    ticks: Instant,
    /// In milliseconds since 1970, for what is written down.
    millis: i64,
}

impl PhonePushTime {
    /// This moment.
    #[must_use]
    pub fn now() -> Self {
        Self {
            ticks: Instant::now(),
            millis: jiff::Timestamp::now().as_millisecond(),
        }
    }

    /// The moment that is this much later.
    #[must_use]
    pub fn after(self, wait: Duration) -> Self {
        let millis = i64::try_from(wait.as_millis()).unwrap_or(i64::MAX);
        Self {
            ticks: self.ticks + wait,
            millis: self.millis.saturating_add(millis),
        }
    }

    /// In seconds since 1970, as everything is that the store has.
    const fn seconds(self) -> i64 {
        self.millis.div_euclid(1000)
    }
}

/// What [`Core::phone_push_next`] found.
#[derive(Debug, Default)]
pub struct PhonePushNext {
    /// The push to send now, if a phone is to be told anything.
    pub message: Option<PhonePushMessage>,
    /// When to ask again though nothing changed; none while only a change could bring one.
    pub ask_again: Option<Instant>,
}

/// What the push service said to a push.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhonePushAnswer {
    /// It answered.
    Status {
        /// The status of its answer.
        status: u16,
        /// How long it asked to wait before the next push (`Retry-After`).
        retry_after: Option<Duration>,
    },
    /// It was not reached, or its answer never came: whether it has the push is not known.
    None,
}

impl PhonePushAnswer {
    const fn retry_after(self) -> Option<Duration> {
        match self {
            Self::Status { retry_after, .. } => retry_after,
            Self::None => None,
        }
    }
}

/// Whether the user has all three settings on that notices on a phone need.
const fn wanted(settings: &Settings) -> bool {
    settings.remote_access && settings.remote_phone && settings.remote_push
}

impl Core {
    /// Whether pushes may be sent at all.
    fn phone_pushes_on(&self) -> bool {
        self.settings().is_ok_and(|settings| wanted(&settings))
    }

    /// Whether this process is the one that sends them, when any may be sent.
    fn phone_pushes_are_ours(&self) -> bool {
        self.house_here() && !self.phones_left()
    }

    /// Whether they may be sent, and by this process.
    fn phone_pushes_from_here(&self) -> bool {
        self.phone_pushes_are_ours() && self.phone_pushes_on()
    }

    /// How notices stand for the phone with this key, paired under the host key `under`, as it asks
    /// before it registers. While they are on it is told the public half of the signing key, which is
    /// made now if there is none ([`Error::PushKeyUnusable`] for one that is there and cannot be
    /// used). While they are off none is made and none is told.
    pub fn phone_push_standing(
        &self,
        under: &PhoneHostKey,
        key: &[u8; KEY_BYTES],
    ) -> Result<PushStanding> {
        let (on, path) = (self.phone_pushes_on(), self.paths.phone_push_key());
        let signer = if on {
            Some(SigningKey::read_or_made(&path)?)
        } else {
            // Whether it counts later is all that hangs on it now.
            SigningKey::read(&path).ok().flatten()
        };
        let mark = signer.as_ref().map(SigningKey::mark);
        Ok(PushStanding {
            on,
            key: signer.filter(|_| on).map(|key| key.public().clone()),
            registered: self.phone_push_of(under, key, mark.as_deref())? == Some(PhonePush::On),
        })
    }

    /// How the pushes of the phone with this key stand, by the mark of the signing key there is.
    fn phone_push_of(
        &self,
        under: &PhoneHostKey,
        key: &[u8; KEY_BYTES],
        signer: Option<&str>,
    ) -> Result<Option<PhonePush>> {
        let store = self.store();
        let Some(id) = store.push_phone(&hex(key), &under.hashed())? else {
            return Ok(None);
        };
        Ok(store.pushes_standing(signer)?.remove(&id))
    }

    /// Keeps where and how the phone with this key, paired under the host key `under`, gets its
    /// pushes, in place of what it said before. The same may be said again at will. One that leads
    /// elsewhere than before has the phone told anew what waits, once it is not connected.
    ///
    /// Refused with [`Error::PhonePushNotTaken`] for an address that is not one of Google's push
    /// service, and for a key that is none: neither is ever taken. And with what says that notices
    /// stand otherwise than the phone was told, so that it asks again: [`Error::PhonePushOff`] while
    /// they are off, and [`Error::PhonePushAnotherKey`] for an address that the phone got for another
    /// signing key than there is now. A phone that is not paired is noted nowhere, which is no error.
    ///
    /// Publishes [`DEVICES_CHANGED`](crate::DEVICES_CHANGED) when the phone had no notices before.
    pub fn phone_push_register(
        &self,
        under: &PhoneHostKey,
        key: &[u8; KEY_BYTES],
        to: &PushRegistration,
    ) -> Result<()> {
        if !self.phone_pushes_on() {
            return Err(Error::PhonePushOff);
        }
        let not_an_address = "it is not an address of Google's push service";
        address::taken(to.address.as_str()).ok_or(Error::PhonePushNotTaken(not_an_address))?;
        if !message::usable(&to.key)? {
            return Err(Error::PhonePushNotTaken("its key is not one"));
        }
        // Kept under a key that it is not for, the address would seem to work until Google had refused
        // it for long enough.
        let signer = SigningKey::read(&self.paths.phone_push_key())?;
        let signer = signer.filter(|signer| *signer.public() == to.signer);
        let signer = signer.ok_or(Error::PhonePushAnotherKey)?;
        self.phone_push_registers(under, key, to, &signer.mark())
    }

    fn phone_push_registers(
        &self,
        under: &PhoneHostKey,
        key: &[u8; KEY_BYTES],
        to: &PushRegistration,
        signer: &str,
    ) -> Result<()> {
        let before = self.phone_push_of(under, key, Some(signer))?;
        let id = self.store().push_phone(&hex(key), &under.hashed())?;
        let Some(id) = id else {
            return Ok(());
        };
        let leads = self.store().push_register(id, to, signer)?;
        self.phone_push_leads(id, leads);
        if before != Some(PhonePush::On) {
            self.paired_devices_changed();
        }
        Ok(())
    }

    /// Forgets where the phone with this key, paired under the host key `under`, gets its pushes, as
    /// its user turned them off there. Also while notices are off here. One that has none, or is not
    /// paired, is no error.
    ///
    /// Publishes [`DEVICES_CHANGED`](crate::DEVICES_CHANGED) when it had some.
    pub fn phone_push_end(&self, under: &PhoneHostKey, key: &[u8; KEY_BYTES]) -> Result<()> {
        // By no signing key, all that was ever registered is said to be something.
        let had = self.phone_push_of(under, key, None)?.is_some();
        let id = self.store().push_phone(&hex(key), &under.hashed())?;
        if let Some(id) = id.filter(|_| had) {
            self.store().push_end(id)?;
            self.paired_devices_changed();
        }
        Ok(())
    }

    /// Has front ends read the list of devices again if notices were off by the settings `before` and
    /// are on by those saved `now`, or the other way round, and the list says how they stand for any
    /// phone. While they are off by those saved now, nothing is kept of a revoked phone but its key.
    pub(crate) fn phone_pushes_turned(&self, before: &Settings, now: &Settings) {
        // Also if they were off before: that may be since somebody turned them off in the file.
        if !wanted(now) {
            self.phone_push_clear(PhonePushTime::now());
        }
        if wanted(before) == wanted(now) {
            return;
        }
        // By no signing key, as in `phone_push_end`.
        let said = self.store().pushes_standing(None);
        if said.is_ok_and(|said| !said.is_empty()) {
            self.paired_devices_changed();
        }
    }

    /// How the notices of each phone stand, by its id, for the list of devices: nothing of any phone
    /// while they are off.
    pub(crate) fn phone_pushes(&self) -> Result<HashMap<i64, PhonePush>> {
        if !self.phone_pushes_on() {
            return Ok(HashMap::new());
        }
        let signer = SigningKey::read(&self.paths.phone_push_key());
        let unusable = signer.is_err();
        let mark = signer.ok().flatten().map(|signer| signer.mark());
        let mut stand = self.store().pushes_standing(mark.as_deref())?;
        if unusable {
            let all = stand.values_mut();
            all.for_each(|push| *push = PhonePush::UnusableKey);
        }
        Ok(stand)
    }
}
