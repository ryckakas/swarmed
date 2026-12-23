//! What each paired device has on screen of the tasks' browsers and emulators, so that their
//! pictures go only to a device that shows them, and what no device watches any more is hidden.
//!
//! - **Noted from the calls a device makes** (`server.rs`): a task is noted for a device as its
//!   `browser_show` or `device_show` is asked, since the core may publish the first pictures
//!   before the show answers, kept once it succeeded, and forgotten at its `browser_hide` or
//!   `device_hide`. A show that succeeds once shells are no longer served (`remote_shell`) is
//!   hidden again rather than noted: whether they are served is read under the lock that takes
//!   every note when they stop being served.
//! - **Pictures only to the device that shows them** (`events.rs`): a browser's or an
//!   emulator's `Frame` goes on a device's event stream only for a task that device noted, so
//!   a phone that only reads a conversation gets none. Every other line still goes to every
//!   stream.
//! - **Hidden once nobody watches.** The core casts a pane for as long as it is shown, and a
//!   closed tab or a dropped link sends no hide; nor can a window whose shells are no longer
//!   served. So what a device noted is hidden when its last event stream ends, and every note
//!   when shells stop being served or the server stops. "Last" is decided under the lock a new
//!   stream is counted under, when the hide runs rather than when the stream ended, so a phone
//!   that links again at once keeps its panes. A task another device still notes is left
//!   shown. A hide that lands after a device's new show heals itself: the core says the pane
//!   was hidden (`BrowserEvent::State` with nothing shown, `DeviceEvent::Hidden`), and a pane
//!   still on screen anywhere shows it again.
//! - **Never in `Drop`**: a stream that ends only spawns its hide, on the runtime it ran on.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use serde::Deserialize;
use serde_json::Value;
use swarmed_core::Core;

/// A pane of a task's that a device shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pane {
    /// The task's browser (`browser_show`).
    Browser,
    /// The task's emulator in the Device pane (`device_show`).
    Device,
}

/// What a call does to the panes its device shows: shows `pane` of `task`, or hides it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Called {
    pub(crate) pane: Pane,
    pub(crate) task: i64,
    pub(crate) shows: bool,
}

/// The task a call is for, by the argument name `tauri.ts` sends, as `table.rs` reads it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfTask {
    task_id: i64,
}

/// What a call of `command` with `arguments` does to the panes its device shows; none for a
/// command that neither shows nor hides one, or arguments that name no task, which the command
/// refuses.
pub(crate) fn called(command: &str, arguments: &Value) -> Option<Called> {
    let (pane, shows) = match command {
        "browser_show" => (Pane::Browser, true),
        "browser_hide" => (Pane::Browser, false),
        "device_show" => (Pane::Device, true),
        "device_hide" => (Pane::Device, false),
        _ => return None,
    };
    let task = OfTask::deserialize(arguments).ok()?.task_id;
    Some(Called { pane, task, shows })
}

/// The tasks whose panes of each kind are noted, or are to be hidden.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Panes {
    pub(crate) browsers: BTreeSet<i64>,
    pub(crate) devices: BTreeSet<i64>,
}

impl Panes {
    /// `pane` of `task` alone.
    pub(crate) fn one(pane: Pane, task: i64) -> Self {
        let mut panes = Self::default();
        panes.of(pane).insert(task);
        panes
    }

    fn of(&mut self, pane: Pane) -> &mut BTreeSet<i64> {
        match pane {
            Pane::Browser => &mut self.browsers,
            Pane::Device => &mut self.devices,
        }
    }

    fn has(&self, pane: Pane, task: i64) -> bool {
        match pane {
            Pane::Browser => self.browsers.contains(&task),
            Pane::Device => self.devices.contains(&task),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.browsers.is_empty() && self.devices.is_empty()
    }

    /// These, and those of `other` too.
    fn joined(&mut self, other: Self) {
        self.browsers.extend(other.browsers);
        self.devices.extend(other.devices);
    }

    /// These, but none `other` holds.
    fn without(&mut self, other: &Self) {
        self.browsers.retain(|task| !other.browsers.contains(task));
        self.devices.retain(|task| !other.devices.contains(task));
    }

    /// Hides each in `core`, as a window's `browser_hide` and `device_hide` do: a hide that
    /// fails leaves nothing to do.
    async fn hidden(self, core: &Core) {
        for task in self.browsers {
            core.browser_hide(task).await.ok();
        }
        for task in self.devices {
            core.device_hide(task);
        }
    }
}

/// One paired device, as the server sees it.
#[derive(Debug, Default)]
struct Seen {
    /// Its event streams open.
    streams: usize,
    /// The panes it shows.
    panes: Panes,
}

/// What every paired device shows, and how many event streams each has open.
#[derive(Debug, Default)]
pub(crate) struct Watched {
    seen: Mutex<BTreeMap<i64, Seen>>,
}

impl Watched {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<i64, Seen>> {
        // Sets of numbers: one a panic left halfway is still a set.
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes that `device` shows `pane` of `task`, if shells are still `served`, which is read
    /// under the lock [`Watched::taken`] takes; says whether it was noted.
    pub(crate) fn noted(
        &self,
        device: i64,
        pane: Pane,
        task: i64,
        served: impl FnOnce() -> bool,
    ) -> bool {
        let mut seen = self.lock();
        if !served() {
            return false;
        }
        seen.entry(device).or_default().panes.of(pane).insert(task);
        true
    }

