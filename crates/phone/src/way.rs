//! Which way a link goes, directly or through a relay: read from the path iroh sends by.
//!
//! - **The first way counts at once, a change once it held for a moment** ([`next`]). While iroh
//!   looks for a direct path it may go back and forth, and a screen that followed it would flicker.
//!   The host counts it the same way for its list of devices, so the two agree but for a moment.
//! - **Which way, and nothing else.** No address leaves this module.

use std::time::Duration;

use iroh::endpoint::{Connection, Path, PathListStream};
use tokio::time::timeout;

/// Which way a link to a host goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// Straight to the host, over whatever network leads there.
    Direct,
    /// Through one of the host's relays, which cannot read what it passes on.
    Relay,
}

/// Where it is seen which way a connection goes.
pub(crate) trait Seen: Send {
    /// Waits until the connection goes another way `than` this one, and says which; none once it
    /// has ended. It may be dropped and asked again.
    fn other(&mut self, than: Way) -> impl Future<Output = Option<Way>> + Send;
}

impl Seen for PathListStream<'_> {
    async fn other(&mut self, than: Way) -> Option<Way> {
        let other = |path: &Path<'_>| selected(path).is_some_and(|way| way != than);
        let path = self.wait_any(other).await?;
        selected(&path)
    }
}

/// The way `connection` goes now. One that has no path yet to send by began at a relay, as each
/// does.
pub(crate) fn now(connection: &Connection) -> Way {
    let paths = connection.paths();
    paths
        .iter()
        .find_map(|path| selected(&path))
        .unwrap_or(Way::Relay)
}

/// The way that comes after `known`, once it held for as long as `holds`. None once the connection
/// has ended.
pub(crate) async fn next(seen: &mut impl Seen, known: Way, holds: Duration) -> Option<Way> {
    loop {
        let way = seen.other(known).await?;
        match timeout(holds, seen.other(way)).await {
            Err(_held) => return Some(way),
            Ok(None) => return None,
            Ok(Some(_)) => {}
        }
    }
}

/// Which way `path` goes, if it is the one that iroh sends by.
fn selected(path: &Path<'_>) -> Option<Way> {
    if !path.is_selected() {
        return None;
    }
    if path.is_ip() {
        return Some(Way::Direct);
    }
    path.is_relay().then_some(Way::Relay)
}

#[cfg(test)]
mod tests {
    use tokio::sync::watch;
    use tokio::time::{Instant, sleep};

    use super::*;

    impl Seen for watch::Receiver<Way> {
        async fn other(&mut self, than: Way) -> Option<Way> {
            self.wait_for(|way| *way != than).await.ok().map(|way| *way)
        }
    }

    const HOLDS: Duration = Duration::from_secs(2);

    /// Goes back and forth, each way for less than it has to hold, and then stays. Says since when,
    /// and gives back what has to be there for as long as the connection is.
    async fn back_and_forth(goes: watch::Sender<Way>) -> (Instant, watch::Sender<Way>) {
        for way in [Way::Direct, Way::Relay].repeat(5) {
            goes.send_replace(way);
            sleep(HOLDS * 3 / 4).await;
        }
        goes.send_replace(Way::Direct);
        (Instant::now(), goes)
    }

    #[tokio::test(start_paused = true)]
    async fn a_change_counts_only_once_it_held() {
        let (goes, mut seen) = watch::channel(Way::Relay);
        let stays = tokio::spawn(back_and_forth(goes));
        assert_eq!(next(&mut seen, Way::Relay, HOLDS).await, Some(Way::Direct));
        let at = Instant::now();
        let (since, _goes) = stays.await.expect("goes");
        assert!(at - since >= HOLDS);
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_more_comes_once_the_connection_has_ended() {
        let (goes, mut seen) = watch::channel(Way::Relay);
        goes.send_replace(Way::Direct);
        drop(goes);
        assert_eq!(next(&mut seen, Way::Relay, HOLDS).await, None);
        assert_eq!(next(&mut seen, Way::Direct, HOLDS).await, None);
    }
}
