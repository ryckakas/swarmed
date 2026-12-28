//! What a host answers, whole and unpacked.
//!
//! **What an answer may hold is counted while it comes and while it is unpacked,** never after: a
//! few packed bytes can unpack to more than a phone has room for. So can several answers together of
//! which each alone would fit, and the page asks for many things at once. So all answers of one phone
//! that are on their way share one [`Room`], and one that finds it full is given up. Its bytes are
//! given back as it is handed over, or given up: from then on they are the app's.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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

/// The room that all answers of one phone have together while they come.
pub(crate) struct Room {
    most: usize,
    taken: AtomicUsize,
    /// The most that was ever taken at one moment. A test that only looks at `taken` now and then
    /// misses what comes and is handed over within one turn of another task.
    #[cfg(test)]
    peak: AtomicUsize,
}

impl Room {
    pub(crate) const fn of(most: usize) -> Self {
        Self {
            most,
            taken: AtomicUsize::new(0),
            #[cfg(test)]
            peak: AtomicUsize::new(0),
        }
    }

    /// Takes room for `bytes` more, or says that there is none.
    fn takes(&self, bytes: usize) -> bool {
        let fits = |taken: usize| {
            let taken = taken.checked_add(bytes)?;
            (taken <= self.most).then_some(taken)
        };
        let before = self
            .taken
            .try_update(Ordering::Relaxed, Ordering::Relaxed, fits);
        #[cfg(test)]
        if let Ok(before) = before {
            self.peak.fetch_max(before + bytes, Ordering::Relaxed);
        }
        before.is_ok()
    }

    #[cfg(test)]
    pub(crate) fn taken(&self) -> usize {
        self.taken.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    pub(crate) fn peak(&self) -> usize {
        self.peak.load(Ordering::Relaxed)
    }

    fn gives_back(&self, bytes: usize) {
        self.taken.fetch_sub(bytes, Ordering::Relaxed);
    }
}

/// A body as it comes in.
pub(crate) enum Body {
    Plain(Held),
    Packed(Box<GzDecoder<Held>>),
}

/// Where the bytes of a body go, as long as there is room.
pub(crate) struct Held {
    bytes: Vec<u8>,
    /// How many this body may have.
    most: usize,
    /// What it shares with the others, and how much of that it has taken.
    room: Arc<Room>,
    taken: usize,
    /// Whether there was more than fits.
    over: bool,
}

/// However the body ended: it is handed over, or nobody wants it.
impl Drop for Held {
    fn drop(&mut self) {
        self.room.gives_back(self.taken);
    }
}

impl Body {
    /// An empty body, packed as `coding` says, which takes at most `most` bytes unpacked, and no
    /// more than there is `room`.
    pub(crate) fn new(coding: Option<Coding>, most: usize, room: Arc<Room>) -> Self {
        let held = Held {
            bytes: Vec::new(),
            most,
            room,
            taken: 0,
            over: false,
        };
        match coding {
            None => Self::Plain(held),
            Some(Coding::Gzip) => Self::Packed(Box::new(GzDecoder::new(held))),
        }
    }

    /// Takes the next bytes as they crossed.
    pub(crate) fn takes(&mut self, bytes: &[u8]) -> Result<(), Broken> {
        let taken = match self {
            Self::Plain(held) => held.write_all(bytes),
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
        let held = match &mut self {
            Self::Plain(held) => held,
            Self::Packed(packed) => packed.get_mut(),
        };
        Ok(std::mem::take(&mut held.bytes))
    }

    /// What was wrong with bytes that were not taken.
    fn wrong(&self) -> Broken {
        let held = match self {
            Self::Plain(held) => held,
            Self::Packed(packed) => packed.get_ref(),
        };
        if held.over {
            Broken::TooLarge
        } else {
            Broken::NotUnderstood
        }
    }
}

impl Write for Held {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.most - self.bytes.len() || !self.room.takes(bytes.len()) {
            self.over = true;
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.taken += bytes.len();
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::Arc;

    use flate2::Compression;
    use flate2::write::GzEncoder;
    use swarmed_protocol::Coding;

    use super::{Body, Room};
    use crate::asking::Broken;

    fn packed(bytes: &[u8]) -> Vec<u8> {
        let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
        gzip.write_all(bytes).expect("room in memory");
        gzip.finish().expect("room in memory")
    }

    /// Room for whatever a test has come.
    fn room() -> Arc<Room> {
        Arc::new(Room::of(usize::MAX))
    }

    /// What `bytes` unpack to when they come `at_once` by `at_once`.
    fn unpacked(bytes: &[u8], at_once: usize, most: usize) -> Result<Vec<u8>, Broken> {
        let mut body = Body::new(Some(Coding::Gzip), most, room());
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

        let mut plain = Body::new(None, 4, room());
        assert_eq!(plain.takes(b"four"), Ok(()));
        assert_eq!(plain.takes(b"!"), Err(Broken::TooLarge));
    }

    #[test]
    fn bodies_that_come_together_share_one_room_and_give_it_back_as_they_end() {
        const MOST: usize = 1_000_000;
        let (most, less) = (vec![b' '; MOST], vec![b' '; MOST / 10 * 6]);
        let room = Arc::new(Room::of(MOST));
        let body = |coding| Body::new(coding, MOST, Arc::clone(&room));
        let (mut plain, mut packs) = (body(None), body(Some(Coding::Gzip)));
        assert_eq!(plain.takes(&less), Ok(()));
        // It would fit alone. It holds what it has until it is given up.
        assert_eq!(packs.takes(&packed(&less)), Err(Broken::TooLarge));
        let both = room.taken();
        assert!((less.len() + 1..=MOST).contains(&both));
        drop(packs);
        assert_eq!((room.taken(), room.peak()), (less.len(), both));

        let mut fits = body(Some(Coding::Gzip));
        let rest = &most[less.len()..];
        assert_eq!(fits.takes(&packed(rest)), Ok(()));
        assert_eq!(fits.whole().as_deref(), Ok(rest));
        assert_eq!(room.taken(), less.len(), "what is handed over is the app's");
        assert_eq!(plain.takes(rest), Ok(()));
        assert_eq!(plain.whole(), Ok(most));
        assert_eq!((room.taken(), room.peak()), (0, MOST));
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
