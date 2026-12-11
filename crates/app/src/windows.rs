//! Sessions in windows of their own, beside the main one.
//!
//! A session pops out of the main window into a window labelled `session-<id>`, which loads the
//! app's own page with the session in its address (`?session=<id>`), and docks back. A session
//! is in one place at a time: which sessions have a window is known to the windows alone, in
//! memory. Nothing of it is in the core, and no window comes back after a restart.
//!
//! What the user typed in a session and did not send goes with it from window to window, handed
//! over through [`SessionWindows`]: kept here in memory until the window it goes to takes it, once.
//! It is never written anywhere and never logged, since a draft may hold anything; its `Debug`
//! says nothing of it.
//!
//! Closing a session window by its button or the menu first asks the window (`CLOSE_ASKED`),
//! which hands its draft back as it docks (`session_window_dock`), so nothing typed is lost. One
//! that does not answer in a moment, its page not loaded or stuck, is closed all the same.
//! However a session window goes, the main window hears it (`SESSION_WINDOW_CLOSED`), with
//! whether to open the session there, and takes back the draft. Nothing that runs ends with a
//! window: the session's agent and terminal go on.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tauri::{
    AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window,
    WindowEvent,
};

use crate::MAIN_WINDOW;

/// What a session window's label starts with; the session's id follows.
const PREFIX: &str = "session-";
/// What a session window hears when the user asked to close it: it answers by docking.
const CLOSE_ASKED: &str = "window-close-asked";
/// What the main window hears when a session window went, with a [`Closed`].
const SESSION_WINDOW_CLOSED: &str = "session-window-closed";
/// How long a session window has to answer [`CLOSE_ASKED`] before it is closed anyway.
const ANSWER_WAIT: Duration = Duration::from_secs(2);
/// A new session window's size: a conversation's, not the whole app's.
const SIZE: (f64, f64) = (760.0, 860.0);
/// The least a session window needs: its header, a few messages and the message box.
const LEAST: (f64, f64) = (440.0, 480.0);

/// The label of session `session`'s own window.
pub(crate) fn label(session: i64) -> String {
    format!("{PREFIX}{session}")
}

/// The session a window of its own is for, by its label; `None` for any other window.
pub(crate) fn session_of(label: &str) -> Option<i64> {
    label.strip_prefix(PREFIX)?.parse().ok()
}

/// A session's unsent draft on its way from one window to another. What it holds is the UI's
/// business: it is passed on as it came, and never printed.
struct Draft(Value);

impl fmt::Debug for Draft {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Draft(..)")
    }
}

/// What the windows hand each other, in memory only, and the session windows on their way out.
#[derive(Debug, Default)]
pub(crate) struct SessionWindows {
    /// Drafts handed over, by session, until the window they go to takes them.
    drafts: Mutex<HashMap<i64, Draft>>,
    /// Sessions docking back: the main window opens them once their window has gone.
    docking: Mutex<HashSet<i64>>,
    /// Session windows asked to close, by label, which are closed anyway if they do not answer.
    closing: Mutex<HashSet<String>>,
}

/// A lock that a panic elsewhere left poisoned still holds what it held: a draft is not lost
/// for it.
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SessionWindows {
    /// Hands session `session`'s draft over, in place of one handed before; `None` takes that
    /// away, as for a session that went.
    pub(crate) fn hand(&self, session: i64, draft: Option<Value>) {
        let mut drafts = held(&self.drafts);
        match draft {
            Some(draft) => drafts.insert(session, Draft(draft)),
            None => drafts.remove(&session),
        };
    }

    /// Takes the draft handed over for session `session`, once.
    pub(crate) fn take(&self, session: i64) -> Option<Value> {
        held(&self.drafts)
            .remove(&session)
            .map(|Draft(draft)| draft)
    }
}

/// What the main window hears when a session window went.
#[derive(Debug, Clone, Serialize)]
struct Closed {
    session: i64,
    /// Whether the main window opens the session: it was docked back, not just closed.
    open: bool,
}

/// Whether the user has `window` in front of them. A window put away in the Dock or hidden
/// can still count as the focused one, as long as no other window of Swarmed took its place.
pub(crate) fn is_looked_at<R: Runtime>(window: &WebviewWindow<R>) -> bool {
    let focused = window.is_focused().unwrap_or(false);
    let put_away = window.is_minimized().unwrap_or(false);
    let shown = window.is_visible().unwrap_or(true);
    focused && shown && !put_away
}

/// Whether the user has any of Swarmed's windows in front of them.
pub(crate) fn any_looked_at<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.webview_windows().values().any(is_looked_at)
}

/// Shows `window` again, wherever it was put: hidden, or in the Dock.
pub(crate) fn bring_forward<R: Runtime>(window: &WebviewWindow<R>) {
    window.unminimize().ok();
    window.show().ok();
    window.set_focus().ok();
}

