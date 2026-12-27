//! How much a phone that is in may ask for at once, and how long all of it may take.
//!
//! It is paired, so it may do what a paired browser may. The limits are for one that fell silent
//! halfway, for one whose app went wrong, and for one that somebody else holds now: none of them
//! can have this Mac keep more than this, or keep it longer.

use std::time::Duration;

use crate::events::LINES_KEPT;

/// Streams beyond those that can have a place: for the events, the look at the link, asking after
/// presses, and what waits for a place (`room.rs`).
///
/// A phone may know of up to an eighth of all its streams fewer, which is three of 24: iroh tells it of
/// those that are free again only once there are more than that. They add up to no more, since the next
/// one brings them all.
const STREAMS_WITHOUT_A_PLACE: usize = 8;

const KB: usize = 1024;
const MB: usize = 1024 * KB;

/// What one request, one phone and all phones together may take.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RequestLimits {
    /// Requests of one connection at once that take a place (`room.rs`). One more waits, before
    /// its body is read.
    pub(crate) of_connection: usize,
    /// The same of one phone, over all its connections and what still runs from ended ones.
    pub(crate) of_phone: usize,
    /// The same of all phones together.
    pub(crate) in_all: usize,
    /// How many bytes a connection may have on their way to the host at once, read or not.
    pub(crate) window: u32,
    /// The same for one stream, so that a body that waits for room, unread, leaves the others some
    /// of the connection's.
    pub(crate) stream_window: u32,
    /// How many bytes to a phone may be on their way at once, over all streams of a connection.
    pub(crate) send_window: u32,
    /// How long a request's head has to come whole.
    pub(crate) head: Duration,
    /// How long a body may bring nothing.
    pub(crate) body_silence: Duration,
    /// How long a body has to come whole.
    pub(crate) body: Duration,
    /// Bytes of bodies that are held at once for one phone, by the lengths their heads name, until
    /// what was asked for is done.
    pub(crate) bodies_of_phone: usize,
    /// The same for all phones together.
    pub(crate) bodies_in_all: usize,
    /// The longest body that needs no room: it is let past those that wait. There are never more of
    /// them than places.
    pub(crate) small_body: usize,
    /// How long a request waits for a place, and its body for room.
    pub(crate) room: Duration,
    /// How long nothing of an answer may be taken.
    pub(crate) answer_silence: Duration,
    /// How long an answer may take in all: the host holds it meanwhile, however steadily a little
    /// of it is taken.
    pub(crate) answer: Duration,
    /// Lines of events that wait for a slow phone, before the core's events wait for the stream.
    /// Then they lag, and the phone is told so.
    pub(crate) lines: usize,
    /// How long nothing of the events may be taken: three pings.
    pub(crate) events_silence: Duration,
}

impl Default for RequestLimits {
    fn default() -> Self {
        Self {
            of_connection: 16,
            of_phone: 16,
            in_all: 48,
            window: 1024 * 1024,
            stream_window: 256 * 1024,
            send_window: 1024 * 1024,
            head: Duration::from_secs(10),
            body_silence: Duration::from_secs(10),
            body: Duration::from_mins(2),
            bodies_of_phone: 16 * MB,
            bodies_in_all: 32 * MB,
            small_body: 64 * KB,
            room: Duration::from_secs(10),
            answer_silence: Duration::from_secs(30),
            answer: Duration::from_mins(10),
            lines: LINES_KEPT,
            events_silence: Duration::from_secs(45),
        }
    }
}

impl RequestLimits {
    /// How many streams a connection may have open.
    pub(super) fn streams(&self) -> u32 {
        u32::try_from(self.of_connection + STREAMS_WITHOUT_A_PLACE).unwrap_or(u32::MAX)
    }
}
