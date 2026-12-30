//! What the phone's last call opened, which ends before the next one goes out.
//!
//! A connection begins at a relay: a phone knows a host by its ID and its relays, and the host
//! takes no call that comes any other way. But as long as iroh holds a connection to the host and
//! has a path for it, it sends everything for that host by that path alone, the first packets of a
//! new call among them. Beside a connection that has become direct, a new call would so go straight
//! to the host and never be taken. The same holds when the host is long gone from there, which the
//! phone cannot know.
//!
//! iroh forgets the path as it lets go of the last connection to the host, and a phone has one at a
//! time. Being closed is not enough: iroh handles that a moment later, and a call that goes out in
//! between still takes the old path.

use std::time::Duration;

use iroh::endpoint::{Connection, PathEventStream, WeakConnectionHandle};
use swarmed_protocol::CloseCode;
use tokio::time::timeout;
use tokio_stream::StreamExt;

use crate::link;

/// The connection of a call, without keeping it alive: that is for its [`Link`](crate::Link).
pub(crate) struct Earlier {
    connection: WeakConnectionHandle,
    /// Ends in the same step in which iroh forgets the path, before it handles anything new.
    paths: PathEventStream,
}

impl Earlier {
    pub(crate) fn of(connection: &Connection) -> Self {
        Self {
            connection: connection.weak_handle(),
            paths: connection.path_events(),
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        let connection = self.connection.upgrade();
        connection.is_some_and(|connection| connection.close_reason().is_none())
    }

    /// Ends the connection if it is still open. Whoever holds its link hears so at once.
    pub(crate) fn close(&self) {
        if let Some(connection) = self.connection.upgrade() {
            link::close(&connection, CloseCode::Done);
        }
    }

    /// The same, and waits until iroh has let go of it.
    ///
    /// That takes no word from the host, so a dead network does not hold it up. The time limit is
    /// for what nobody foresaw: the next call then goes out all the same.
    pub(crate) async fn end(&mut self, within: Duration) {
        self.close();
        let _in_time = timeout(within, self.let_go()).await;
    }

    async fn let_go(&mut self) {
        while self.paths.next().await.is_some() {}
    }
}