    /// Forgets that `device` shows `pane` of `task`.
    pub(crate) fn forgot(&self, device: i64, pane: Pane, task: i64) {
        let mut seen = self.lock();
        let Some(one) = seen.get_mut(&device) else {
            return;
        };
        one.panes.of(pane).remove(&task);
        if one.streams == 0 && one.panes.is_empty() {
            seen.remove(&device);
        }
    }

    /// Whether `device` shows `pane` of `task`.
    pub(crate) fn shows(&self, device: i64, pane: Pane, task: i64) -> bool {
        let seen = self.lock();
        seen.get(&device)
            .is_some_and(|one| one.panes.has(pane, task))
    }

    /// Counts an event stream of `device`'s open, until what is returned is dropped; the
    /// panes it shows are hidden in `core` once its last has ended.
    pub(crate) fn opened(self: &Arc<Self>, core: &Weak<Core>, device: i64) -> Open {
        self.lock().entry(device).or_default().streams += 1;
        Open {
            watched: Arc::clone(self),
            core: Weak::clone(core),
            device,
        }
    }

    /// How many event streams `device` has open.
    #[cfg(test)]
    pub(crate) fn streams(&self, device: i64) -> usize {
        self.lock().get(&device).map_or(0, |one| one.streams)
    }

    /// Counts an event stream of `device`'s ended. Says whether that was its last, with panes
    /// still noted: what [`Watched::gone`] is to be asked.
    fn closed(&self, device: i64) -> bool {
        let mut seen = self.lock();
        let Some(one) = seen.get_mut(&device) else {
            return false;
        };
        one.streams = one.streams.saturating_sub(1);
        if one.streams > 0 {
            return false;
        }
        if one.panes.is_empty() {
            seen.remove(&device);
            return false;
        }
        true
    }

    /// The panes `device` showed, forgotten, if it has no event stream open now: those another
    /// device shows too are left shown. None while it has one, as once it linked again.
    pub(crate) fn gone(&self, device: i64) -> Panes {
        let mut seen = self.lock();
        if seen.get(&device).is_none_or(|one| one.streams > 0) {
            return Panes::default();
        }
        let mut panes = seen.remove(&device).map_or_default(|one| one.panes);
        for other in seen.values() {
            panes.without(&other.panes);
        }
        panes
    }

