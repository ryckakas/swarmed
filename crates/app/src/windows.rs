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
//! says nothing of it. A call that brings no draft never takes away one handed before, and windows
//! are opened one at a time, so two calls at once neither open two nor lose a draft.
//!
//! Closing a session window by its button or the menu first asks the window (`CLOSE_ASKED`),
//! which hands its draft back as it docks (`session_window_dock`), so nothing typed is lost. One
//! that does not answer in a moment, its page not loaded or stuck, is closed all the same, unless
//! it was asked again since. However a session window goes, the main window hears it
//! (`SESSION_WINDOW_CLOSED`), with whether to open the session there, and takes back the draft.
//! Nothing that runs ends with a window but the dictation it listens for, so that the microphone
//! is not left on behind it, and the pairing of a phone app it shows, so that its code is void with
//! it: the session's agent and terminal go on. The main window gone, which happens where closing it
//! quits rather than puts it away, every session window goes with it, so that Swarmed quits as it
//! did with one window.
//!
//! A session window's title bar is drawn in the app's theme, light or dark, or the system's.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tauri::{
    AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window,
    WindowEvent,
};

use swarmed_core::Core;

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

/// The session a window of its own is for, by its label: digits alone, naming a session above
/// 0. `None` for any other window.
pub(crate) fn session_of(label: &str) -> Option<i64> {
    let digits = label.strip_prefix(PREFIX)?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|&session: &i64| session > 0)
}

/// The theme a window's title bar is drawn in, for the app's: `None` follows the system.
pub(crate) fn theme_of(theme: swarmed_core::Theme) -> Option<tauri::Theme> {
    match theme {
        swarmed_core::Theme::Dark => Some(tauri::Theme::Dark),
        swarmed_core::Theme::Light => Some(tauri::Theme::Light),
        swarmed_core::Theme::System => None,
    }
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
    /// Session windows asked to close, by label, each with the number of its latest asking: one
    /// that does not answer is closed anyway, unless it was asked again since.
    closing: Mutex<HashMap<String, u64>>,
    /// How many times a session window was asked to close, which numbers each asking.
    asked: AtomicU64,
    /// Held while a window is looked for and opened, so that two calls at once open one.
    opening: Mutex<()>,
}

