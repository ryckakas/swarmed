//! How a message is laid out on a stream: its body's length, then the body.
//!
//! The head of a request or of an answer is a message too. What follows a head is in no frame: the
//! head names its length.
//!
//! The length is four bytes, the highest first. Reading and writing the stream is the caller's: it
//! reads [`PREFIX`] bytes, asks [`body_length`] what follows, and only then makes room for it.

use serde::Serialize;

/// How many bytes stand before a message's body and say its length.
pub const PREFIX: usize = 4;

/// The longest body a first message may have, in bytes.
///
/// It comes before the other side is known to be anyone's phone or host, and holds a version, a
/// few numbers and a fingerprint.
pub const FIRST_MESSAGE: usize = 4096;

/// The longest body a phone's claim on a pairing code may have, in bytes.
///
/// It is the only thing a caller that is not paired gets to say beside its answer, and holds a name
/// and a key.
pub const CLAIM: usize = 1024;

/// The longest word a host may say to a phone that is in, in bytes.
///
/// The longest there is, a list of [`MOST_RELAYS`](crate::MOST_RELAYS), takes less than 2 KB. The
/// rest is room: a phone gives up the stream at a word over its limit, and with it all that follow,
/// so a later version could never say a longer one to a phone of today.
pub const HOST_WORD: usize = 16 * 1024;

/// The longest head a request may have, in bytes: as much as the host takes of a browser's headers.
pub const REQUEST_HEAD: usize = 16 * 1024;

/// The longest head an answer may have, in bytes.
///
/// An MCP app names the origins it reaches. The policy it is shown under has them in several places,
/// which is about 60 KB at most, and the list of what it may connect to has each once more, which is
/// about 27 KB. Every other head has less than one.
pub const ANSWER_HEAD: usize = 96 * 1024;

/// A message longer than its limit, refused by its length alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a message of {length} bytes is longer than the {limit} allowed here")]
pub struct TooLong {
    /// The length its prefix names.
    pub length: usize,
    /// The longest it may be.
    pub limit: usize,
}

/// The length of the body that follows `prefix`, refused over `limit`.
pub fn body_length(prefix: [u8; PREFIX], limit: usize) -> Result<usize, TooLong> {
    // A length this machine cannot count to is over any limit.
    let length = usize::try_from(u32::from_be_bytes(prefix)).unwrap_or(usize::MAX);
    within(length, limit)
}

/// `body` with its length before it, refused over `limit`, as the other side would refuse it.
pub fn framed(body: &[u8], limit: usize) -> Result<Vec<u8>, TooLong> {
    let length = within(body.len(), limit)?;
    let prefix = u32::try_from(length).map_err(|_| TooLong { length, limit })?;
    Ok([&prefix.to_be_bytes(), body].concat())
}

/// `message` as JSON in a frame.
pub(crate) fn message(message: &impl Serialize, limit: usize) -> Result<Vec<u8>, TooLong> {
    // Text, numbers, and lists and maps of them always have a form in JSON.
    let body = serde_json::to_vec(message).unwrap_or_default();
    framed(&body, limit)
}

fn within(length: usize, limit: usize) -> Result<usize, TooLong> {
    if length > limit {
        return Err(TooLong { length, limit });
    }
    Ok(length)
}

#[cfg(test)]
mod tests {
    use super::{FIRST_MESSAGE, PREFIX, TooLong, body_length, framed};

    #[test]
    fn a_frame_is_the_length_and_then_the_body() {
        let frame = framed(b"hello", FIRST_MESSAGE).expect("a short body fits");
        assert_eq!(frame, b"\0\0\0\x05hello");
        assert_eq!(body_length([0, 0, 0, 5], FIRST_MESSAGE), Ok(5));
    }

    #[test]
    fn a_body_at_the_limit_fits_and_one_byte_more_is_refused_on_both_sides() {
        let limit = 8;
        let frame = framed(&[b'a'; 8], limit).expect("a body at the limit fits");
        assert_eq!(frame.len(), PREFIX + limit);
        assert_eq!(body_length([0, 0, 0, 8], limit), Ok(8));

        let too_long = Err(TooLong { length: 9, limit });
        assert_eq!(
            framed(&[b'a'; 9], limit),
            too_long.map(|_: usize| Vec::new())
        );
        assert_eq!(body_length([0, 0, 0, 9], limit), too_long);
    }

    #[test]
    fn the_longest_length_there_is_is_refused_by_its_prefix_alone() {
        assert!(body_length([0xff; PREFIX], FIRST_MESSAGE).is_err());
    }
}
