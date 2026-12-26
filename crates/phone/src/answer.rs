//! What a host answers, whole and unpacked.
//!
//! **What an answer may hold is counted while it comes and while it is unpacked,** never after: a
//! few packed bytes can unpack to more than a phone has room for.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Write};

use flate2::write::GzDecoder;
use swarmed_protocol::Coding;

use crate::asking::Broken;

/// What a host answered to a [`Request`](crate::Request). A refusal is an answer too: its status
/// says so, and its body why, in words for the user.
#[derive(Clone, PartialEq, Eq)]
pub struct Answer {
    /// How it went, by HTTP's numbers.
    pub status: u16,
    /// The headers the page is to have with it.
    pub headers: BTreeMap<String, String>,
    /// The body, unpacked.
    pub body: Vec<u8>,
}

impl Answer {
    /// The answer a press got when it was done, from the two parts of
    /// [`CameOf::Done`](crate::CameOf::Done): `answer` is JSON.
    #[must_use]
    pub fn kept(status: u16, answer: &impl fmt::Display) -> Self {
        Self {
            status,
            headers: BTreeMap::from([("Content-Type".into(), "application/json".into())]),
            body: answer.to_string().into_bytes(),
        }
    }
}

/// Without the body and the headers, which are the user's.
impl fmt::Debug for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Answer")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

/// A body as it comes in.
pub(crate) enum Body {
    Plain(Room),
    Packed(Box<GzDecoder<Room>>),
}

/// Where the bytes of a body go, as long as there is room.
pub(crate) struct Room {
    held: Vec<u8>,
    most: usize,
    /// Whether there was more than fits.
    over: bool,
}

impl Body {
    /// An empty body, packed as `coding` says, which takes at most `most` bytes unpacked.
    pub(crate) fn new(coding: Option<Coding>, most: usize) -> Self {
        let room = Room {
            held: Vec::new(),
            most,
            over: false,
        };
        match coding {
            None => Self::Plain(room),
            Some(Coding::Gzip) => Self::Packed(Box::new(GzDecoder::new(room))),
        }
    }

    /// Takes the next bytes as they crossed.
    pub(crate) fn takes(&mut self, bytes: &[u8]) -> Result<(), Broken> {
        let taken = match self {
            Self::Plain(room) => room.write_all(bytes),
            Self::Packed(packed) => packed.write_all(bytes),
        };
        taken.map_err(|_| self.wrong())
    }

    /// The whole body, once every byte came.
    pub(crate) fn whole(mut self) -> Result<Vec<u8>, Broken> {
        if let Self::Packed(packed) = &mut self
            && packed.try_finish().is_err()
        {
            return Err(self.wrong());
        }
        let room = match &mut self {
            Self::Plain(room) => room,
            Self::Packed(packed) => packed.get_mut(),
        };
        Ok(std::mem::take(&mut room.held))
    }

    /// What was wrong with bytes that were not taken.
    fn wrong(&self) -> Broken {
        let room = match self {
            Self::Plain(room) => room,
            Self::Packed(packed) => packed.get_ref(),
        };
        if room.over {
            Broken::TooLarge
        } else {
            Broken::NotUnderstood
        }
    }
}

impl Write for Room {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.most - self.held.len() {
            self.over = true;
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.held.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::Compression;
    use flate2::write::GzEncoder;
    use swarmed_protocol::Coding;

    use super::Body;
    use crate::asking::Broken;

    fn packed(bytes: &[u8]) -> Vec<u8> {
        let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
        gzip.write_all(bytes).expect("room in memory");
        gzip.finish().expect("room in memory")
    }

    /// What `bytes` unpack to when they come `at_once` by `at_once`.
    fn unpacked(bytes: &[u8], at_once: usize, most: usize) -> Result<Vec<u8>, Broken> {
        let mut body = Body::new(Some(Coding::Gzip), most);
        for piece in bytes.chunks(at_once) {
            body.takes(piece)?;
        }
        body.whole()
    }

    #[test]
    fn a_packed_body_is_unpacked_however_it_comes_in_pieces() {
        let text = b"Go on, and on, and on. ".repeat(500);
        let gzip = packed(&text);
        for at_once in [1, 7, 8, 9, gzip.len()] {
            assert_eq!(
                unpacked(&gzip, at_once, text.len()),
                Ok(text.clone()),
                "{at_once}"
            );
        }
        assert_eq!(unpacked(&packed(b""), 3, 0), Ok(Vec::new()));
    }

    #[test]
    fn a_body_over_the_limit_is_given_up_as_it_goes_over() {
        let most = 100_000;
        let small = packed(&vec![0; 200 * most]);
        assert!(small.len() < most, "{} bytes", small.len());
        assert_eq!(unpacked(&small, 64, most), Err(Broken::TooLarge));

        let mut plain = Body::new(None, 4);
        assert_eq!(plain.takes(b"four"), Ok(()));
        assert_eq!(plain.takes(b"!"), Err(Broken::TooLarge));
    }

    #[test]
    fn a_packed_body_that_is_damaged_is_none() {
        let gzip = packed(&b"Go on. ".repeat(100));
        let mut other = gzip.clone();
        let sum = other.len() - 8;
        other[sum] ^= 1;
        assert_eq!(unpacked(&other, 16, 4096), Err(Broken::NotUnderstood));
        for length in 0..gzip.len() {
            let short = unpacked(&gzip[..length], 16, 4096);
            assert_eq!(short, Err(Broken::NotUnderstood), "{length}");
        }
        let more = [gzip.as_slice(), b"more"].concat();
        assert_eq!(unpacked(&more, 16, 4096), Err(Broken::NotUnderstood));
        assert_eq!(unpacked(b"plain", 16, 4096), Err(Broken::NotUnderstood));
    }
}
