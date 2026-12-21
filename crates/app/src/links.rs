//! `swarmed://` links the system hands the app, kept until the main window reads them.
//!
//! What a link may do is the core's to say (`links.rs` there): it opens the window on what it
//! names, or fills New task for the user to read, and never does anything by itself. macOS
//! knows the scheme from the bundle's `Info.plist` and hands a link over as
//! `RunEvent::Opened`, whether it started Swarmed or Swarmed was running. Only an installed
//! app is handed any: macOS registers a scheme for a bundle, and `pnpm app` is none.
//!
//! A link waits here, as written, and the main window is brought forward and told one waits
//! ([`LINK_WAITING`]). The window reads them all at once (`links_waiting`, which resolves each
//! through the core) when told, and once it is ready, so a link that started Swarmed, handed
//! over before the window listened, is not lost. At most [`MAX_WAITING`] wait, the oldest going
//! first: links that come faster than the window reads them are no one's reading.

use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::MAIN_WINDOW;

/// The event that tells the main window a link waits for it. It carries nothing: the window
/// reads what waits with `links_waiting`.
pub(crate) const LINK_WAITING: &str = "link-waiting";

/// The most links that wait for the window; past it, the oldest goes.
pub(crate) const MAX_WAITING: usize = 16;

/// The scheme of the links kept, as the bundle registers it.
const SCHEME: &str = "swarmed";

/// The links handed over that the window has not read yet, oldest first.
#[derive(Debug, Default)]
pub(crate) struct WaitingLinks(Mutex<Vec<String>>);

impl WaitingLinks {
    /// Keeps `url` for the window, letting the oldest go past [`MAX_WAITING`].
    pub(crate) fn push(&self, url: String) {
        let mut waiting = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        waiting.push(url);
        let over = waiting.len().saturating_sub(MAX_WAITING);
        waiting.drain(..over);
    }

    /// Every link that waits, oldest first, none waiting after.
    pub(crate) fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Keeps the `swarmed://` links among `urls` for the main window, as written, then brings it
/// forward and tells it, if any was kept. A link of any other scheme is not Swarmed's to open.
#[cfg_attr(
    not(any(target_os = "macos", test)),
    allow(dead_code, reason = "only macOS hands the app a link")
)]
pub(crate) fn opened<R: Runtime>(app: &AppHandle<R>, urls: impl IntoIterator<Item: ToString>) {
    let Some(waiting) = app.try_state::<WaitingLinks>() else {
        return;
    };
    let mut kept = false;
    for url in urls.into_iter().map(|url| url.to_string()) {
        if url
            .split_once(':')
            .is_some_and(|(scheme, _)| scheme == SCHEME)
        {
            waiting.push(url);
            kept = true;
        }
    }
    if kept {
        crate::bring_forward(app);
        app.emit_to(MAIN_WINDOW, LINK_WAITING, ()).ok();
    }
}
