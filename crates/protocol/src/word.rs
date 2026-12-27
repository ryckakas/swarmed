//! What a host says to a phone that is in, whenever there is something to say.
//!
//! - **It stands on the stream of the first messages,** behind the welcome: the host keeps its side
//!   of that stream open for as long as the phone is connected, and writes a frame for each word.
//!   So a word needs no second stream that only the host could open. An app from before there were
//!   words drops the stream once it has answered: the host's write fails, and nothing else happens.
//! - **A host that quits says so by the connection's end,** [`CloseCode::Going`], and by no word: one
//!   written right before the end can be lost with it.
//!
//! [`CloseCode::Going`]: crate::CloseCode::Going

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::frame::{self, TooLong};

/// The most relays a host names, in its pairing code and by [`HostWord::Relays`].
///
/// A phone takes no more, so that a host cannot have it call at any number of addresses. The host
/// keeps to it too: it never names one that the phone would leave out. With as many of
/// [`RELAY_LENGTH`] each, a pairing code still fits into a QR code.
pub const MOST_RELAYS: usize = 8;

/// The longest address a relay may have, in bytes, as [`MOST_RELAYS`] says.
pub const RELAY_LENGTH: usize = 200;

/// What a host says to a phone it has welcomed.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "word", rename_all = "snake_case")]
pub enum HostWord {
    /// Where the phone finds the host from now on, in place of every relay it knew.
    Relays {
        /// The addresses of the relays the host may be connected to. They are as the host wrote
        /// them: which of them can be used is for the phone to see. An empty list is no reason to
        /// forget those it has.
        #[serde(deserialize_with = "texts")]
        relays: Vec<String>,
    },
    /// Something this version does not know, or cannot read. The phone skips it.
    #[serde(other)]
    Unknown,
}

impl HostWord {
    /// Reads a word's body. What cannot be read counts as [`HostWord::Unknown`].
    #[must_use]
    pub fn read(body: &[u8]) -> Self {
        serde_json::from_slice(body).unwrap_or(Self::Unknown)
    }

    /// The word as it goes onto the stream.
    pub fn framed(&self) -> Result<Vec<u8>, TooLong> {
        frame::message(self, frame::HOST_WORD)
    }
}

/// A relay's address may be of the user's own network, so it is shown nowhere.
impl fmt::Debug for HostWord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Relays { .. } => f.debug_struct("Relays").finish_non_exhaustive(),
            Self::Unknown => f.write_str("Unknown"),
        }
    }
}

/// The texts of a list. What else stands in it is skipped, so that it costs only itself.
fn texts<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<String>, D::Error> {
    let written = Vec::<Value>::deserialize(from)?;
    Ok(written
        .iter()
        .filter_map(Value::as_str)
        .map(String::from)
        .collect())
}
