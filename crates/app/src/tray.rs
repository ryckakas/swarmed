//! The menu bar's icon on a Mac (#699): the Dock's count beside it, and a menu of what waits
//! for the user and what runs, as `Core::inbox` says, kept up to date by `inbox.rs`.
//!
//! - **Shown only while the user chose it** (`menu_bar_icon`) **and only by the house**, as
//!   `Core::menu_bar_icon_shown` decides: built when it is to be shown, removed when not, even
//!   when the inbox could not be read. An icon that could not be built is tried again at the next read.
//! - **The menu is built again only when what it says changed;** the count beside the icon,
//!   only when the count did. What the menu says is kept only once it was built, so one that
//!   could not be is tried again at the next read.
//! - **Its items:** each section's heading, which cannot be chosen; each session, which brings
//!   the window forward on it as a clicked notice does (`open_session`); a section's "3 more",
//!   which opens the window's inbox (⌘I) for what waits, or only the window for what runs; then
//!   Open Swarmed, New task, and Quit. Quit is the system's own item, as the app menu's is, so
//!   Swarmed leaves the same way, through `RunEvent::Exit`.
//! - **Running work is drawn moving:** while anything runs, a ticker turns the brood round the
//!   sac (`glyph.rs`), briskly while an agent works, slowly while only commands run in the
//!   background. Still means nothing runs, and the sac is drawn alone.
//! - **Menus are built where the refresher runs:** Tauri carries each menu call to the main
//!   thread and waits for it there, and a menu may be held on any thread. So the refresher
//!   knows whether one was built.
//! - **Every touch of the icon is on the main thread.** Tauri carries each call that changes an
//!   icon there and waits for it, so one made elsewhere would hold its thread up. Every such
//!   call is made in a closure run there, which looks the icon up by its id and in which the
//!   calls keep their order, and no handle is kept anywhere else. Nothing waits for those
//!   closures: what one finds out, the refresher learns at its next read.
//! - **Its menu's events reach the app's one handler** (`menu::chosen`), which passes on every
//!   id: each of this menu's starts with `inbox`, so none is one of the app menu's.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use swarmed_core::{Inbox, InboxLine, InboxSection, Motion};
use tauri::image::Image;
use tauri::menu::{Menu, MenuBuilder, MenuItem, MenuItemBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Runtime};
use tokio::sync::watch;
use tokio::time::timeout;

use crate::glyph;
use crate::menu::MENU_EVENT;

/// The icon's id, by which every call finds it.
const TRAY: &str = "inbox";

/// What a session's item's id starts with, before the session's id.
const SESSION: &str = "inbox:";
/// The item that says how many more wait in a section than are listed.
const MORE: &str = "inbox-more";
/// Open Swarmed, and how many more run than are listed: both only bring the window forward.
const OPEN: &str = "inbox-open";
/// New task.
const NEW_TASK: &str = "inbox-new-task";

/// What the main window hears for New task, and for what waits beyond what is listed, as its
/// menu event (`menuChosen` in `ui/src/store.ts`).
const NEW_TASK_SHOWN: &str = "new-task";
const INBOX_SHOWN: &str = "inbox";

/// How many sessions a section lists before it says how many more there are.
const LISTED: usize = 8;

/// How long each frame stays while an agent works, and while only commands run.
const BUSY_FRAME: Duration = Duration::from_millis(120);
const QUIET_FRAME: Duration = Duration::from_millis(300);

/// The icon as it was last shown, if it is.
#[derive(Debug, Default)]
pub(crate) struct Tray(Option<Shown>);

/// What the icon shows.
#[derive(Debug)]
struct Shown {
    /// What its menu says; `None` while it has none, which the next read tries again.
    lines: Option<Vec<InboxLine>>,
    /// The count beside it.
    count: u32,
    /// How much runs, told to the ticker that draws its frames, which stops once this goes.
    motion: watch::Sender<Motion>,
    /// Set on the main thread if the icon could not be built, for the next read to build it.
    missing: Arc<AtomicBool>,
}

impl Tray {
    /// Shows `inbox`, as it was read at `now` in seconds since 1970, or removes the icon if it
    /// is not to be `shown`. With no `inbox`, which could not be read, the icon stays as it
    /// was, unless it is not to be shown.
    pub(crate) fn show<R: Runtime>(
        &mut self,
        app: &AppHandle<R>,
        inbox: Option<&Inbox>,
        now: i64,
        shown: bool,
    ) {
        let was = self
            .0
            .take()
            .filter(|was| !was.missing.load(Ordering::Relaxed));
        if !shown {
            removed(app, was.as_ref());
            return;
        }
        let Some(inbox) = inbox else {
            self.0 = was;
            return;
        };
        let lines = inbox.lines(now, Some(LISTED));
        let (count, motion) = (inbox.count, inbox.motion());
        self.0 = Some(match was {
            Some(was) => changed(app, was, lines, count, motion),
            None => built(app, lines, count, motion),
        });
    }
}

