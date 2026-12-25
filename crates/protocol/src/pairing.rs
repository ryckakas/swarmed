//! What a phone and a host say while the phone pairs, after [`Hello::Pair`](crate::Hello::Pair) and
//! the app's answer to it.
//!
//! 1. The phone calls with the key its code holds the seed of, and writes its [`Claim`] behind its
//!    answer: what it is called, and the key it goes by from now on. The host says one
//!    [`PairingWord`], and that call is over.
//! 2. Told to call again, the phone calls with its own key. The host says the number that both
//!    show, and once its user has said yes or no, or the time is over, the word that ends it.
//!
//! The second call is what proves that the phone has the key it claimed, so nobody can bring in
//! another's. Whoever has seen the code may still claim it first: that is what the number is for.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::first::Unreadable;
use crate::frame::{self, TooLong};
use crate::shown;

/// What a phone says of itself with the code's key.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claim {
    /// What the phone is called, for the host's user to know it by. It may be empty.
    #[serde(deserialize_with = "shown::name")]
    pub name: String,
    /// The public half of the phone's own key for this host. In JSON it is 64 hexadecimal digits in
    /// small letters.
    #[serde(with = "in_hex")]
    pub key: [u8; 32],
}

/// What a host says to a phone that pairs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "pairing", rename_all = "snake_case")]
pub enum PairingWord {
    /// The code is the phone's now: it is to call with its own key.
    CallAgain,
    /// The phone is paired already, and stays so. There is nothing to ask the user.
    Known {
        /// What the host is called.
        #[serde(deserialize_with = "shown::name")]
        host: String,
    },
    /// The host's user is being asked. The phone shows the same number, and waits.
    Number {
        /// The number both sides show, as the host writes it.
        #[serde(deserialize_with = "shown::number")]
        number: String,
        /// What the host is called.
        #[serde(deserialize_with = "shown::name")]
        host: String,
    },
    /// The user said yes: the phone is paired.
    Paired,
    /// Another phone has claimed the code.
    Used,
    /// The code's time is over, or the user's to answer.
    Expired,
    /// The user said no.
    Refused,
    /// The pairing was ended on the host before it was through.
    Ended,
    /// The host cannot say now.
    ///
    /// A word this version does not know is read as this one, and so is what is no word.
    #[serde(other)]
    TryAgain,
}

impl Claim {
    /// Reads a claim's body.
    pub fn read(body: &[u8]) -> Result<Self, Unreadable> {
        serde_json::from_slice(body).map_err(|_| Unreadable)
    }

    /// The claim as it goes onto the stream.
    pub fn framed(&self) -> Result<Vec<u8>, TooLong> {
        frame::message(self, frame::CLAIM)
    }
}

/// A phone's key is shown nowhere, not even its public half.
impl fmt::Debug for Claim {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Claim")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl PairingWord {
    /// Reads a word's body. What cannot be read counts as [`PairingWord::TryAgain`], as a word this
    /// version does not know does: nothing but the host's own word pairs a phone.
    #[must_use]
    pub fn read(body: &[u8]) -> Self {
        serde_json::from_slice(body).unwrap_or(Self::TryAgain)
    }

    /// The word as it goes onto the stream.
    pub fn framed(&self) -> Result<Vec<u8>, TooLong> {
        frame::message(self, frame::FIRST_MESSAGE)
    }
}

/// A key as hexadecimal digits, since JSON has no form for bytes.
mod in_hex {
    use data_encoding::HEXLOWER;
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(key: &[u8; 32], to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&HEXLOWER.encode(key))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<[u8; 32], D::Error> {
        let written = String::deserialize(from)?;
        let key = HEXLOWER.decode(written.as_bytes()).ok();
        // Without the text itself, which an error would carry to whoever prints it.
        key.and_then(|key| key.try_into().ok())
            .ok_or_else(|| Error::custom("not a key"))
    }
}
