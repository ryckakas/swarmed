//! The phone's door to agents' documents: views and MCP apps (`views.rs`).
//!
//! - **Nothing here can run a command.** What comes to this door is an id, and all there is to look
//!   it up in is the documents that were handed to this very phone ([`Own`]). That reads them from
//!   the core, keeps it to itself and gives out nothing but documents. There is no desk here and no
//!   table of commands.
//! - **The rules are those of the views port:** an origin of its own for each document, its own
//!   policy, and a frame of the UI's page alone, which on a phone has [`PAGE_ADDRESS`].
//! - **Every answer has the second header too,** as there: what the document may connect to, and
//!   nothing in all that is no document ([`refused`]).

use swarmed_core::{DocumentPolicy, NO_CONNECTIONS};
use swarmed_protocol::PAGE_ADDRESS;

use super::answering::{Reply, fits_a_header, nothing_here};
use crate::table::Refusal;
use crate::views::{CONNECTION_ALLOWLIST, Own};

/// The document at `path`, a slash and the id it was handed out under.
pub(super) async fn given(documents: Own<'_>, path: &str) -> Result<Reply, Refusal> {
    let id = path.strip_prefix('/').ok_or_else(nothing_here)?;
    let read = documents.read(id, PAGE_ADDRESS).await;
    // What cannot be sent as a header serves nothing, as over HTTP.
    let sound = |sent: &DocumentPolicy| fits_a_header(sent) && fits_a_header(sent.connections());
    let (html, sent) = read
        .filter(|(_, sent)| sound(sent))
        .ok_or_else(nothing_here)?;
    let document = Reply::new("text/html; charset=utf-8", html)
        .with("Content-Security-Policy", &sent)
        .with(CONNECTION_ALLOWLIST, sent.connections());
    Ok(document.not_kept())
}

/// What a request at this door is refused with.
pub(super) fn refused(why: Refusal) -> Reply {
    Reply::from(why).with(CONNECTION_ALLOWLIST, NO_CONNECTIONS)
}
