//! How a phone is connected, directly or through a relay: read from the path iroh sends by, and
//! noted with the core for the list of devices (`phone_app.rs` there).
//!
//! - **Noted when the phone gets in, when its way changed, and once a minute,** since a note counts
//!   only for so long: were Swarmed to crash, nothing else would take it back. The end is noted
//!   too, once the last connection of the phone has ended.
//! - **A change counts once it held for a moment** ([`settled`]). While iroh looks for a direct path
//!   it may go back and forth, and each change is told to every window.
//! - **With several connections the newest counts.** The older are most likely ones the phone left
//!   behind on another network.
//! - **Whoever writes, writes what is so now** ([`Host::notes`]). Each note is made on a blocking
//!   thread, one at a time, from what is there when its turn comes. A note under way when its
//!   connection ends can so never be the last word.
//! - **Which way, and nothing else.** No address leaves this module.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use iroh::endpoint::{Path, PathListStream};
use swarmed_core::{KEY_BYTES, PhoneWay};
use tokio::time::{sleep, timeout};

use super::phones::Phone;
use super::serving::Host;

/// The phones that are noted as connected.
#[derive(Default)]
pub(super) struct Noted(Mutex<HashSet<[u8; KEY_BYTES]>>);

/// Where it is seen which way a connection goes.
trait Seen: Send {
    /// Waits until the connection goes another way `than` this one, and says which; none once it
    /// has ended. It may be dropped and asked again.
    fn other(&mut self, than: Option<PhoneWay>) -> impl Future<Output = Option<PhoneWay>> + Send;
}

impl Seen for PathListStream<'_> {
    async fn other(&mut self, than: Option<PhoneWay>) -> Option<PhoneWay> {
        let other = |path: &Path<'_>| selected(path).is_some_and(|way| Some(way) != than);
        let path = self.wait_any(other).await?;
        selected(&path)
    }
}

/// Notes how `phone` is connected, for as long as it is.
pub(super) async fn follow(host: Arc<Host>, phone: Phone) {
    tokio::select! {
        () = changes(&host, &phone) => {}
        () = stays(&host, &phone) => {}
    }
}

/// Notes each way that the connection goes and that holds.
async fn changes(host: &Arc<Host>, phone: &Phone) {
    let mut paths = phone.connection.paths_stream();
    let mut noted = None;
    while let Some(way) = settled(&mut paths, noted, host.limits.way_holds).await {
        noted = Some(way);
        host.phones.goes(&phone.connection, way);
        host.notes(phone.key).await;
    }
}

/// Notes again what is noted already, so that it goes on counting, while there is a core to note it
/// with.
async fn stays(host: &Arc<Host>, phone: &Phone) {
    while host.core.strong_count() > 0 {
        sleep(host.limits.noted_every).await;
        host.notes(phone.key).await;
    }
}

/// The way that comes after `noted`, once it held for as long as `holds`; the first at once. None
/// once the connection has ended.
async fn settled(
    seen: &mut impl Seen,
    noted: Option<PhoneWay>,
    holds: Duration,
) -> Option<PhoneWay> {
    loop {
        let way = seen.other(noted).await?;
        if noted.is_none() {
            return Some(way);
        }
        match timeout(holds, seen.other(Some(way))).await {
            Err(_held) => return Some(way),
            Ok(None) => return None,
            Ok(Some(_)) => {}
        }
    }
}

/// Which way `path` goes, if it is the one that iroh sends by.
fn selected(path: &Path<'_>) -> Option<PhoneWay> {
    if !path.is_selected() {
        return None;
    }
    if path.is_ip() {
        return Some(PhoneWay::Direct);
    }
    path.is_relay().then_some(PhoneWay::Relay)
}

impl Host {
    /// Notes how the phone with this key is connected now, or that it is not any more.
    pub(super) async fn notes(self: &Arc<Self>, key: [u8; KEY_BYTES]) {
        let host = Arc::clone(self);
        // It is made also when nobody waits for it any more.
        let _made = tokio::task::spawn_blocking(move || host.noted_now(key)).await;
    }

    /// The same for every phone that is noted as connected, once none is.
    pub(super) async fn notes_the_end(self: &Arc<Self>) {
        let host = Arc::clone(self);
        let _made = tokio::task::spawn_blocking(move || host.all_noted_now()).await;
    }

    fn all_noted_now(&self) {
        let noted = self.noted.lock().clone();
        for key in noted {
            self.noted_now(key);
        }
    }

    /// Writes to the store. What cannot be written is again in a minute, or lapses by itself.
    fn noted_now(&self, key: [u8; KEY_BYTES]) {
        // Held until it is written: the one who comes next reads anew what is so then.
        let mut noted = self.noted.lock();
        let Some(core) = self.core.upgrade() else {
            return;
        };
        let _written = match self.phones.way(&key) {
            Some(way) => {
                noted.insert(key);
                core.phone_app_connected(&self.key, &key, way)
            }
            None if noted.remove(&key) => core.phone_app_disconnected(&self.key, &key),
            None => return,
        };
    }
}

impl Noted {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashSet<[u8; KEY_BYTES]>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use tokio::sync::watch;
    use tokio::time::Instant;

    use super::*;

    impl Seen for watch::Receiver<Option<PhoneWay>> {
        async fn other(&mut self, than: Option<PhoneWay>) -> Option<PhoneWay> {
            let other = self.wait_for(|way| way.is_some() && *way != than).await;
            *other.ok()?
        }
    }

    const HOLDS: Duration = Duration::from_secs(2);

    type Goes = watch::Sender<Option<PhoneWay>>;

    /// Goes back and forth, each way for less than it has to hold, and then stays. Says since when,
    /// and gives back what has to be there for as long as the connection is.
    async fn back_and_forth(goes: Goes) -> (Instant, Goes) {
        for way in [PhoneWay::Direct, PhoneWay::Relay].repeat(5) {
            goes.send_replace(Some(way));
            sleep(HOLDS * 3 / 4).await;
        }
        goes.send_replace(Some(PhoneWay::Direct));
        (Instant::now(), goes)
    }

    #[tokio::test(start_paused = true)]
    async fn the_first_way_counts_at_once_and_another_once_it_held() {
        let (goes, mut seen) = watch::channel(None);
        let begun = Instant::now();
        goes.send_replace(Some(PhoneWay::Relay));
        let first = settled(&mut seen, None, HOLDS).await;
        assert_eq!(first, Some(PhoneWay::Relay));
        assert_eq!(begun.elapsed(), Duration::ZERO);

        goes.send_replace(Some(PhoneWay::Direct));
        let next = settled(&mut seen, first, HOLDS).await;
        assert_eq!(next, Some(PhoneWay::Direct));
        assert!(begun.elapsed() >= HOLDS);
    }

    #[tokio::test(start_paused = true)]
    async fn a_way_that_does_not_hold_is_not_noted() {
        let (goes, mut seen) = watch::channel(Some(PhoneWay::Relay));
        let stays = tokio::spawn(back_and_forth(goes));
        let way = settled(&mut seen, Some(PhoneWay::Relay), HOLDS).await;
        let at = Instant::now();
        assert_eq!(way, Some(PhoneWay::Direct));
        let (since, _goes) = stays.await.expect("goes");
        assert!(at - since >= HOLDS);
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_more_comes_once_the_connection_has_ended() {
        let (goes, mut seen) = watch::channel(Some(PhoneWay::Relay));
        drop(goes);
        let after = settled(&mut seen, Some(PhoneWay::Relay), HOLDS).await;
        assert_eq!(after, None);
    }
}