/// A lock that a panic elsewhere left poisoned still holds what it held: a draft is not lost
/// for it.
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SessionWindows {
    /// Hands session `session`'s draft over, in place of one handed before. `None` hands nothing
    /// and takes nothing away.
    pub(crate) fn hand(&self, session: i64, draft: Option<Value>) {
        if let Some(draft) = draft {
            held(&self.drafts).insert(session, Draft(draft));
        }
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

/// Whether `window` has gone or was put away. One in the Dock is neither.
///
/// One hidden with all of Swarmed (⌘H) counts as put away: it says the same of itself.
pub(crate) fn is_away<R: Runtime>(window: &WebviewWindow<R>) -> bool {
    away(window.is_minimized().ok(), window.is_visible().ok())
}

/// Whether a window is away that says this of itself, which is nothing once it has gone. macOS
/// calls one in the Dock not visible too.
fn away(in_the_dock: Option<bool>, visible: Option<bool>) -> bool {
    in_the_dock != Some(true) && visible != Some(true)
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

/// Brings session `session`'s own window forward, if it has one; it never opens one. Whether
/// it had one.
pub(crate) fn forward<R: Runtime>(app: &AppHandle<R>, session: i64) -> bool {
    let window = app.get_webview_window(&label(session));
    if let Some(window) = &window {
        bring_forward(window);
    }
    window.is_some()
}

/// Draws every session window's title bar in `theme`, the app's, as it changes.
pub(crate) fn themed<R: Runtime>(app: &AppHandle<R>, theme: swarmed_core::Theme) {
    let windows = app.webview_windows();
    let own = windows
        .iter()
        .filter(|(label, _)| session_of(label).is_some());
    for (_, window) in own {
        window.set_theme(theme_of(theme)).ok();
    }
}

/// Opens session `session` in a window of its own, with `draft` handed over to it and its title
/// bar in `theme`, or brings its window forward if it has one already, where nothing is handed
/// over. Whether a window was opened, and so took the draft.
pub(crate) fn open<R: Runtime>(
    app: &AppHandle<R>,
    windows: &SessionWindows,
    session: i64,
    draft: Option<Value>,
    theme: Option<tauri::Theme>,
) -> Result<bool, String> {
    // Such a window would be no session's, and show the whole app.
    if session <= 0 {
        return Err(format!(
            "There is no session {session} to open a window for."
        ));
    }
    let _opening = held(&windows.opening);
    if let Some(window) = app.get_webview_window(&label(session)) {
        bring_forward(&window);
        return Ok(false);
    }
    let handed = draft.is_some();
    windows.hand(session, draft);
    let page = WebviewUrl::App(format!("index.html?session={session}").into());
    // A plain title bar, unlike the main window's: it shows the session's title, which the page
    // sets as its own.
    let built = WebviewWindowBuilder::new(app, label(session), page)
        .title("Swarmed")
        .inner_size(SIZE.0, SIZE.1)
        .min_inner_size(LEAST.0, LEAST.1)
        .theme(theme)
        .on_document_title_changed(|window, title| {
            window.set_title(&title).ok();
        })
        .build();
    match built {
        Ok(_) => Ok(true),
        // Left with no window to take it, the draft this call handed would wait for nothing.
        Err(error) => {
            if handed {
                windows.take(session);
            }
            Err(error.to_string())
        }
    }
}

/// Closes session `session`'s window, its `draft` handed back to the main window, which opens
/// the session if `open` says so and comes forward for it. Nothing for a session with no window,
/// as when its window was docked already.
pub(crate) fn dock<R: Runtime>(
    app: &AppHandle<R>,
    windows: &SessionWindows,
    session: i64,
    draft: Option<Value>,
    open: bool,
) {
    let Some(window) = app.get_webview_window(&label(session)) else {
        return;
    };
    windows.hand(session, draft);
    if open {
        held(&windows.docking).insert(session);
        if let Some(main) = app.get_webview_window(MAIN_WINDOW) {
            bring_forward(&main);
        }
    }
    window.destroy().ok();
}

/// Acts on what happens to Swarmed's windows: a session window asked to close is asked to dock
/// first, and the main window hears of one gone; the main window gone takes every session window
/// with it. Any window gone stops the dictation it was listening for, and ends the pairing of a
/// phone app it was showing.
pub(crate) fn window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    let app = window.app_handle();
    // The microphone goes off with the window it was listening for, and a pairing code is void with
    // the one that showed it.
    if let (WindowEvent::Destroyed, Some(core)) = (event, app.try_state::<Arc<Core>>()) {
        core.dictate_stop_for(window.label());
        core.phone_pairing_window_gone(window.label());
    }
    if window.label() == MAIN_WINDOW {
        if matches!(event, WindowEvent::Destroyed) {
            close_all(app);
        }
        return;
    }
    let Some(session) = session_of(window.label()) else {
        return;
    };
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

/// Closes every session window, as the main window goes.
fn close_all<R: Runtime>(app: &AppHandle<R>) {
    let windows = app.webview_windows();
    let own = windows
        .iter()
        .filter(|(label, _)| session_of(label).is_some());
    for (_, window) in own {
        window.destroy().ok();
    }
}

/// Asks the session window `label` to dock, so that its draft goes back, and closes it anyway
/// if it has not after a moment. Only if this asking is still its latest: a window that went and
/// one opened in its place since, under the same label, holds another number or none.
fn close_asked<R: Runtime>(app: &AppHandle<R>, windows: &SessionWindows, label: &str) {
    let asking = windows.asked.fetch_add(1, Ordering::Relaxed);
    held(&windows.closing).insert(label.to_string(), asking);
    app.emit_to(label, CLOSE_ASKED, ()).ok();
    let app = app.clone();
    let label = label.to_string();
    std::thread::spawn(move || {
        std::thread::sleep(ANSWER_WAIT);
        if still_asked(&app.state::<SessionWindows>(), &label, asking)
            && let Some(window) = app.get_webview_window(&label)
        {
            window.destroy().ok();
        }
    });
}

/// Whether asking `asking` is still the latest to close window `label`, which it then no longer
/// is.
fn still_asked(windows: &SessionWindows, label: &str, asking: u64) -> bool {
    let mut closing = held(&windows.closing);
    let still = closing.get(label) == Some(&asking);
    if still {
        closing.remove(label);
    }
    still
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
        assert_eq!(session_of("session--5"), None);
        assert_eq!(session_of("session-+5"), None);
        assert_eq!(session_of("session-0"), None);
        assert_eq!(session_of("session- 5"), None);
    }

    /// What macOS says of a window in each state, in the Dock and visible: Tauri's mock runtime
    /// calls every window visible.
    #[test]
    fn a_window_that_was_hidden_or_has_gone_is_away_and_one_in_the_dock_is_not() {
        for (what, in_the_dock, visible, is_away) in [
            ("shown", Some(false), Some(true), false),
            ("in the Dock", Some(true), Some(false), false),
            ("hidden", Some(false), Some(false), true),
            ("gone", None, None, true),
        ] {
            assert_eq!(away(in_the_dock, visible), is_away, "{what}");
        }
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
    fn handing_none_keeps_a_draft_handed_before() {
        let windows = SessionWindows::default();
        let draft = serde_json::json!({ "text": "kept" });
        windows.hand(3, Some(draft.clone()));
        windows.hand(3, None);
        assert_eq!(windows.take(3), Some(draft));
    }

    #[test]
    fn only_the_latest_asking_to_close_a_window_closes_it() {
        let windows = SessionWindows::default();
        held(&windows.closing).insert("session-3".to_string(), 1);
        assert!(!still_asked(&windows, "session-3", 0));
        assert!(still_asked(&windows, "session-3", 1));
        // Taken by the first: a window gone, or opened again and not asked, is left alone.
        assert!(!still_asked(&windows, "session-3", 1));
    }

    #[test]
    fn the_apps_theme_draws_the_title_bar_and_the_systems_follows_it() {
        assert_eq!(
            theme_of(swarmed_core::Theme::Dark),
            Some(tauri::Theme::Dark)
        );
        assert_eq!(
            theme_of(swarmed_core::Theme::Light),
            Some(tauri::Theme::Light)
        );
        assert_eq!(theme_of(swarmed_core::Theme::System), None);
    }
}
