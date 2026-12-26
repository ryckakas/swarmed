//! The phone's door to agents' documents: views and MCP apps (`views.rs`).
//!
//! - **Nothing here can run a command.** What comes to this door is an id, and all there is to look
//!   it up in is the documents that were handed to this very phone ([`Own`]). That reads them from
//!   the core, keeps it to itself and gives out nothing but documents. There is no desk here and no
//!   table of commands.
//! - **The rules are those of the views port:** an origin of its own for each document, its own
//!   policy, and a frame of the UI's page alone, which on a phone has [`PAGE_ADDRESS`].

use swarmed_protocol::PAGE_ADDRESS;

use super::answering::{Reply, fits_a_header, nothing_here};
use crate::views::Own;

/// The document at `path`, a slash and the id it was handed out under.
pub(super) async fn given(documents: Own<'_>, path: &str) -> Reply {
    let Some(id) = path.strip_prefix('/') else {
        return nothing_here().into();
    };
    match documents.read(id, PAGE_ADDRESS).await {
        // A policy that cannot be sent as a header serves nothing, as over HTTP.
        Some((html, policy)) if fits_a_header(&policy) => {
            Reply::new("text/html; charset=utf-8", html)
                .with("Content-Security-Policy", &policy)
                .not_kept()
        }
        _ => nothing_here().into(),
    }
}