/// The window that shows session `session`: its own, if it has one, else the main window.
pub(crate) fn showing<R: Runtime>(app: &AppHandle<R>, session: i64) -> Option<WebviewWindow<R>> {
    app.get_webview_window(&label(session))
        .or_else(|| app.get_webview_window(MAIN_WINDOW))
}

/// The sessions that have a window of their own, in no particular order.
pub(crate) fn sessions<R: Runtime>(app: &AppHandle<R>) -> Vec<i64> {
    app.webview_windows()
        .keys()
        .filter_map(|label| session_of(label))
        .collect()
}

/// Opens session `session` in a window of its own, with `draft` handed over to it, or brings its
/// window forward if it has one already, where nothing is handed over. Whether a window was
/// opened, and so took the draft.
pub(crate) fn open<R: Runtime>(
    app: &AppHandle<R>,
    windows: &SessionWindows,
    session: i64,
    draft: Option<Value>,
) -> Result<bool, String> {
    if let Some(window) = app.get_webview_window(&label(session)) {
        bring_forward(&window);
        return Ok(false);
    }
    windows.hand(session, draft);
    let page = WebviewUrl::App(format!("index.html?session={session}").into());
    // A plain title bar, unlike the main window's: it shows the session's title, which the page
    // sets as its own.
    let built = WebviewWindowBuilder::new(app, label(session), page)
        .title("Swarmed")
        .inner_size(SIZE.0, SIZE.1)
        .min_inner_size(LEAST.0, LEAST.1)
        .on_document_title_changed(|window, title| {
            window.set_title(&title).ok();
        })
        .build();
    match built {
        Ok(_) => Ok(true),
        // Left with the window that could not open, the draft would wait here for nothing.
        Err(error) => {
            windows.hand(session, None);
            Err(error.to_string())
        }
    }
}

/// Closes session `session`'s window, its `draft` handed back to the main window, which opens
/// the session if `open` says so and comes forward for it.
pub(crate) fn dock<R: Runtime>(
    app: &AppHandle<R>,
    windows: &SessionWindows,
    session: i64,
    draft: Option<Value>,
    open: bool,
) {
    windows.hand(session, draft);
    if open {
        held(&windows.docking).insert(session);
        if let Some(main) = app.get_webview_window(MAIN_WINDOW) {
            bring_forward(&main);
        }
    }
    if let Some(window) = app.get_webview_window(&label(session)) {
        window.destroy().ok();
    }
}

/// Acts on what happens to a session window: asked to close, it is asked to dock first; gone,
/// the main window hears of it. Every other window is left alone.
pub(crate) fn window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    let Some(session) = session_of(window.label()) else {
        return;
    };
    let app = window.app_handle();
    let windows = app.state::<SessionWindows>();
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            close_asked(app, &windows, window.label());
        }
        WindowEvent::Destroyed => {
            held(&windows.closing).remove(window.label());
            let open = held(&windows.docking).remove(&session);
            app.emit_to(MAIN_WINDOW, SESSION_WINDOW_CLOSED, Closed { session, open })
                .ok();
        }
        _ => {}
    }
}

/// Asks the session window `label` to dock, so that its draft goes back, and closes it anyway
/// if it has not after a moment. Not a window opened in its place since: it is not closing.
fn close_asked<R: Runtime>(app: &AppHandle<R>, windows: &SessionWindows, label: &str) {
    held(&windows.closing).insert(label.to_string());
    app.emit_to(label, CLOSE_ASKED, ()).ok();
    let app = app.clone();
    let label = label.to_string();
    std::thread::spawn(move || {
        std::thread::sleep(ANSWER_WAIT);
        let still = held(&app.state::<SessionWindows>().closing).remove(&label);
        if let Some(window) = app.get_webview_window(&label).filter(|_| still) {
            window.destroy().ok();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_windows_label_names_its_session_and_no_other_window_does() {
        assert_eq!(label(42), "session-42");
        assert_eq!(session_of("session-42"), Some(42));
        assert_eq!(session_of("main"), None);
        assert_eq!(session_of("session-"), None);
        assert_eq!(session_of("session-x"), None);
    }

    #[test]
    fn a_draft_handed_over_is_taken_once_and_never_printed() {
        let windows = SessionWindows::default();
        let draft = serde_json::json!({ "text": "a secret: hunter2", "files": [], "images": [] }); // gitleaks:allow
        assert_eq!(format!("{:?}", Draft(draft.clone())), "Draft(..)");
        windows.hand(3, Some(draft.clone()));
        assert!(!format!("{windows:?}").contains("hunter2"));
        assert_eq!(windows.take(3), Some(draft));
        assert_eq!(windows.take(3), None);
    }

    #[test]
    fn handing_none_takes_back_a_draft_handed_before() {
        let windows = SessionWindows::default();
        windows.hand(3, Some(serde_json::json!({ "text": "old" })));
        windows.hand(3, None);
        assert_eq!(windows.take(3), None);
    }
}
