//! Turns off two features of `WebKit`'s in the app's windows, for agents' views and MCP apps.
//!
//! What keeps those off the network is the policy they are served with, and beside it that two
//! features are off: connections from one page to another, and connections made ahead for a link.
//! Nothing of Swarmed's own uses either, so they are off for the whole web view, its frames
//! included (`SWITCHES`).
//!
//! - **The switches are private.** `WebKit` has no public one for either. It lists its features to
//!   whoever asks, each under a key, and lets each be turned on or off. Both go through that list
//!   here, so that there is one way and not two.
//! - **They may go with any macOS.** So each call is asked for first, with what it takes and
//!   gives. Where the list, a key or a call is not there, nothing happens, and the other feature
//!   is still turned off. Nor does anything happen where `WebKit` has a call and refuses it by an
//!   exception, which would end the app: it is caught for each feature by itself.
//! - **Nobody is told here how it went.** The page in the window looks at itself for what is left,
//!   and the core has each view wait for a press unless both are gone (`views/rule.rs`). A macOS
//!   that drops a switch fails this crate's test first (`tests/switches.rs`).
//! - **This is the one crate with `unsafe` code,** and for these two features alone: calling
//!   `WebKit` by a name that no binding has cannot be done without. Every other crate forbids it.
//!
//! Off macOS there is nothing in it.
#![allow(
    clippy::multiple_crate_versions,
    reason = "Tauri's dependency tree carries the duplicates; nothing of ours adds one"
)]

#[cfg(target_os = "macos")]
mod switches;

#[cfg(target_os = "macos")]
pub use switches::{SWITCHES, keep_in, turn_off};
