//! Reading a request: its head, and the body behind it where something takes one.
//!
//! - **Nothing is taken for whole that is not.** iroh ends a stream that was dropped as if all of it
//!   had been written, so a body that is shorter than its head says is refused. What comes behind
//!   one that is as long is not read, as over HTTP.
//! - **What nobody reads is given back at once.** The bytes of all of a phone's requests share one
//!   window, so this is dropped before the answer begins, and with it whatever still comes.

use std::time::Duration;

use bytes::Bytes;
use hyper::StatusCode;
use iroh::endpoint::RecvStream;
use swarmed_protocol::{RequestHead, frame};
use tokio::time::timeout;

use super::limits::RequestLimits;
use super::room::{BodyRoom, Rooms};
use super::{Stop, refused};
use crate::server::{MAX_BODY_BYTES, too_large};

/// A request as it comes.
pub(super) struct Reading {
    from_app: RecvStream,
    limits: RequestLimits,
}

impl Reading {
    pub(super) const fn new(from_app: RecvStream, limits: RequestLimits) -> Self {
        Self { from_app, limits }
    }

    /// What is asked for.
    pub(super) async fn head(&mut self) -> Result<RequestHead, Stop> {
        let within = self.limits.head;
        let head = timeout(within, self.framed(within)).await;
        let head = head.map_err(|_| too_slow())??;
        RequestHead::read(&head).map_err(|_| unreadable())
    }

    /// The body, `length` bytes as the head says ([`taken`]), and the room it takes, which is to be
    /// held for as long as the body or what was made of it is.
    pub(super) async fn body(
        mut self,
        length: usize,
        rooms: &Rooms,
    ) -> Result<(Bytes, BodyRoom), Stop> {
        let room = timeout(self.limits.room, rooms.for_body(length)).await;
        let room = room.ok().flatten().ok_or_else(no_room)?;
        let RequestLimits {
            body, body_silence, ..
        } = self.limits;
        let body = timeout(body, self.bytes(length, body_silence)).await;
        let body = body.map_err(|_| too_slow())??;
        Ok((body.into(), room))
    }

    /// The body of a frame, no longer than a head may be.
    async fn framed(&mut self, silence: Duration) -> Result<Vec<u8>, Stop> {
        let prefix = self.bytes(frame::PREFIX, silence).await?;
        let prefix = prefix.try_into().map_err(|_| unreadable())?;
        let length = frame::body_length(prefix, frame::REQUEST_HEAD);
        self.bytes(length.map_err(|_| unreadable())?, silence).await
    }

    /// The next `length` bytes. They are copied out of what came: that may be kept in packets of
    /// which each brought a single byte.
    async fn bytes(&mut self, length: usize, silence: Duration) -> Result<Vec<u8>, Stop> {
        let mut bytes = Vec::with_capacity(length);
        while bytes.len() < length {
            let read = self.from_app.read_chunk(length - bytes.len());
            let read = timeout(silence, read).await.map_err(|_| too_slow())?;
            // An error: the phone took the request back, or its connection has ended.
            let piece = read.map_err(|_| Stop::Gone)?;
            bytes.extend_from_slice(&piece.ok_or_else(cut_off)?);
        }
        Ok(bytes)
    }
}

/// The length of a body that may come, by what its head says of it.
pub(super) fn taken(length: u64) -> Result<usize, Stop> {
    let length = usize::try_from(length).ok();
    let length = length.filter(|length| *length <= MAX_BODY_BYTES);
    Ok(length.ok_or_else(|| too_large(MAX_BODY_BYTES))?)
}

fn unreadable() -> Stop {
    let said = "This Swarmed cannot read what the phone app asked for.";
    refused(StatusCode::BAD_REQUEST, said)
}

fn cut_off() -> Stop {
    let said = "Not all of this arrived, so nothing was done.";
    refused(StatusCode::BAD_REQUEST, said)
}

fn too_slow() -> Stop {
    let said = "This took too long to arrive, so nothing was done.";
    refused(StatusCode::REQUEST_TIMEOUT, said)
}

fn no_room() -> Stop {
    let said = "The Mac is busy with other large requests from phones, so nothing was done. Try \
                again in a moment.";
    refused(StatusCode::SERVICE_UNAVAILABLE, said)
}
