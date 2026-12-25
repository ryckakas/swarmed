//! The phone app's side of Swarmed (#857): how a phone reaches a host over iroh, from any network,
//! directly or through a relay.
//!
//! - **A [`Phone`] holds one key and one iroh endpoint,** which opens at the first
//!   [`Phone::reach`] and closes at [`Phone::close`]. Each host knows the phone by a key of its
//!   own, so that neither a relay nor two hosts can tell by it that it is the same phone: the app
//!   has a `Phone` for each host it is paired with, and reaches only the one it shows.
//! - **One connection at a time.** Each begins at a relay, which a new one would not beside one
//!   that is open, so calling again ends the earlier first (`earlier.rs`).
//! - **The host's first word decides.** iroh reports a connection about a millisecond before a
//!   refusal arrives, so [`Phone::reach`] gives a [`Link`] only once the host said welcome and the
//!   two agreed on a protocol number. A refusal's words can be lost as the connection closes
//!   behind them, so the code it closed with counts where no word came.
//!   [`swarmed_protocol`] has the messages, and why they are as they are.
//! - **Only a definite "not paired" is one** ([`ReachError::NotPaired`], [`Ended::NotPaired`]),
//!   since the app then forgets all it holds of that host. Whatever the phone does not understand
//!   is "try again".
//! - **What leaves the phone:** a connection to the relays the host named, address discovery
//!   there, and packets to the host's own addresses. `endpoint.rs` turns off the rest of what
//!   iroh does by itself. Nothing here logs, and a release build has iroh's own logging compiled
//!   out. No error carries an address or a key, and `Debug` shows neither.
//! - **Everything has a time limit** (`Limits`), since a host that is asleep answers nothing.
//! - **No type of iroh's is public,** and every type owns what it holds: the app calls this from
//!   Kotlin.

mod earlier;
mod endpoint;
mod host;
mod key;
mod link;
mod phone;
#[cfg(all(test, feature = "loopback"))]
mod tests;

pub use host::{BadHost, Host};
pub use key::PhoneKey;
pub use link::{Ended, Link};
pub use phone::{Phone, ReachError, Side, Unreached};
pub use swarmed_protocol::Welcome;
