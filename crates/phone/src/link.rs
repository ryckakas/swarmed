//! A connection to a host that welcomed the phone.

use std::fmt;
use std::sync::Arc;

use iroh::endpoint::{Connection, ConnectionError, VarInt};
use swarmed_protocol::{CloseCode, Welcome};
use tokio::sync::{Notify, watch};

use crate::answer::Room;
use crate::call::Limits;
use crate::words::Words;

/// A connection to a host that knows the phone, from its welcome to its end.
///
/// What is asked of the host goes over it: [`Link::ask`], [`Link::events`] and [`Link::came_of`]
/// (`asking.rs`).
///
/// Dropping it ends the connection, and so does dropping or closing its [`Phone`](crate::Phone).
/// So does calling [`Phone::reach`](crate::Phone::reach) again: a phone has one connection at a
/// time, since each begins at a relay and a new one would not beside an open one.
pub struct Link {
    pub(crate) connection: Connection,
    welcome: Welcome,
    number: u32,
    pub(crate) limits: Arc<Limits>,
    /// What the answers of its phone share while they come.
    pub(crate) room: Arc<Room>,
    /// That something that was asked over it waits long for its answer, for the one who keeps it.
    pub(crate) in_doubt: Notify,
    /// Where the host says more, until somebody listens. It is kept all the same: without it the
    /// host would hear that this phone takes no words.
    words: Option<Words>,
    /// Why it ended first. iroh's own word on that changes: as the endpoint shuts down, "the
    /// driver was dropped" takes the place of what ended the connection before.
    end: watch::Receiver<Option<Ended>>,
}

/// Why a [`Link`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// The host no longer knows the phone: it was revoked. The app forgets what it holds of it.
    NotPaired,
    /// The host stops answering phones for now. Another Swarmed on its data may take over within a
    /// few seconds, so it is worth reaching again at once.
    Going,
    /// The host ended it for another reason, one a newer host may have added among them.
    ByHost,
    /// The phone ended it, or called again.
    ByPhone,
    /// Nothing was heard any more: the network went, or the host sleeps or crashed.
    Lost,
}

impl Link {
    pub(crate) fn new(
        connection: Connection,
        welcome: Welcome,
        number: u32,
        (limits, room): (Arc<Limits>, Arc<Room>),
        words: Words,
    ) -> Self {
        let (ends, end) = watch::channel(None);
        let closed = connection.weak_handle().closed();
        tokio::spawn(async move {
            let ended = closed.await.map(|closed| ended_by(&closed.reason));
            ends.send_replace(Some(ended.unwrap_or(Ended::Lost)));
        });
        Self {
            connection,
            welcome,
            number,
            limits,
            room,
            in_doubt: Notify::new(),
            words: Some(words),
            end,
        }
    }

    /// iroh's own connection, so that a test can wait for the path it goes by.
    #[cfg(all(test, feature = "loopback"))]
    pub(crate) const fn connection(&self) -> &Connection {
        &self.connection
    }

    /// What the host said of itself: its version and its UI's fingerprint.
    #[must_use]
    pub const fn welcome(&self) -> &Welcome {
        &self.welcome
    }

    /// The protocol number the two go by.
    #[must_use]
    pub const fn number(&self) -> u32 {
        self.number
    }

    /// What the host says from its welcome on, for the one who listens.
    pub(crate) const fn words(&mut self) -> Option<Words> {
        self.words.take()
    }

    /// Waits for the connection to end, and says why.
    pub async fn ended(&self) -> Ended {
        let mut end = self.end.clone();
        let ended = end.wait_for(Option::is_some).await;
        ended.ok().and_then(|ended| *ended).unwrap_or(Ended::Lost)
    }

    /// Why the connection ended, or none while it stands.
    #[must_use]
    pub fn has_ended(&self) -> Option<Ended> {
        let first = *self.end.borrow();
        // What ended it this very moment is not noted yet.
        first.or_else(|| self.connection.close_reason().as_ref().map(ended_by))
    }

    /// Ends the connection.
    pub fn end(&self) {
        close(&self.connection, CloseCode::Done);
    }
}

/// iroh would end the connection only with the last of its streams, and somebody may still hold
/// the [`Events`](crate::Events) of this one.
impl Drop for Link {
    fn drop(&mut self) {
        self.end();
    }
}

impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Link")
            .field("welcome", &self.welcome)
            .field("number", &self.number)
            .finish_non_exhaustive()
    }
}

fn ended_by(error: &ConnectionError) -> Ended {
    match error {
        ConnectionError::LocallyClosed => Ended::ByPhone,
        ConnectionError::ApplicationClosed(_) => match closed_with(error) {
            Some(CloseCode::NotPaired) => Ended::NotPaired,
            Some(CloseCode::Going) => Ended::Going,
            _ => Ended::ByHost,
        },
        _ => Ended::Lost,
    }
}

/// The code the host closed the connection with, if it is one this version knows.
///
/// The app deletes its pairing for good at [`CloseCode::NotPaired`], and nothing here checks who says
/// it: iroh takes an application's close only once the host has proven its key, and no test of ours
/// holds that. So look at it again with each new major version of iroh (`process_early_payload` in
/// `noq-proto`).
pub(crate) fn closed_with(error: &ConnectionError) -> Option<CloseCode> {
    match error {
        ConnectionError::ApplicationClosed(close) => {
            CloseCode::from_number(close.error_code.into_inner())
        }
        _ => None,
    }
}

/// Closes `connection` with `code` alone: its reason in words stays empty, as the host's does.
pub(crate) fn close(connection: &Connection, code: CloseCode) {
    connection.close(VarInt::from_u32(code.number()), b"");
}