/// Removes the icon, if it `was` shown. Its ticker stops as what it hears goes.
fn removed<R: Runtime>(app: &AppHandle<R>, was: Option<&Shown>) {
    if was.is_some() {
        on_main(app, |app| drop(app.remove_tray_by_id(TRAY)));
    }
}

/// Builds the icon with its count and menu, and starts the ticker that draws its frames.
fn built<R: Runtime>(
    app: &AppHandle<R>,
    lines: Vec<InboxLine>,
    count: u32,
    motion: Motion,
) -> Shown {
    let menu = menu_of(app, &lines).ok();
    let lines = menu.is_some().then_some(lines);
    let missing = Arc::new(AtomicBool::new(false));
    let told_missing = Arc::clone(&missing);
    on_main(app, move |app| {
        build(app, menu.as_ref(), count, &told_missing);
    });
    let (told, heard) = watch::channel(motion);
    drop(tauri::async_runtime::spawn(animate(app.clone(), heard)));
    Shown {
        lines,
        count,
        motion: told,
        missing,
    }
}

/// Builds the icon, on the main thread, with `menu` where there is one, and says whether it
/// is `missing`.
fn build<R: Runtime>(app: &AppHandle<R>, menu: Option<&Menu<R>>, count: u32, missing: &AtomicBool) {
    // One left from before goes first, so that only one is ever shown.
    drop(app.remove_tray_by_id(TRAY));
    let mut icon = TrayIconBuilder::with_id(TRAY)
        .icon_templated(glyph::still())
        .show_menu_on_left_click(true);
    if let Some(title) = title_of(count) {
        icon = icon.title(title);
    }
    if let Some(menu) = menu {
        icon = icon.menu(menu);
    }
    // The app keeps the icon; the handle built goes here, on the main thread.
    let built = icon.build(app);
    missing.store(built.is_err(), Ordering::Relaxed);
    drop(built);
}

/// Shows what changed of `lines`, `count` and `motion` since the icon showed what it `was`,
/// and nothing else.
fn changed<R: Runtime>(
    app: &AppHandle<R>,
    was: Shown,
    lines: Vec<InboxLine>,
    count: u32,
    motion: Motion,
) -> Shown {
    if count != was.count {
        on_icon(app, move |icon| drop(icon.set_title(title_of(count))));
    }
    let lines = if was.lines.as_ref() == Some(&lines) {
        was.lines
    } else {
        menu_set(app, lines).or(was.lines)
    };
    was.motion.send_if_modified(|told| {
        let moved = *told != motion;
        *told = motion;
        moved
    });
    Shown {
        lines,
        count,
        motion: was.motion,
        missing: was.missing,
    }
}

/// Gives the icon a menu that says `lines`; what it says from then on, or `None` if no menu
/// could be built.
fn menu_set<R: Runtime>(app: &AppHandle<R>, lines: Vec<InboxLine>) -> Option<Vec<InboxLine>> {
    let menu = menu_of(app, &lines).ok()?;
    on_icon(app, move |icon| drop(icon.set_menu(Some(menu))));
    Some(lines)
}

/// What is said beside the icon for `count`: the number, or nothing for none.
fn title_of(count: u32) -> Option<String> {
    (count > 0).then(|| count.to_string())
}

/// Runs `act` on the main thread, where an icon's handle may be touched, without waiting for
/// it.
fn on_main<R: Runtime>(app: &AppHandle<R>, act: impl FnOnce(&AppHandle<R>) + Send + 'static) {
    let handle = app.clone();
    // Refused only once the app is going, when there is nothing left to show.
    app.run_on_main_thread(move || act(&handle)).ok();
}

/// Runs `act` on the icon, on the main thread, if it is shown.
fn on_icon<R: Runtime>(
    app: &AppHandle<R>,
    act: impl FnOnce(&tauri::tray::TrayIcon<R>) + Send + 'static,
) {
    on_main(app, move |app| {
        if let Some(icon) = app.tray_by_id(TRAY) {
            act(&icon);
        }
    });
}

/// The icon's menu: what `lines` say, then Open Swarmed, New task and Quit.
fn menu_of<R: Runtime>(app: &AppHandle<R>, lines: &[InboxLine]) -> tauri::Result<Menu<R>> {
    let mut menu = MenuBuilder::new(app);
    for line in lines {
        menu = menu.item(&item_of(app, line)?);
    }
    if !lines.is_empty() {
        menu = menu.separator();
    }
    menu.text(OPEN, "Open Swarmed")
        .text(NEW_TASK, "New task")
        .separator()
        .quit()
        .build()
}

