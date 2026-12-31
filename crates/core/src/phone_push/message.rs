//! A push that is ready to be sent: where to, with which headers, and the encrypted body.
//!
//! - **All of it is made here, and nothing is left to whoever sends it.** Who sends decides neither
//!   where it goes nor what the push service learns of it.
//! - **What the push service learns** is in the headers: that a phone has something to hear, whether
//!   that is urgent, how long it is to be kept for the phone, and which key signed it. Every body has
//!   the same length. A sample has the headers of any other urgent push.
//! - **The last push is kept for four weeks,** the longest there is, and every other for a day
//!   ([`About::kept_for`]). The others say what waits, which is soon out of date. The last one says that
//!   the phone is not paired any more, which stays true, and has to reach a phone that was off for days:
//!   until then the app keeps what it holds of this host. So the push service can tell it from the
//!   others.
//! - **What a phone's row holds is judged once more.** The database is a file, and what was put into
//!   it by hand must not be sent anywhere else, nor be encrypted for a key that is none.

use std::fmt;

use ring::error::Unspecified;
use ring::rand::SystemRandom;
use swarmed_protocol::{PushKey, PushSecret, SPOKEN, picked};
use url::Url;

use super::address;
use super::sealing::{fresh_salt, is_a_point, sealed};
use super::signing::{SigningKey, no_randomness};
use super::waiting::Told;
use crate::error::Result;

/// What a push is about, for whoever hears what came of it.
pub(super) enum About {
    /// This waits, and nothing else does.
    Waits(Vec<Told>),
    /// Nothing. The phone's user asked for a sample.
    Sample,
    /// The phone is not paired any more.
    NotPaired,
}

impl About {
    /// For how long, in seconds, the push service keeps it for a phone that is off or without a
    /// network: a day, after which what waits has changed anyway, or four weeks, which is as long as it
    /// keeps any.
    const fn kept_for(&self) -> u32 {
        const DAY: u32 = 24 * 60 * 60;
        match self {
            Self::Waits(_) | Self::Sample => DAY,
            Self::NotPaired => 4 * 7 * DAY,
        }
    }
}

/// A push for one phone, to be sent as it is.
///
/// Its `Debug` shows nothing of it: with the address anybody could find the phone.
pub struct PhonePushMessage {
    phone: i64,
    address: Url,
    headers: [(&'static str, String); 5],
    body: Vec<u8>,
    about: About,
}

impl PhonePushMessage {
    /// Where it goes, with `POST`: to the push service, and never by a redirect to anywhere else.
    #[must_use]
    pub const fn address(&self) -> &Url {
        &self.address
    }

    /// The names and values of its headers.
    pub fn headers(&self) -> impl Iterator<Item = (&'static str, &str)> {
        let headers = self.headers.iter();
        headers.map(|(name, value)| (*name, value.as_str()))
    }

    /// Its body, encrypted.
    #[must_use]
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// The phone it was for, by its id, its address, and what it was about.
    pub(super) fn sent(self) -> (i64, Url, About) {
        (self.phone, self.address, self.about)
    }
}

impl fmt::Debug for PhonePushMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PhonePushMessage(..)")
    }
}

/// Where a phone gets its pushes and what they are encrypted with, all of it seen to be what it
/// should.
pub(super) struct Recipient {
    address: Url,
    key: PushKey,
    secret: PushSecret,
}

impl Recipient {
    /// The recipient by the address, the key and the secret that a row holds, or none if any of them
    /// cannot be used.
    pub(super) fn of(address: &str, key: &str, secret: &str) -> Result<Option<Self>> {
        let parts = address::taken(address)
            .zip(PushKey::read(key))
            .zip(PushSecret::read(secret));
        let Some(((address, key), secret)) = parts else {
            return Ok(None);
        };
        let recipient = Self {
            address,
            key,
            secret,
        };
        Ok(usable(&recipient.key)?.then_some(recipient))
    }
}

/// Whether anything can be encrypted for this key.
pub(super) fn usable(key: &PushKey) -> Result<bool> {
    is_a_point(key, &SystemRandom::new()).map_err(|Unspecified| no_randomness())
}

/// The protocol number that a push is written for, to an app that `speaks` these: the newest that both
/// sides speak. An app that has none in common cannot read it. It says then that something waits, which
/// is right, or does nothing if it is the last push.
pub(super) fn number_for(speaks: &[u32]) -> u32 {
    let newest = SPOKEN.first().copied().unwrap_or_default();
    picked(SPOKEN, speaks).unwrap_or(newest)
}

/// What a push says, before it is encrypted.
pub(super) struct Content<'a> {
    pub(super) body: &'a [u8],
    /// Whether it is to wake a phone that sleeps.
    pub(super) urgent: bool,
    pub(super) about: About,
}

/// The push with this `content` for the phone with this id, signed with `signer` at `now`, in seconds
/// since 1970.
pub(super) fn made(
    phone: i64,
    to: Recipient,
    content: Content<'_>,
    signer: &SigningKey,
    now: i64,
) -> Result<PhonePushMessage> {
    let random = SystemRandom::new();
    let salt = fresh_salt(&random).map_err(|Unspecified| no_randomness())?;
    let body = sealed(content.body, &to.key, &to.secret, salt, &random)
        .map_err(|Unspecified| no_randomness())?;
    let origin = to.address.origin().ascii_serialization();
    let authorization = signer.authorization(&origin, now, &random)?;
    let urgency = if content.urgent { "high" } else { "normal" };
    Ok(PhonePushMessage {
        phone,
        address: to.address,
        headers: [
            ("TTL", content.about.kept_for().to_string()),
            ("Urgency", urgency.to_string()),
            ("Content-Encoding", "aes128gcm".to_string()),
            ("Content-Type", "application/octet-stream".to_string()),
            ("Authorization", authorization),
        ],
        body,
        about: content.about,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The salt, and the public key made for this push alone, as they stand at the start of its body.
    fn its_own(push: &PhonePushMessage) -> (&[u8], &[u8]) {
        let (header, _) = push.body().split_at(16 + 4 + 1 + 65);
        (&header[..16], &header[21..])
    }

    #[test]
    fn two_pushes_with_the_same_content_share_neither_salt_nor_key() {
        let dir = tempfile::tempdir().expect("temp dir");
        let signer = SigningKey::read_or_made(&dir.path().join("push.key")).expect("makes one");
        let push = || {
            let address = "https://fcm.googleapis.com/fcm/send/made-up";
            let to = Recipient {
                address: Url::parse(address).expect("an address"),
                // Any key on the curve will do for the phone's.
                key: signer.public().clone(),
                secret: PushSecret::new([1; 16]),
            };
            let content = Content {
                body: b"the same",
                urgent: true,
                about: About::Sample,
            };
            made(1, to, content, &signer, 1_800_000_000).expect("is made")
        };
        let (one, other) = (push(), push());
        let ((salt, key), (other_salt, other_key)) = (its_own(&one), its_own(&other));
        assert_ne!(salt, other_salt);
        assert_ne!(key, other_key);
    }
}