    /// Every pane any device shows, forgotten: shells are no longer served, or the server
    /// stops. The streams open are still counted.
    pub(crate) fn taken(&self) -> Panes {
        let mut seen = self.lock();
        let mut panes = Panes::default();
        for one in seen.values_mut() {
            panes.joined(std::mem::take(&mut one.panes));
        }
        seen.retain(|_, one| one.streams > 0);
        panes
    }
}

/// An event stream of one device's, counted while it is open (`events.rs`).
#[derive(Debug)]
pub(crate) struct Open {
    watched: Arc<Watched>,
    core: Weak<Core>,
    device: i64,
}

impl Open {
    /// Whether its device shows `pane` of `task`.
    pub(crate) fn shows(&self, pane: Pane, task: i64) -> bool {
        self.watched.shows(self.device, pane, task)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        if !self.watched.closed(self.device) {
            return;
        }
        let watched = Arc::clone(&self.watched);
        let device = self.device;
        hide_later(&self.core, move || watched.gone(device));
    }
}

/// Hides in `core` the panes `panes` gives, asked when the hide runs, on a task of the runtime
/// this is called on; nothing off a runtime, or once the core has gone.
pub(crate) fn hide_later(core: &Weak<Core>, panes: impl FnOnce() -> Panes + Send + 'static) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let core = Weak::clone(core);
    drop(runtime.spawn(async move {
        let panes = panes();
        if panes.is_empty() {
            return;
        }
        if let Some(core) = core.upgrade() {
            panes.hidden(&core).await;
        }
    }));
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A device's stream, counted, over no core.
    fn open(watched: &Arc<Watched>, device: i64) -> Open {
        watched.opened(&Weak::new(), device)
    }

    #[test]
    fn only_a_show_or_a_hide_of_a_task_is_a_call_on_a_pane() {
        let task = json!({ "taskId": 7, "viewport": null });
        let shows = |pane| {
            Some(Called {
                pane,
                task: 7,
                shows: true,
            })
        };
        let hides = |pane| {
            Some(Called {
                pane,
                task: 7,
                shows: false,
            })
        };
        assert_eq!(called("browser_show", &task), shows(Pane::Browser));
        assert_eq!(called("browser_hide", &task), hides(Pane::Browser));
        assert_eq!(called("device_show", &task), shows(Pane::Device));
        assert_eq!(called("device_hide", &task), hides(Pane::Device));
        assert_eq!(called("browser_open", &task), None);
        assert_eq!(called("browser_show", &json!({})), None);
        assert_eq!(called("device_hide", &json!({ "task_id": 7 })), None);
    }

    #[test]
    fn a_show_is_noted_for_its_device_alone_and_forgotten_at_its_hide() {
        let watched = Watched::default();
        assert!(watched.noted(1, Pane::Browser, 7, || true));
        assert!(watched.noted(1, Pane::Device, 8, || true));
        assert!(watched.shows(1, Pane::Browser, 7));
        assert!(watched.shows(1, Pane::Device, 8));
        // Another kind of pane, another task, another device: not shown.
        assert!(!watched.shows(1, Pane::Device, 7));
        assert!(!watched.shows(1, Pane::Browser, 8));
        assert!(!watched.shows(2, Pane::Browser, 7));
        watched.forgot(1, Pane::Browser, 7);
        assert!(!watched.shows(1, Pane::Browser, 7));
        assert!(watched.shows(1, Pane::Device, 8));
    }

    #[test]
    fn a_show_once_shells_are_no_longer_served_is_not_noted() {
        let watched = Watched::default();
        assert!(!watched.noted(1, Pane::Browser, 7, || false));
        assert!(!watched.shows(1, Pane::Browser, 7));
        assert_eq!(watched.taken(), Panes::default());
    }

    #[test]
    fn the_last_stream_of_a_device_ending_hides_what_it_showed_and_another_keeps_it() {
        let watched = Arc::new(Watched::default());
        let first = open(&watched, 1);
        let second = open(&watched, 1);
        watched.noted(1, Pane::Browser, 7, || true);
        watched.noted(1, Pane::Device, 8, || true);
        assert!(first.shows(Pane::Browser, 7));
        // A second stream of the same device keeps its panes.
        drop(first);
        assert_eq!(watched.gone(1), Panes::default());
        assert!(second.shows(Pane::Device, 8));
        // Its last: what it showed is to be hidden, and forgotten.
        drop(second);
        let hidden = Panes {
            browsers: BTreeSet::from([7]),
            devices: BTreeSet::from([8]),
        };
        assert_eq!(watched.gone(1), hidden);
        assert!(!watched.shows(1, Pane::Browser, 7));
        assert_eq!(watched.gone(1), Panes::default());
    }

    #[test]
    fn a_device_that_links_again_before_the_hide_runs_keeps_its_panes() {
        let watched = Arc::new(Watched::default());
        let first = open(&watched, 1);
        watched.noted(1, Pane::Browser, 7, || true);
        drop(first);
        // The hide was spawned; the phone links again before it runs.
        let again = open(&watched, 1);
        assert_eq!(watched.gone(1), Panes::default());
        assert!(again.shows(Pane::Browser, 7));
    }

    #[test]
    fn a_pane_another_device_still_shows_is_left_shown() {
        let watched = Arc::new(Watched::default());
        let phone = open(&watched, 1);
        let _tablet = open(&watched, 2);
        watched.noted(1, Pane::Browser, 7, || true);
        watched.noted(1, Pane::Browser, 9, || true);
        watched.noted(2, Pane::Browser, 7, || true);
        drop(phone);
        assert_eq!(watched.gone(1), Panes::one(Pane::Browser, 9));
        assert!(watched.shows(2, Pane::Browser, 7));
    }

    #[test]
    fn shells_no_longer_served_hide_every_pane_noted_and_keep_the_streams_counted() {
        let watched = Arc::new(Watched::default());
        let phone = open(&watched, 1);
        watched.noted(1, Pane::Browser, 7, || true);
        watched.noted(2, Pane::Device, 8, || true);
        watched.noted(2, Pane::Browser, 7, || true);
        let every = Panes {
            browsers: BTreeSet::from([7]),
            devices: BTreeSet::from([8]),
        };
        assert_eq!(watched.taken(), every);
        assert!(!phone.shows(Pane::Browser, 7));
        assert_eq!(watched.taken(), Panes::default());
        // Its stream is still counted: a show after shells are served again is kept for it.
        watched.noted(1, Pane::Browser, 7, || true);
        assert!(phone.shows(Pane::Browser, 7));
    }

    #[test]
    fn a_device_with_nothing_shown_is_forgotten_with_its_last_stream() {
        let watched = Arc::new(Watched::default());
        drop(open(&watched, 1));
        assert!(watched.lock().is_empty());
        let stream = open(&watched, 1);
        watched.noted(1, Pane::Device, 8, || true);
        watched.forgot(1, Pane::Device, 8);
        drop(stream);
        assert!(watched.lock().is_empty());
    }
}