/// The item for one line of what the inbox says.
fn item_of<R: Runtime>(app: &AppHandle<R>, line: &InboxLine) -> tauri::Result<MenuItem<R>> {
    let text = menu_text(&line.said());
    let id = match line {
        InboxLine::Heading(_) => return MenuItemBuilder::new(text).enabled(false).build(app),
        InboxLine::Session { id, .. } => format!("{SESSION}{id}"),
        InboxLine::More {
            section: InboxSection::Runs,
            ..
        } => OPEN.to_string(),
        InboxLine::More { .. } => MORE.to_string(),
    };
    MenuItemBuilder::with_id(id, text).build(app)
}

/// `text` as a menu shows it as written: a menu item takes `&` for the key that chooses it,
/// and `&&` for an `&`.
fn menu_text(text: &str) -> String {
    text.replace('&', "&&")
}

/// Acts on the item of the icon's menu whose id is `id`; any other id is left alone.
pub(crate) fn chosen<R: Runtime>(app: &AppHandle<R>, id: &str) {
    if let Some(session) = session_chosen(id) {
        crate::open_session(app, session);
        return;
    }
    match id {
        OPEN => crate::bring_forward(app),
        NEW_TASK => told(app, NEW_TASK_SHOWN),
        MORE => told(app, INBOX_SHOWN),
        _ => {}
    }
}

/// The session whose item has the id `id`, if it is one.
fn session_chosen(id: &str) -> Option<i64> {
    id.strip_prefix(SESSION)?.parse().ok()
}

/// Brings the main window forward and tells it what to show (`menuChosen` in
/// `ui/src/store.ts`), as the app menu's own items do.
fn told<R: Runtime>(app: &AppHandle<R>, what: &str) {
    crate::bring_forward(app);
    app.emit_to(crate::MAIN_WINDOW, MENU_EVENT, what).ok();
}

/// How long each frame stays at `motion`; `None` while nothing runs.
fn frame_for(motion: Motion) -> Option<Duration> {
    match motion {
        Motion::Still => None,
        Motion::Quiet => Some(QUIET_FRAME),
        Motion::Busy => Some(BUSY_FRAME),
    }
}

/// Turns the brood round the sac while anything runs, at the pace `motion` says, and draws the
/// sac alone while nothing does, until the icon goes and `motion` with it.
async fn animate<R: Runtime>(app: AppHandle<R>, mut motion: watch::Receiver<Motion>) {
    let mut step = 0;
    loop {
        let now = *motion.borrow_and_update();
        let heard = match frame_for(now) {
            None => {
                drawn(&app, glyph::still());
                motion.changed().await
            }
            Some(every) => {
                step = (step + 1) % glyph::TURN;
                drawn(&app, glyph::turning(step));
                // A frame's time up is no news: the next frame follows.
                timeout(every, motion.changed()).await.unwrap_or(Ok(()))
            }
        };
        if heard.is_err() {
            return;
        }
    }
}

/// Sets `frame` as the icon, as a template the menu bar draws in its own colour.
fn drawn<R: Runtime>(app: &AppHandle<R>, frame: Image<'static>) {
    on_icon(app, move |icon| {
        // Both at once: set one after the other, the icon is drawn twice and flickers.
        icon.set_icon_templated(Some(frame)).ok();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_s_item_is_known_by_its_id_and_no_other_item_is_taken_for_one() {
        assert_eq!(session_chosen("inbox:42"), Some(42));
        for id in [MORE, OPEN, NEW_TASK, "inbox:", "inbox:x", "about", "42"] {
            assert_eq!(session_chosen(id), None, "{id}");
        }
    }

    #[test]
    fn no_item_of_the_icon_s_menu_has_an_id_of_the_app_menu() {
        for id in [MORE, OPEN, NEW_TASK, SESSION] {
            assert!(id.starts_with(TRAY), "{id}");
            assert!(!["about", "settings", "shortcuts"].contains(&id), "{id}");
        }
    }

    #[test]
    fn a_title_s_ampersand_is_shown_as_written() {
        assert_eq!(
            menu_text("Fix A & B, demo / login"),
            "Fix A && B, demo / login"
        );
        assert_eq!(menu_text("plain"), "plain");
    }

    #[test]
    fn the_count_is_said_beside_the_icon_unless_it_is_none() {
        assert_eq!(title_of(0), None);
        assert_eq!(title_of(3).as_deref(), Some("3"));
    }

    #[test]
    fn the_brood_turns_faster_while_an_agent_works_and_stands_still_when_nothing_runs() {
        assert_eq!(frame_for(Motion::Still), None);
        let (busy, quiet) = (frame_for(Motion::Busy), frame_for(Motion::Quiet));
        assert!(busy.is_some_and(|busy| quiet.is_some_and(|quiet| busy < quiet)));
    }
}
