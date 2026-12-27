//! What a host says to the phone once it is in, on the stream of the first messages.
//!
//! - **Only a link that is kept listens** (`kept.rs`), and only to the host at its own end, which has
//!   proven by its key that it is the paired one.
//! - **What a host says is data all the same.** It names relays, and `host.rs` decides which of them
//!   the phone would connect to.
//! - **Nothing it says or leaves out ends the link.** A word nobody knows is skipped. After one that
//!   is too long or cut short nobody can tell where the next begins, so then the phone listens no
//!   more, and the host's next word tells it so by failing.

use iroh::endpoint::RecvStream;
use swarmed_protocol::{HostWord, frame};

use crate::call::body;

/// The stream on which a host that welcomed the phone says more.
pub(crate) struct Words(RecvStream);

impl Words {
    pub(crate) const fn on(from_host: RecvStream) -> Self {
        Self(from_host)
    }

    /// The next word, or none once there is no other: the stream has ended, or cannot be read on.
    ///
    /// Who gives this up halfway cannot ask again, since a part of the word may be read by then.
    pub(crate) async fn next(&mut self) -> Option<HostWord> {
        let body = body(&mut self.0, frame::HOST_WORD).await.ok()??;
        Some(HostWord::read(&body))
    }
}
