//! What waits and what runs, kept in sight outside the window (#699): the count on the app's
//! icon in the Dock, and on a Mac the menu bar's icon with its menu (`tray.rs`). Both are read
//! from `Core::inbox`, as `swarmed inbox` is, so none of them can say otherwise.
//!
//! - **Read again whenever it could have changed:** `forward_events` pokes for each event that
//!   could change it ([`changes_inbox`]). Only one command changes it without an event, and
//!   pokes itself: `set_settings`, whose settings say whether the menu bar's icon is shown.
//!   Everything else that changes it publishes one, removing a task, reopening a session or
//!   marking an unread one read included (`TreeChanged`), on a paired device too. A burst of
//!   pokes is gathered for a moment and read once.
//! - **And when the inbox says to** ([`Inbox::look_again_at`]): a snooze ends, or the ages it
//!   shows move on, though nothing happened.
//! - **The count is every Swarmed's,** on its own icon in the Dock. **The menu bar's icon is
//!   the house's alone** (`Core::menu_bar_icon_shown`), as notices of what others run are: a
//!   second Swarmed on the same data shows none, until it takes the house and hears
//!   `TreeChanged`.
//! - **A poke never waits and starts nothing,** so a command on a thread with no Tokio runtime
//!   can give one.

use std::sync::{Arc, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use swarmed_core::{Core, Inbox, SessionEvent, changes_inbox};
use tauri::{AppHandle, Manager, Runtime};
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};

/// How long a poke waits for the others that come with it before the inbox is read: an event
/// that changes a session rarely comes alone.
const GATHERED_FOR: Duration = Duration::from_millis(200);

/// What has the inbox read again, kept by the app so that whatever has its handle can poke.
#[derive(Debug, Default)]
pub(crate) struct InboxPoke(pub(crate) Arc<Notify>);

/// Has the inbox read again in a moment. Nothing happens where nothing follows it, as in the
/// tests.
pub(crate) fn poke<R: Runtime>(app: &AppHandle<R>) {
    if let Some(poke) = app.try_state::<InboxPoke>() {
        poke.0.notify_one();
    }
}

/// Pokes if `event` could change what waits or what runs.
pub(crate) fn heard<R: Runtime>(app: &AppHandle<R>, event: &SessionEvent) {
    if changes_inbox(event) {
        poke(app);
    }
}

/// Keeps the Dock's count, and on a Mac the menu bar's icon, as the inbox says, until the core
/// goes: read at once, then each time it is poked or the inbox says to look again. An inbox
/// that cannot be read leaves both as they were, until the next poke; an icon no longer to be
/// shown goes all the same.
pub(crate) async fn follow<R: Runtime>(app: AppHandle<R>, core: Weak<Core>) {
    let Some(poke) = app.try_state::<InboxPoke>().map(|poke| Arc::clone(&poke.0)) else {
        return;
    };
    #[cfg(target_os = "macos")]
    let mut tray = crate::tray::Tray::default();
    loop {
        let Some(core) = core.upgrade() else {
            return;
        };
        let now = seconds_now();
        let read = core.inbox().ok();
        #[cfg(target_os = "macos")]
        tray.show(&app, read.as_ref(), now, core.menu_bar_icon_shown());
        drop(core);
        if let Some(inbox) = &read {
            badged(&app, inbox);
        }
        let again = read.and_then(|inbox| inbox.look_again_at(now));
        waited(&poke, again.map(|at| at - now)).await;
    }
}

/// Shows the inbox's count on the app's icon in the Dock; nothing for none.
fn badged<R: Runtime>(app: &AppHandle<R>, inbox: &Inbox) {
    let Some(window) = app.get_webview_window(crate::MAIN_WINDOW) else {
        return;
    };
    let count = (inbox.count > 0).then_some(i64::from(inbox.count));
    // Not every system has a badge to set, and nothing depends on it.
    window.set_badge_count(count).ok();
}

/// Waits to be poked and then a moment for what comes with it, or `seconds`, whichever comes
/// first; with no `seconds`, to be poked. At least a second, whatever `seconds` says.
async fn waited(poke: &Notify, seconds: Option<i64>) {
    let poked = if let Some(seconds) = seconds {
        let seconds = u64::try_from(seconds.max(1)).unwrap_or(1);
        timeout(Duration::from_secs(seconds), poke.notified())
            .await
            .is_ok()
    } else {
        poke.notified().await;
        true
    };
    if poked {
        sleep(GATHERED_FOR).await;
    }
}

/// Seconds since 1970, as the core's times are.
fn seconds_now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| {
        i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
    })
}

#[cfg(test)]
mod tests {
    use tokio::time::Instant;

    use super::*;

    /// How long [`waited`] takes for `seconds` on the paused clock, poked `poked_after` its
    /// start where that says, or before it with no delay.
    async fn took(seconds: Option<i64>, poked_after: Option<Duration>) -> Duration {
        let poke = Arc::new(Notify::new());
        match poked_after {
            Some(Duration::ZERO) => poke.notify_one(),
            Some(after) => poke_after(&poke, after),
            None => {}
        }
        let start = Instant::now();
        waited(&poke, seconds).await;
        start.elapsed()
    }

    /// Pokes `poke` once `after` has gone by.
    fn poke_after(poke: &Arc<Notify>, after: Duration) {
        let poke = Arc::clone(poke);
        drop(tokio::spawn(async move {
            sleep(after).await;
            poke.notify_one();
        }));
    }

    #[tokio::test(start_paused = true)]
    async fn a_poke_is_read_after_a_moment_for_what_comes_with_it() {
        // Given before the wait began, as a poke between two reads is, it is not lost.
        assert_eq!(took(None, Some(Duration::ZERO)).await, GATHERED_FOR);
        let two = Duration::from_secs(2);
        assert_eq!(took(None, Some(two)).await, two + GATHERED_FOR);
        assert_eq!(took(Some(60), Some(two)).await, two + GATHERED_FOR);
    }

    #[tokio::test(start_paused = true)]
    async fn without_a_poke_it_waits_until_the_inbox_says_to_look_again() {
        assert_eq!(took(Some(5), None).await, Duration::from_secs(5));
        assert_eq!(took(Some(60), None).await, Duration::from_secs(60));
    }

    #[tokio::test(start_paused = true)]
    async fn it_waits_a_second_at_least_whatever_the_inbox_says() {
        let second = Duration::from_secs(1);
        assert_eq!(took(Some(1), None).await, second);
        assert_eq!(took(Some(0), None).await, second);
        assert_eq!(took(Some(-30), None).await, second);
        assert_eq!(took(Some(i64::MIN), None).await, second);
    }
}
