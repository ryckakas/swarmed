//! The phone's door to the files of the UI.
//!
//! **Nothing here can run a command.** What comes to this door is a path, and all there is to look
//! it up in is the UI's files: no core, no desk and no table of commands.

use super::answering::{Reply, nothing_here};
use crate::files::Files;
use crate::server::ui_policy;
use swarmed_protocol::VIEWS_ADDRESS;

/// The file at `path`, under the policy it has over HTTP, whose frames are only agents' documents.
pub(super) async fn given(files: &Files, path: &str) -> Reply {
    let Some(file) = files.file(path) else {
        return nothing_here().into();
    };
    let mut reply = Reply::new(&file.mime, file.bytes)
        .with("Content-Security-Policy", &ui_policy(VIEWS_ADDRESS));
    if file.mime.starts_with("text/html") {
        reply = reply.with("Cache-Control", "no-cache");
    }
    reply.packed(|bytes| files.packed(&file.path, bytes)).await
}
