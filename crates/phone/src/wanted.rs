//! That the app wants a try now: it came back to the front, its network changed, or its user asked
//! for one.
//!
//! Coming back gives two such wishes, about 10 milliseconds apart, and a network that changes may
//! give more. So **a wish leaves alone what is young:** what began a moment ago began over the network
//! there is now, and to begin it anew would only cost the time that it has taken.

use std::time::Duration;

use tokio::sync::Notify;
use tokio::time::Instant;

/// The app's wishes for a try. Several that nobody has heard yet are one.
#[derive(Default)]
pub(crate) struct Wanted(Notify);

impl Wanted {
    pub(crate) fn now(&self) {
        self.0.notify_one();
    }

    /// Waits for a wish, or takes the one that came before.
    pub(crate) async fn comes(&self) {
        self.0.notified().await;
    }

    /// Waits for a wish that comes once it is `grown`. Whether any came by then is in `heard`.
    pub(crate) async fn comes_once(&self, grown: Instant, heard: &mut bool) {
        self.comes().await;
        *heard = true;
        while Instant::now() < grown {
            self.comes().await;
        }
    }

    /// What `begun` comes to, or none if a wish broke it off, since it was no longer `young`.
    ///
    /// Either way a wish that came meanwhile is still there afterwards, for what follows.
    pub(crate) async fn unless<T>(
        &self,
        young: Duration,
        begun: impl Future<Output = T>,
    ) -> Option<T> {
        let mut heard = false;
        let came = tokio::select! {
            biased;
            came = begun => Some(came),
            () = self.comes_once(Instant::now() + young, &mut heard) => None,
        };
        if heard {
            self.now();
        }
        came
    }
}

#[cfg(test)]
mod tests {
    use std::future::ready;
    use std::time::Duration;

    use tokio::time::{Instant, sleep, timeout};

    use super::Wanted;

    const YOUNG: Duration = Duration::from_millis(300);

    /// Whether a wish is there that nobody has heard.
    async fn is_wanted(wanted: &Wanted) -> bool {
        let comes = timeout(Duration::from_millis(20), wanted.comes());
        comes.await.is_ok()
    }

    /// Something that goes on for `time` after a wish that comes `time` after its begin.
    async fn wanted_amid(wanted: &Wanted, time: Duration) {
        sleep(time).await;
        wanted.now();
        sleep(time).await;
    }

    #[tokio::test]
    async fn a_wish_leaves_alone_what_is_young_and_is_there_for_what_follows() {
        let wanted = Wanted::default();
        (0..10).for_each(|_| wanted.now());
        let begun = wanted_amid(&wanted, YOUNG / 3);
        assert_eq!(wanted.unless(YOUNG, begun).await, Some(()));
        assert!(is_wanted(&wanted).await);
        assert!(!is_wanted(&wanted).await, "all of them were one");

        assert_eq!(wanted.unless(YOUNG, ready(())).await, Some(()));
        assert!(!is_wanted(&wanted).await, "nobody wanted it");
    }

    #[tokio::test]
    async fn a_wish_breaks_off_what_is_no_longer_young() {
        let wanted = Wanted::default();
        wanted.now();
        let since = Instant::now();
        let begun = wanted_amid(&wanted, YOUNG * 2);
        assert_eq!(wanted.unless(YOUNG, begun).await, None);
        assert!(since.elapsed() >= YOUNG * 2, "the first wish left it alone");
        assert!(is_wanted(&wanted).await);
    }
}
