//! What a phone that is in hears without asking: which relays the host is found at (#861).
//!
//! - **It stands behind the welcome,** on the stream of the first messages, which the host keeps open
//!   for this for as long as the phone is connected (`swarmed-protocol`'s `word.rs`).
//! - **The list that holds,** which is the last one that was proven (`moving.rs`): each phone hears it
//!   as it comes in, since it may have been away when it changed, and each new one at once. They are
//!   the addresses the endpoint really goes by.
//! - **A phone that takes no words costs nothing.** One from before there were any drops the stream:
//!   writing fails, this ends, and the phone stays and is answered as before.
//! - **A phone that does not read holds up nobody.** This waits for it beside its requests, and beside
//!   every other phone. What changed meanwhile is one word, the newest.

use iroh::RelayMap;
use iroh::endpoint::SendStream;
use swarmed_protocol::HostWord;
use tokio::sync::watch;

/// Tells the phone at the other end of `to_app` the relays that hold now, and each time that others
/// do. It ends once the phone takes no words, or there are none any more.
pub(super) async fn tells(mut holds: watch::Receiver<RelayMap>, mut to_app: SendStream) {
    loop {
        let relays = addresses(&holds.borrow_and_update());
        let Ok(word) = (HostWord::Relays { relays }).framed() else {
            return;
        };
        if to_app.write_all(&word).await.is_err() || holds.changed().await.is_err() {
            return;
        }
    }
}

/// They come in the order of iroh's map and not in the user's. Nothing depends on it, since a phone
/// compares them as a set.
fn addresses(relays: &RelayMap) -> Vec<String> {
    let relays = relays.urls::<Vec<_>>();
    relays.iter().map(ToString::to_string).collect()
}
