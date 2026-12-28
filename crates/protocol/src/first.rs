//! The first messages: the host's hello and the app's answer. Their shape never changes (see the
//! crate's comment), and `recorded/` holds each as it crosses.

use serde::{Deserialize, Deserializer, Serialize};

use crate::frame::{self, TooLong};
use crate::numbers::{SPOKEN, picked};
use crate::shown;

/// How many hexadecimal digits the fingerprint of a UI has.
const FINGERPRINT_LENGTH: usize = 64;

/// The first word on a connection, which the host says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "hello", rename_all = "snake_case")]
pub enum Hello {
    /// The host knows the phone.
    Welcome(Welcome),
    /// The phone may pair: it called with the key of a code that waits, or with its own after it
    /// claimed one. What the two say then is in `pairing.rs`.
    Pair(Numbers),
    /// The phone was paired once and is not any more: it was revoked. The app forgets what it holds
    /// of the host. A phone the host never knew gets no connection, and so no hello.
    NotPaired,
    /// The host cannot tell. The app keeps everything and asks again later.
    ///
    /// A kind this version does not know is read as this one.
    #[serde(other)]
    TryAgain,
}

/// What the host tells a phone it knows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    /// The host's Swarmed version, for a person to read.
    #[serde(deserialize_with = "shown::version")]
    pub version: String,
    /// The protocol numbers the host speaks.
    pub speaks: Vec<u32>,
    /// The fingerprint of the host's UI: 64 hexadecimal digits in small letters. None when its UI
    /// came without one, or when what came is no fingerprint.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "fingerprint"
    )]
    pub ui: Option<String>,
}

/// What the host tells a phone that pairs: enough to find out whether the two fit, and nothing of
/// the host yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Numbers {
    /// The host's Swarmed version, for a person to read.
    #[serde(deserialize_with = "shown::version")]
    pub version: String,
    /// The protocol numbers the host speaks.
    pub speaks: Vec<u32>,
}

/// What the app says back to a [`Welcome`] or to [`Numbers`], whether or not they fit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    /// The app's version, for a person to read.
    #[serde(deserialize_with = "shown::version")]
    pub version: String,
    /// The protocol numbers the app speaks.
    pub speaks: Vec<u32>,
    /// The number the app picked: the newest both know, or none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picked: Option<u32>,
}

/// A message that is not the one that is due: no JSON, or without a field it always has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the message could not be read")]
pub struct Unreadable;

impl Hello {
    /// Reads a hello's body. What cannot be read counts as [`Hello::TryAgain`], as a kind this
    /// version does not know does: nothing but the host's own word makes the app forget it.
    #[must_use]
    pub fn read(body: &[u8]) -> Self {
        // Serde would take the list `["not_paired"]` for the word too.
        if !body.trim_ascii_start().starts_with(b"{") {
            return Self::TryAgain;
        }
        serde_json::from_slice(body).unwrap_or(Self::TryAgain)
    }

    /// The hello as it goes onto the stream.
    pub fn framed(&self) -> Result<Vec<u8>, TooLong> {
        frame::message(self, frame::FIRST_MESSAGE)
    }
}

impl Welcome {
    /// The welcome of a host of this version, with the fingerprint of its UI if it has one.
    #[must_use]
    pub fn new(version: impl Into<String>, ui: Option<String>) -> Self {
        Self {
            version: version.into(),
            speaks: SPOKEN.to_vec(),
            ui,
        }
    }
}

impl Numbers {
    /// The numbers a host of this version speaks.
    #[must_use]
    pub fn new(version: impl Into<String>) -> Self {
        Self {
            version: version.into(),
            speaks: SPOKEN.to_vec(),
        }
    }
}

impl Answer {
    /// The answer of an app of this version to a host that speaks `host`.
    #[must_use]
    pub fn to(host: &[u32], version: impl Into<String>) -> Self {
        Self {
            version: version.into(),
            speaks: SPOKEN.to_vec(),
            picked: picked(SPOKEN, host),
        }
    }

    /// Reads an answer's body.
    pub fn read(body: &[u8]) -> Result<Self, Unreadable> {
        serde_json::from_slice(body).map_err(|_| Unreadable)
    }

    /// The answer as it goes onto the stream.
    pub fn framed(&self) -> Result<Vec<u8>, TooLong> {
        frame::message(self, frame::FIRST_MESSAGE)
    }

    /// The number the two go by from here on: the one the app picked, if this host speaks it.
    /// None means that the versions do not fit.
    #[must_use]
    pub fn agreed(&self) -> Option<u32> {
        self.picked.filter(|number| SPOKEN.contains(number))
    }
}

/// A fingerprint, or none for anything else: the app keeps a host's files under it.
fn fingerprint<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    let written = serde_json::Value::deserialize(from)?;
    Ok(written
        .as_str()
        .filter(|text| is_fingerprint(text))
        .map(String::from))
}

fn is_fingerprint(text: &str) -> bool {
    text.len() == FINGERPRINT_LENGTH
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}
