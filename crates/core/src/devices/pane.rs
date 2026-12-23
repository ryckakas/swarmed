//! A task's Android emulator drawn in the Device pane (#716): its pictures streamed over the
//! emulator's gRPC, and the user's input sent back the same way.
//!
//! - **Over the emulator's own gRPC** (`link.rs`, `proto.rs`), with the token it was started
//!   with (`-grpc-use-token`), read from its discovery file each time a link is made and held in
//!   memory only while the pane is connected: never logged, in a `Debug`, written down or
//!   handed to an agent. Only an emulator that runs without a window of its own
//!   (`android_display = "pane"`) is shown; one with a window draws itself, and the pane is
//!   refused with why, as it is for a device that does not run.
//! - **Pictures only while the pane is on screen**, between [`Core::device_show`] and
//!   [`Core::device_hide`], as the browser's are. `streamScreenshot` sends one whenever the
//!   screen changes, in RGB888, already scaled to fit the size asked for, the pane's times its
//!   scale; the emulator keeps the device's aspect. Asked again at another size, the stream starts
//!   again at it. Each is written as a JPEG off the runtime (`spawn_blocking`), only the latest
//!   kept, never queued, at most [`FRAMES_A_SECOND`] a second, and only while a front end
//!   listens. Two qualities, as the browser's: [`MOVING`] while pictures keep coming, then the
//!   last one again at [`STILL`] once the screen has been still for [`SETTLE`].
//! - **Published on a channel of their own** ([`Core::subscribe_devices`]), never stored,
//!   logged or handed to an agent: they are what the user's device shows.
//! - **Input as fractions of the picture as shown.** The core maps them to the panel's natural,
//!   unrotated pixels, which is what the emulator takes, by the latest picture's rotation and
//!   the panel's size (`hw.lcd.width` and `hw.lcd.height` of `getStatus`, else a full-size
//!   picture). One `streamInputEvent` call per pane shown, opened with the first input; what is
//!   sent goes in the order front ends call, without waiting. Fingers use the emulator's slots
//!   0 to 8, shared by every client of it; the last of its ten, [`WHEEL_SLOT`], is the wheel's.
//! - **The wheel is a finger.** The emulator drops wheel events on a phone or tablet (only Wear
//!   OS and desktop devices take them), so a wheel's turns, as fractions of the picture with the
//!   DOM's sign, drag a finger on [`WHEEL_SLOT`] against them, lifted once the wheel has been
//!   still for [`WHEEL_LIFT`], by when Android takes the finger as stopped: no fling. A scroll is
//!   added up until it goes past Android's touch slop with a margin ([`WHEEL_SLOP`], by the
//!   panel's `hw.lcd.density`), so that a drag never taps; a scroll that never goes that far is
//!   dropped. Then the finger presses where the scroll started and moves just past the slop,
//!   and only [`GRIP`] later on by all of the scroll: a list takes a finger over on the move that
//!   goes past its slop and scrolls nothing for that move, so a finger pressed and moved by all
//!   of it at once, as one notch of a mouse's wheel is, would scroll nothing. As it presses, the
//!   scroll keeps to one [`Axis`] until the finger lifts: up and down, unless it went more than
//!   twice as far sideways, then sideways. A trackpad's drift then never moves the finger
//!   sideways over a list that scrolls up and down, which would take it as a tap on a row. The
//!   finger presses and moves only [`EDGE`] or more from the picture's edges, where gesture
//!   navigation and the status bar would take it. A scroll that would take it nearer while it
//!   grips keeps it there, and what is past is dropped; once it has gripped, such a scroll lifts
//!   it there, and the scroll goes on with the finger pressed again where the pointer is.
//! - **A known limit of the wheel:** it does what a finger's swipe would on a phone. A sideways
//!   scroll pages a pager, and over a row of a list that scrolls only up and down it may open
//!   the row; a scroll over a button, in a direction nothing behind it scrolls, presses the
//!   button. The emulator can neither cancel a touch nor take a phone's wheel events.
//! - **Keys by their DOM `KeyboardEvent.key` names**, which the emulator reads itself: the
//!   hardware buttons as `GoBack`, `GoHome`, `AppSwitch`, `Power`, `AudioVolumeUp` and
//!   `AudioVolumeDown`; a printable key as its character (`a`, `A`, `1`), and Shift, Control and
//!   Alt as keys of their own. The pane sends no Alt, though the core takes it: on a Mac, Option
//!   is how characters are typed (`@` or `[` on many layouts), so a character typed with it goes
//!   as text, and Option with any other key, an arrow say, sends that key alone
//!   (`devicePane.ts`).
//! - **Text is ASCII alone.** [`Core::device_text`] goes as keys typed on a US keyboard, and the
//!   emulator types only printable ASCII, `\n` and `\t`: anything else, `é` or an emoji, is
//!   dropped without a word. Keys, the hardware buttons too, and text reach only an AVD with
//!   `hw.keyboard = yes`: without it the emulator passes none of them on (seen on API 37), so
//!   the task's own copy of the AVD is given it.
//! - **Ended** by [`Core::device_hide`], and when the emulator stops or is forgotten
//!   ([`Core::pane_forget`]): the stream is cancelled and the connection closed. A show under
//!   way then keeps nothing, and so does one still waiting for another show of the task's to
//!   finish: one at a time, each compares the ends it saw as it was asked for with those as it
//!   keeps the pane, under the one lock an end takes.
//! - **One pane per task, whichever front end shows it.** A hide by one front end ends the
//!   pictures for all, so a hide that ended a pane shown, or a show still under way, says so
//!   ([`DeviceEvent::Hidden`]), and a front end that still has the pane on screen shows it
//!   again: the Mac's window, while a paired phone hid its own. Each show is counted while it
//!   is under way, waiting at the gate included, by a guard that uncounts it however it ends
//!   (`Asking`), so a show cancelled midway leaves no count behind. A stop or a forget says
//!   nothing: it is seen through the tree.
//! - **A link that breaks is made again.** Pictures that end by themselves while the pane is
//!   shown are a link that broke: the emulator reset its connection, or ended. While its record
//!   says it runs, the link is made anew from its discovery file read again, at the size last
//!   asked, and the pane's input goes over the new one. Each try comes [`MEND_GAP`] after the
//!   last, and there are [`MENDS`] of them until a picture comes again, counted across the
//!   links made anew: pictures that end as soon as they begin are not tried for ever. A try
//!   takes the task's gate as a show does, so that one whose pictures end before its show has
//!   kept the pane is looked at once it has. Failing that, or once the emulator no longer runs,
//!   the pane ends and [`DeviceEvent::Lost`] says why, in Swarmed's own words, never the
//!   emulator's; [`Core::device_show`] makes the pane anew. A pane hidden or forgotten is
//!   neither made again nor said lost: a stop is seen through the tree.
//! - **An agent's start shows the pane.** `show_browser` with `device: "android"` publishes
//!   [`DeviceEvent::Show`] for an emulator without a window (`agents.rs`), as the browser's
//!   `Show` is.

mod link;
mod proto;

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use base64::Engine;
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;

use super::android::{Discovery, Endpoint};
use super::{DevicePlatform, records, refused};
use crate::browser::{FRAMES_A_SECOND, Viewport};
use crate::error::{Error, Result};
use crate::{Core, lock};
use link::{Link, Outgoing};
use proto::{Image, Panel, Rotation, Touch};

/// How many events a slow window may fall behind; pictures it missed are not sent again.
const BUFFER: usize = 16;

/// How long a link to the emulator's gRPC is given to be made.
const CONNECT_LIMIT: Duration = Duration::from_secs(5);

/// How many times a pane's link that broke is made anew before the pane is said lost.
const MENDS: u32 = 3;

/// How long between the tries to make a broken link anew.
const MEND_GAP: Duration = Duration::from_secs(1);

/// The JPEG quality of a screen that stands still, from 0 to 100.
const STILL: u8 = 90;

/// The JPEG quality of a screen that moves.
const MOVING: u8 = 60;

/// How long the screen must not have changed to be sent at [`STILL`] again.
const SETTLE: Duration = Duration::from_millis(200);

/// The emulator's slot the wheel's finger takes: the last of its ten.
const WHEEL_SLOT: u8 = 9;

/// How long after the wheel's last turn its finger lifts.
const WHEEL_LIFT: Duration = Duration::from_millis(150);

/// How long the wheel's finger stays just past the slop before it moves on: a few of the
/// screen's frames, so that the move a list takes the finger over on and the moves that scroll
/// it reach the app apart, and not as one.
const GRIP: Duration = Duration::from_millis(50);

/// How far a scroll goes, in density-independent pixels, before the wheel's finger presses:
/// past Android's touch slop of 8, with a margin, so that the drag never taps.
const WHEEL_SLOP: f64 = 20.0;

/// How far from each edge of the picture the wheel's finger stays, in density-independent
/// pixels: past gesture navigation's (back on the sides, home at the bottom, about 30) and the
/// status bar at the top, from which a drag would be theirs.
const EDGE: f64 = 64.0;

/// How many density-independent pixels across a panel is taken to be when it does not say its
/// density: the narrowest phone's, so that the slop is never short.
const NARROWEST: f64 = 360.0;

/// The largest side of a picture the pane may ask for, in CSS pixels.
const MAX_SIDE: u32 = 4096;

/// What front ends follow of the tasks' Device panes.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeviceEvent {
    /// A picture of the task's emulator's screen.
    Frame {
        /// The task whose emulator it is.
        task_id: i64,
        /// A JPEG, in base64.
        data: String,
        /// The picture's width in pixels: at most the pane's times its scale.
        width: u32,
        /// The picture's height in pixels.
        height: u32,
    },
    /// A session's agent started the task's emulator, which runs without a window of its own,
    /// for the user to see it (`show_browser`).
    Show {
        /// The task whose emulator it is.
        task_id: i64,
        /// The session that asked.
        session_id: i64,
    },
    /// The link to the task's emulator broke and could not be made again: its pictures have
    /// ended until the pane is shown again ([`Core::device_show`]).
    Lost {
        /// The task whose emulator it is.
        task_id: i64,
        /// Why, in Swarmed's own words, never the emulator's: safe to show.
        reason: String,
    },
    /// A front end hid the task's pane ([`Core::device_hide`]), which ended its pictures, or a
    /// show under way, for every front end: one that still has the pane on screen shows it
    /// again.
    Hidden {
        /// The task whose emulator it is.
        task_id: i64,
    },
}

impl std::fmt::Debug for DeviceEvent {
    // Never a picture: it is what the user's device shows.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Frame {
                task_id,
                data,
                width,
                height,
            } => f
                .debug_struct("Frame")
                .field("task_id", task_id)
                .field("bytes", &data.len())
                .field("width", width)
                .field("height", height)
                .finish(),
            Self::Show {
                task_id,
                session_id,
            } => f
                .debug_struct("Show")
                .field("task_id", task_id)
                .field("session_id", session_id)
                .finish(),
            Self::Lost { task_id, reason } => f
                .debug_struct("Lost")
                .field("task_id", task_id)
                .field("reason", reason)
                .finish(),
            Self::Hidden { task_id } => f.debug_struct("Hidden").field("task_id", task_id).finish(),
        }
    }
}

/// A finger on the picture, down or lifted.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DeviceTouch {
    /// Its slot, 0 to 8: the emulator's, shared by all its clients. 9 is the wheel's.
    pub id: u8,
    /// Where, from the picture's left, as a fraction of its width.
    pub x: f64,
    /// Where, from the picture's top, as a fraction of its height.
    pub y: f64,
    /// Whether it is down, or moves down; lifted otherwise.
    pub down: bool,
}

/// A key pressed or let go of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceKey {
    /// A DOM `KeyboardEvent.key` name; the hardware buttons as `GoBack`, `GoHome`, `AppSwitch`,
    /// `Power`, `AudioVolumeUp` and `AudioVolumeDown`.
    pub key: String,
    /// Whether it goes down; up otherwise.
    pub down: bool,
}

/// A turn of the wheel over the picture.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DeviceWheel {
    /// Where the pointer is, from the picture's left, as a fraction of its width.
    pub x: f64,
    /// Where the pointer is, from the picture's top, as a fraction of its height.
    pub y: f64,
    /// How far it turned across, as a fraction of the picture's width, as DOM's `deltaX` is
    /// signed: more than 0 shows what is further right.
    pub dx: f64,
    /// How far it turned down, as a fraction of the picture's height, as DOM's `deltaY` is
    /// signed: more than 0 shows what is further down.
    pub dy: f64,
}

/// A task that is ended as this is dropped.
struct Aborting(JoinHandle<()>);

impl Drop for Aborting {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The Device panes shown, by task, and the channel their pictures go on.
#[derive(Debug)]
pub(crate) struct Panes {
    bus: broadcast::Sender<DeviceEvent>,
    shown: Arc<Shown>,
}

impl Default for Panes {
    fn default() -> Self {
        Self {
            bus: broadcast::Sender::new(BUFFER),
            shown: Arc::default(),
        }
    }
}

impl Panes {
    /// Ends the task's pane: its pictures, its input and its link, and any show under way.
    /// Whether a pane was shown, or asked for, and is no longer.
    fn end(&self, task: i64) -> bool {
        let (pane, asked) = self.shown.end(task);
        let ended = pane.is_some() || asked;
        // Dropped outside the lock: it cancels the stream and closes the connection.
        drop(pane);
        self.shown.prune(task);
        ended
    }
}

/// The panes shown, shared with what makes a broken link anew ([`Mender`]).
#[derive(Debug, Default)]
struct Shown {
    /// One show, or one try to make a broken link anew, at a time per task. A task's entry here
    /// and in `tasks` stays while anything holds its gate.
    gates: Mutex<HashMap<i64, Arc<tokio::sync::Mutex<()>>>>,
    /// Each task's pane and its ends, under one lock: an end is never missed between what a
    /// show compares and what it keeps.
    tasks: Mutex<HashMap<i64, Showing>>,
}

/// A task's pane, while it is shown.
#[derive(Debug, Default)]
struct Showing {
    pane: Option<Arc<Pane>>,
    /// How many times it was hidden or forgotten: a show under way when it is keeps nothing.
    ends: u64,
    /// How many shows are under way ([`Asking`]): a hide that ends one says so.
    asking: u32,
}

/// A show under way for a task, counted in its [`Showing`] for as long as this lives, however
/// the show ends: done, refused, or cancelled midway. Held while the show holds the task's
/// gate, which keeps the task's entry, and dropped before it.
struct Asking<'a> {
    shown: &'a Shown,
    task: i64,
}

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        if let Some(showing) = lock(&self.shown.tasks).get_mut(&self.task) {
            showing.asking = showing.asking.saturating_sub(1);
        }
    }
}

impl Shown {
    /// The task's gate, held by a show for as long as it is under way.
    fn gate(&self, task: i64) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(lock(&self.gates).entry(task).or_default())
    }

    fn ends(&self, task: i64) -> u64 {
        lock(&self.tasks)
            .get(&task)
            .map_or(0, |showing| showing.ends)
    }

    /// Counts a show of the task's as under way, for as long as what is returned lives, with
    /// the ends as it began.
    fn asking(&self, task: i64) -> (Asking<'_>, u64) {
        let mut tasks = lock(&self.tasks);
        let showing = tasks.entry(task).or_default();
        showing.asking += 1;
        (Asking { shown: self, task }, showing.ends)
    }

    fn get(&self, task: i64) -> Option<Arc<Pane>> {
        lock(&self.tasks)
            .get(&task)
            .and_then(|showing| showing.pane.clone())
    }

    /// Ends the task's pane, and any show under way: the pane, to be dropped outside the lock,
    /// and whether a show was under way.
    fn end(&self, task: i64) -> (Option<Arc<Pane>>, bool) {
        let mut tasks = lock(&self.tasks);
        let showing = tasks.entry(task).or_default();
        showing.ends += 1;
        (showing.pane.take(), showing.asking > 0)
    }

    /// Shows `pane` for the task unless the task's pane was ended since `ends`: what it puts
    /// aside, the pane it replaces or else `pane`, to be dropped outside the lock.
    fn kept(&self, task: i64, ends: u64, pane: Arc<Pane>) -> Option<Arc<Pane>> {
        let mut tasks = lock(&self.tasks);
        let showing = tasks.entry(task).or_default();
        if showing.ends == ends {
            showing.pane.replace(pane)
        } else {
            Some(pane)
        }
    }

    /// Forgets the task's gate and ends once no pane of its is shown and nothing holds its
    /// gate, as nothing is under way that compares them: they go with the pane.
    fn prune(&self, task: i64) {
        let mut gates = lock(&self.gates);
        let held = gates
            .get(&task)
            .is_some_and(|gate| Arc::strong_count(gate) > 1);
        let mut tasks = lock(&self.tasks);
        let shown = tasks
            .get(&task)
            .is_some_and(|showing| showing.pane.is_some());
        if !held && !shown {
            tasks.remove(&task);
            gates.remove(&task);
        }
    }

    /// Whether the task's pane shown is still `broken`.
    fn holds(&self, task: i64, broken: &Broken) -> bool {
        lock(&self.tasks)
            .get(&task)
            .is_some_and(|showing| broken.is_in(showing))
    }

    /// Puts `next` in the place of the task's pane if that is still `broken`, or takes it out
    /// when `next` is `None`: whether it did. What it puts aside is dropped outside the lock,
    /// as it cancels a stream and closes a connection.
    fn replaced(&self, task: i64, broken: &Broken, next: Option<Arc<Pane>>) -> bool {
        let mut tasks = lock(&self.tasks);
        let held = tasks.get_mut(&task).filter(|showing| broken.is_in(showing));
        let aside = match held {
            Some(showing) => Ok(std::mem::replace(&mut showing.pane, next)),
            None => Err(next),
        };
        drop(tasks);
        aside.is_ok()
    }
}

/// A pane whose pictures ended by themselves, as it was then.
struct Broken {
    pane: Weak<Pane>,
    /// Which ask of its pictures ended.
    asked: u64,
    /// How many times the task's pane had been hidden or forgotten.
    ends: u64,
}

impl Broken {
    /// Whether `showing` is still this pane, with the pictures that ended, and not ended since.
    fn is_in(&self, showing: &Showing) -> bool {
        showing.ends == self.ends && showing.pane.as_ref().is_some_and(|pane| self.is(pane))
    }

    /// Whether `pane` is this one, with the pictures that ended.
    fn is(&self, pane: &Arc<Pane>) -> bool {
        std::ptr::eq(Arc::as_ptr(pane), self.pane.as_ptr())
            && lock(&pane.pictures)
                .as_ref()
                .is_some_and(|(asked, ..)| *asked == self.asked)
    }
}

/// What makes the link of the task's pane anew should its pictures end by themselves, away
/// from the core, at the size they were last asked at.
#[derive(Clone)]
struct Mender {
    task: i64,
    view: Viewport,
    shown: Arc<Shown>,
    bus: broadcast::Sender<DeviceEvent>,
    data_dir: PathBuf,
    discovery: Arc<Discovery>,
    /// How many tries to make the link anew there have been since a picture last came: shared
    /// by the links made anew, so that pictures that end as soon as they begin are not tried
    /// for ever.
    tried: Arc<AtomicU32>,
}

/// Why a try to make a broken link anew failed.
enum Mend {
    /// The emulator no longer runs: no more tries.
    Gone,
    /// This try failed, as said.
    Failed(String),
}

/// Makes the broken pane's link anew, each try [`MEND_GAP`] after the last, until [`MENDS`]
/// tries since a picture last came, and shows the new one in its place; failing that, ends it
/// and says it was lost, and why. Each try takes the task's gate, so that a show under way
/// keeps its pane, or not, before it is looked at. Boxed, as the new link's pictures are
/// mended the same way in turn.
fn mend(mender: Mender, broken: Broken) -> Pin<Box<dyn Future<Output = ()> + Send>> {
    Box::pin(async move {
        let gate = mender.shown.gate(mender.task);
        let lost = tries(&mender, &broken, &gate).await;
        drop(gate);
        mender.shown.prune(mender.task);
        if let Some(reason) = lost {
            let lost = DeviceEvent::Lost {
                task_id: mender.task,
                reason,
            };
            mender.bus.send(lost).ok();
        }
    })
}

/// Tries to make the broken pane's link anew, one show at a time: `None` once it is, or once
/// the pane is no longer the one shown; else why it could not be, the pane ended.
async fn tries(mender: &Mender, broken: &Broken, gate: &tokio::sync::Mutex<()>) -> Option<String> {
    let mut why = "its pictures ended each time its link was made again".to_string();
    while mender.tried.fetch_add(1, Ordering::Relaxed) < MENDS {
        tokio::time::sleep(MEND_GAP).await;
        let _one_at_a_time = gate.lock().await;
        match tried_once(mender, broken).await {
            ControlFlow::Break(None) => return None,
            ControlFlow::Break(Some(gone)) => return ended(mender, broken, gone),
            ControlFlow::Continue(said) => why = said,
        }
    }
    let _one_at_a_time = gate.lock().await;
    ended(mender, broken, why)
}

/// Ends the broken pane if it is still the one shown: `why`, to say it was lost, if it did.
fn ended(mender: &Mender, broken: &Broken, why: String) -> Option<String> {
    mender
        .shown
        .replaced(mender.task, broken, None)
        .then_some(why)
}

/// One try: done with nothing to say once the link is made again or the pane is no longer
/// shown, done with why once the emulator no longer runs, or why this try failed.
async fn tried_once(mender: &Mender, broken: &Broken) -> ControlFlow<Option<String>, String> {
    if !mender.shown.holds(mender.task, broken) {
        return ControlFlow::Break(None);
    }
    match made_again(mender).await {
        Ok(pane) => {
            mender.shown.replaced(mender.task, broken, Some(pane));
            ControlFlow::Break(None)
        }
        Err(Mend::Gone) => ControlFlow::Break(Some("the emulator no longer runs".to_string())),
        Err(Mend::Failed(said)) => ControlFlow::Continue(format!(
            "its link broke and could not be made again ({said})"
        )),
    }
}

/// A pane on a new link to the task's emulator, its discovery file read anew.
async fn made_again(mender: &Mender) -> std::result::Result<Arc<Pane>, Mend> {
    let (data_dir, task) = (mender.data_dir.clone(), mender.task);
    let discovery = Arc::clone(&mender.discovery);
    let reading = move || endpoint_of(&data_dir, task, &discovery);
    let unread = |_| Mend::Failed("its record could not be read".to_string());
    let endpoint = tokio::task::spawn_blocking(reading)
        .await
        .map_err(unread)??;
    pane_at(endpoint.port, &endpoint.token, mender.clone())
        .await
        .map_err(Mend::Failed)
}

/// Where the task's emulator's gRPC listens now, from its record and its discovery file: read
/// off the runtime, as whether it runs is asked of `ps`.
fn endpoint_of(
    data_dir: &Path,
    task: i64,
    discovery: &Discovery,
) -> std::result::Result<Endpoint, Mend> {
    let running = records::running(data_dir, task, DevicePlatform::Android);
    let pid = running.and_then(|one| one.pid).ok_or(Mend::Gone)?;
    let unsaid = || Mend::Failed("it no longer says where its gRPC listens".to_string());
    discovery.read(pid).ok_or_else(unsaid)
}

/// One task's pane: the link to its emulator, its pictures and its input.
struct Pane {
    /// The emulator's gRPC port, which another start of it may change.
    port: u16,
    link: Link,
    /// The panel's natural size, in pixels.
    panel: (u32, u32),
    /// The panel's pixels a density-independent pixel.
    dp: f64,
    /// Which way the latest picture shown is turned.
    rotation: Arc<Mutex<Rotation>>,
    /// The stream of pictures, replaced when they are asked for at another size: which ask it
    /// is, counted from 1, its reader and its writer.
    pictures: Mutex<Option<(u64, Aborting, Aborting)>>,
    /// The input call, opened with the first input.
    input: Mutex<Option<Outgoing>>,
    /// The wheel's finger, while it is down.
    wheel: Mutex<Wheel>,
    /// The runtime the wheel's finger is lifted on, from where input comes without one.
    runtime: tokio::runtime::Handle,
}

impl std::fmt::Debug for Pane {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pane")
            .field("port", &self.port)
            .field("panel", &self.panel)
            .finish_non_exhaustive()
    }
}

/// The wheel's finger.
#[derive(Debug, Default)]
struct Wheel {
    /// A scroll too short yet for the finger to press.
    gathered: Option<DeviceWheel>,
    /// Where it is, as fractions of the picture, while it is down; while it grips, where it goes
    /// once the grip is over.
    at: Option<(f64, f64)>,
    /// Pressed and moved just past the slop, it waits there for [`GRIP`].
    gripping: bool,
    /// The one way it moves, from its press to its lift.
    axis: Option<Axis>,
    /// How many turns it was given: a lift due after an earlier one is not made.
    turns: u64,
}

/// The one way a scroll's finger moves, kept from its press to its lift.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    UpAndDown,
    Sideways,
}

impl Axis {
    /// What of a scroll of `dx` and `dy` goes along it.
    fn along(self, dx: f64, dy: f64) -> (f64, f64) {
        match self {
            Self::UpAndDown => (0.0, dy),
            Self::Sideways => (dx, 0.0),
        }
    }
}

/// What a turn of the wheel does with its finger, as fractions of the picture.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Turned {
    /// Nothing yet: the scroll is still within the slop.
    Gathering,
    /// The finger presses at the first and moves at once to the second, just past the slop,
    /// where it grips: it goes on only once [`GRIP`] is over.
    Pressed((f64, f64), (f64, f64)),
    /// The finger grips: where it goes once the grip is over has moved, and nothing is sent.
    Held,
    /// The finger, down, moves there.
    Moved((f64, f64)),
    /// The finger moves there, as near an edge as it may go, and lifts.
    Lifted((f64, f64)),
}

/// Where the wheel's finger may go on the picture as shown.
#[derive(Debug, Clone, Copy)]
struct Room {
    /// The picture's sides, in the panel's pixels.
    sides: (f64, f64),
    /// The panel's pixels a density-independent pixel.
    dp: f64,
}

impl Room {
    /// Whether a scroll of `dx` and `dy` goes past [`WHEEL_SLOP`].
    fn beyond(self, dx: f64, dy: f64) -> bool {
        (dx * self.sides.0).hypot(dy * self.sides.1) > WHEEL_SLOP * self.dp
    }

    /// The [`Axis`] a scroll of `dx` and `dy` keeps to: up and down, unless it goes more than
    /// twice as far sideways.
    fn axis(self, dx: f64, dy: f64) -> Axis {
        if (dx * self.sides.0).abs() > 2.0 * (dy * self.sides.1).abs() {
            Axis::Sideways
        } else {
            Axis::UpAndDown
        }
    }

    /// `from` moved against a scroll of `dx` and `dy` by [`WHEEL_SLOP`], for a scroll
    /// [`Room::beyond`] it: as far as a finger goes before a list takes it over.
    fn past_slop(self, from: (f64, f64), dx: f64, dy: f64) -> (f64, f64) {
        let along = WHEEL_SLOP * self.dp / (dx * self.sides.0).hypot(dy * self.sides.1);
        (from.0 - dx * along, from.1 - dy * along)
    }

    /// `point` kept [`EDGE`] from the picture's edges, and whether it had to be moved there.
    fn inside(self, (x, y): (f64, f64)) -> ((f64, f64), bool) {
        let (x, x_out) = within(x, EDGE * self.dp / self.sides.0);
        let (y, y_out) = within(y, EDGE * self.dp / self.sides.1);
        ((x, y), x_out || y_out)
    }
}

/// `value` kept `inset` from 0 and 1, and whether it had to be; what is not a number had to.
fn within(value: f64, inset: f64) -> (f64, bool) {
    let inset = if inset.is_finite() {
        inset.clamp(0.0, 0.5)
    } else {
        0.5
    };
    let room = inset..=1.0 - inset;
    if room.contains(&value) {
        (value, false)
    } else {
        (clamped(value).clamp(inset, 1.0 - inset), true)
    }
}

impl Wheel {
    /// Takes a turn: the finger dragged against it (up for content to come up from below),
    /// pressed only once the scroll goes past the slop, and lifted where `room` ends.
    fn turned(&mut self, input: &DeviceWheel, room: Room) -> Turned {
        self.turns += 1;
        match self.at {
            // Kept from the edges rather than lifted: the move past the slop has yet to land.
            Some(at) if self.gripping => {
                let (dx, dy) = self.along(input);
                self.at = Some(room.inside((at.0 - dx, at.1 - dy)).0);
                return Turned::Held;
            }
            Some(at) => return self.dragged(at, input, room),
            None => {}
        }
        let was = self.gathered.take().unwrap_or(DeviceWheel {
            dx: 0.0,
            dy: 0.0,
            ..*input
        });
        let total = DeviceWheel {
            dx: was.dx + input.dx,
            dy: was.dy + input.dy,
            ..was
        };
        if !room.beyond(total.dx, total.dy) {
            self.gathered = Some(total);
            return Turned::Gathering;
        }
        let axis = room.axis(total.dx, total.dy);
        let (dx, dy) = axis.along(total.dx, total.dy);
        let (from, _) = room.inside((total.x, total.y));
        let (grip, _) = room.inside(room.past_slop(from, dx, dy));
        // On by all of the scroll from there: the move to the grip scrolls nothing.
        let (to, _) = room.inside((grip.0 - dx, grip.1 - dy));
        self.at = Some(to);
        self.gripping = true;
        self.axis = Some(axis);
        Turned::Pressed(from, grip)
    }

    /// What of a turn goes along the scroll's [`Axis`].
    fn along(&self, input: &DeviceWheel) -> (f64, f64) {
        let axis = self.axis.unwrap_or(Axis::UpAndDown);
        axis.along(input.dx, input.dy)
    }

    /// The grip is over: where the finger, still down, goes now.
    fn gripped(&mut self) -> Option<(f64, f64)> {
        let gripping = std::mem::take(&mut self.gripping);
        self.at.filter(|_| gripping)
    }

    /// The finger, down at `at`, dragged by a turn: lifted where `room` ends.
    fn dragged(&mut self, (x, y): (f64, f64), input: &DeviceWheel, room: Room) -> Turned {
        let (dx, dy) = self.along(input);
        let (to, out) = room.inside((x - dx, y - dy));
        self.at = (!out).then_some(to);
        if out {
            Turned::Lifted(to)
        } else {
            Turned::Moved(to)
        }
    }

    /// The scroll is over: what was gathered is dropped, and where the finger is, if it is down.
    fn ended(&mut self) -> Option<(f64, f64)> {
        self.gathered = None;
        self.gripping = false;
        self.axis = None;
        self.at.take()
    }
}

impl Core {
    /// Shows the task's Android emulator in the Device pane, at the size of `viewport`: its
    /// pictures are sent from now on, at that size, and asked again at another size. Refused
    /// for an emulator that does not run or that has a window of its own.
    pub async fn device_show(&self, task_id: i64, viewport: Viewport) -> Result<()> {
        let shown = &self.devices.panes.shown;
        let gate = shown.gate(task_id);
        // Counted and read before waiting at the gate: a hide while this show waits ends it
        // too, and says so. Dropped before the gate, cancelled or not.
        let (asking, ends) = shown.asking(task_id);
        let one_at_a_time = gate.lock().await;
        let made = self.pane_made(task_id, viewport, ends).await;
        drop(one_at_a_time);
        drop(asking);
        drop(gate);
        shown.prune(task_id);
        made
    }

    /// The pane is off screen: no more pictures are sent, and its link is closed. Once a pane
    /// shown, or a show still under way, is ended, every front end is told
    /// ([`DeviceEvent::Hidden`]), so that a pane still on screen in another (the Mac's window,
    /// while a paired phone hid its own) can show it again: a show ended midway keeps nothing.
    /// Nothing is said when no pane was shown and none was being asked for.
    pub fn device_hide(&self, task_id: i64) {
        if self.devices.panes.end(task_id) {
            let hidden = DeviceEvent::Hidden { task_id };
            self.devices.panes.bus.send(hidden).ok();
        }
    }

    /// Passes a finger on the picture on to the task's emulator. Sent in the order front ends
    /// call this, without waiting for the emulator.
    pub fn device_touch(&self, task_id: i64, input: &DeviceTouch) -> Result<()> {
        let pane = self.pane_shown(task_id)?;
        if input.id >= WHEEL_SLOT {
            let last = WHEEL_SLOT - 1;
            let why = format!("a finger's slot is 0 to {last}, not {}", input.id);
            return Err(self.pane_error(task_id, why));
        }
        if input.down {
            self.pane_used(task_id);
        }
        let touch = pane.touch(input.id, input.x, input.y, input.down);
        self.pane_send(task_id, &pane, &proto::touch_event(touch))
    }

    /// Passes a key on to the task's emulator, as [`Core::device_touch`] does a finger.
    pub fn device_key(&self, task_id: i64, input: &DeviceKey) -> Result<()> {
        let pane = self.pane_shown(task_id)?;
        if input.down {
            self.pane_used(task_id);
        }
        let event = proto::key_event(&input.key, input.down);
        self.pane_send(task_id, &pane, &event)
    }

    /// Types `text` into the task's emulator, where its focus is: what the user pasted, or what
    /// an input method composed. The emulator types ASCII alone.
    pub fn device_text(&self, task_id: i64, text: &str) -> Result<()> {
        let pane = self.pane_shown(task_id)?;
        self.pane_used(task_id);
        self.pane_send(task_id, &pane, &proto::text_event(text))
    }

    /// Scrolls the task's emulator by a turn of the wheel: a finger dragged from where the
    /// scroll started once it goes past a tap's slop, lifted once the wheel is still.
    pub fn device_wheel(&self, task_id: i64, input: &DeviceWheel) -> Result<()> {
        let pane = self.pane_shown(task_id)?;
        self.pane_used(task_id);
        pane.wheel_turned(input)
            .map_err(|why| self.pane_error(task_id, why))
    }

    /// The pictures of the Device panes, agents' asks to show them, links lost and panes
    /// hidden, from now on.
    #[must_use]
    pub fn subscribe_devices(&self) -> broadcast::Receiver<DeviceEvent> {
        self.devices.panes.bus.subscribe()
    }

    /// Ends the task's pane, its pictures and its input, for an emulator that stops or is
    /// forgotten. Nothing is said: a stop is seen through the tree.
    pub(crate) fn pane_forget(&self, task: i64) {
        self.devices.panes.end(task);
    }

    /// Asks every front end to show the task's emulator in the Device pane, for the session
    /// whose agent started it.
    pub(crate) fn pane_asked(&self, task_id: i64, session_id: i64) {
        let shown = DeviceEvent::Show {
            task_id,
            session_id,
        };
        self.devices.panes.bus.send(shown).ok();
    }

    /// Where the task's emulator's gRPC is and its token, if its emulator can be shown in the
    /// pane; why not if it cannot.
    fn showable(&self, task_id: i64) -> std::result::Result<(u16, String), String> {
        let task = self
            .device_task(task_id, DevicePlatform::Android)
            .map_err(|error| error.to_string())?;
        let state = self.device_state_of(&task, DevicePlatform::Android);
        if !state.running {
            return Err("it does not run: start it first".to_string());
        }
        if state.windowed {
            return Err(
                "it runs in a window of its own: start it again to show it in the pane".to_string(),
            );
        }
        let endpoint = self.emulator_endpoint(task_id)?;
        Ok((endpoint.port, endpoint.token))
    }

    /// Shows the task's emulator at the size of `viewport`, for a show that holds the task's
    /// gate: on the pane shown if it is still linked to the emulator, else on a new link. Kept
    /// only if the task's pane was not ended since `ends`, as the show began.
    async fn pane_made(&self, task_id: i64, viewport: Viewport, ends: u64) -> Result<()> {
        let shown = &self.devices.panes.shown;
        if shown.ends(task_id) != ends {
            return Ok(());
        }
        let (port, token) = self
            .showable(task_id)
            .map_err(|why| self.pane_error(task_id, why))?;
        let mender = self.mender(task_id, within_limits(viewport));
        let reused = shown.get(task_id).filter(|pane| pane.port == port);
        let pane = match reused {
            Some(pane) if pictures_of(&pane, mender.clone()).await.is_ok() => pane,
            // Not shown yet, or its connection went: made anew.
            _ => pane_at(port, &token, mender)
                .await
                .map_err(|why| self.pane_error(task_id, why))?,
        };
        // Dropped outside the lock: it cancels the stream and closes the connection.
        drop(shown.kept(task_id, ends, pane));
        let record = records::record(&self.paths.data_dir, task_id, DevicePlatform::Android);
        records::touch(&record);
        Ok(())
    }

    /// What makes the link of the task's pane anew should its pictures, asked at the size of
    /// `view`, end by themselves.
    fn mender(&self, task_id: i64, view: Viewport) -> Mender {
        let panes = &self.devices.panes;
        Mender {
            task: task_id,
            view,
            shown: Arc::clone(&panes.shown),
            bus: panes.bus.clone(),
            data_dir: self.paths.data_dir.clone(),
            discovery: Arc::new(self.discovery()),
            tried: Arc::default(),
        }
    }

    /// The task's pane, if it is shown; why not if it is not.
    fn pane_shown(&self, task_id: i64) -> Result<Arc<Pane>> {
        if let Some(pane) = self.devices.panes.shown.get(task_id) {
            return Ok(pane);
        }
        let why = match self.showable(task_id) {
            Err(why) => why,
            Ok(_) => "it is not shown in the pane".to_string(),
        };
        Err(self.pane_error(task_id, why))
    }

    fn pane_send(&self, task_id: i64, pane: &Pane, event: &[u8]) -> Result<()> {
        pane.send(event)
            .map_err(|why| self.pane_error(task_id, why))
    }

    /// The user acted on the task's emulator: it is in use, and not to be stopped as unused.
    fn pane_used(&self, task_id: i64) {
        let record = records::record(&self.paths.data_dir, task_id, DevicePlatform::Android);
        records::touch(&record);
    }

    /// Why the task's emulator's pane could not do what was asked.
    fn pane_error(&self, task_id: i64, why: String) -> Error {
        match self.device_task(task_id, DevicePlatform::Android) {
            Ok(task) => refused(&task, DevicePlatform::Android, why),
            Err(error) => error,
        }
    }
}

impl Pane {
    /// A finger at fractions `x` and `y` of the picture as shown, on the panel.
    fn touch(&self, slot: u8, x: f64, y: f64, down: bool) -> Touch {
        let rotation = *lock(&self.rotation);
        let (x, y) = on_panel(x, y, rotation, self.panel);
        Touch { x, y, slot, down }
    }

    /// The sides of the picture as shown, in the panel's pixels: the panel's, swapped when the
    /// picture is turned sideways.
    fn sides(&self) -> (f64, f64) {
        let (width, height) = (f64::from(self.panel.0), f64::from(self.panel.1));
        if lock(&self.rotation).sideways() {
            (height, width)
        } else {
            (width, height)
        }
    }

    /// Takes a turn of the wheel, and sends what it does with the wheel's finger. Sent under the
    /// wheel's lock, as the grip and the lift are, so that the finger's moves go in the order
    /// they are made: a lift due never lands after the next scroll's press.
    fn wheel_turned(self: &Arc<Self>, input: &DeviceWheel) -> std::result::Result<(), String> {
        let room = Room {
            sides: self.sides(),
            dp: self.dp,
        };
        let mut wheel = lock(&self.wheel);
        let turned = wheel.turned(input, room);
        drop(
            self.runtime
                .spawn(wheel_lift(Arc::clone(self), wheel.turns)),
        );
        let sent: &[_] = match turned {
            Turned::Gathering | Turned::Held => &[],
            Turned::Pressed(from, grip) => &[(from, true), (grip, true)],
            Turned::Moved(to) => &[(to, true)],
            Turned::Lifted(to) => &[(to, true), (to, false)],
        };
        for &((x, y), down) in sent {
            self.send(&proto::touch_event(self.touch(WHEEL_SLOT, x, y, down)))?;
        }
        if matches!(turned, Turned::Pressed(..)) {
            drop(self.runtime.spawn(wheel_grip(Arc::clone(self))));
        }
        Ok(())
    }

    /// Sends an input event, opening the input call first if it is not open, or open no more.
    fn send(&self, event: &[u8]) -> std::result::Result<(), String> {
        let mut input = lock(&self.input);
        if let Some(open) = input.as_mut()
            && open.send(event).is_ok()
        {
            return Ok(());
        }
        let mut open = self.link.client_stream("streamInputEvent")?;
        let sent = open.send(event);
        *input = Some(open);
        sent
    }
}

/// Moves the wheel's finger on from just past the slop once [`GRIP`] is over, by all the scroll
/// since it pressed.
async fn wheel_grip(pane: Arc<Pane>) {
    tokio::time::sleep(GRIP).await;
    let mut wheel = lock(&pane.wheel);
    if let Some((x, y)) = wheel.gripped() {
        // Sent before the wheel is let go of, so that a turn after it is sent after it too.
        let on = pane.touch(WHEEL_SLOT, x, y, true);
        pane.send(&proto::touch_event(on)).ok();
    }
}

/// Makes a link to the emulator's gRPC on `port`, with `token`, learns its panel's size, and
/// asks for its pictures, made anew by `mender` should they end by themselves.
async fn pane_at(port: u16, token: &str, mender: Mender) -> std::result::Result<Arc<Pane>, String> {
    let link = link::connect(port, token, CONNECT_LIMIT).await?;
    let panel = panel_of(&link).await?;
    let pane = Arc::new(Pane {
        port,
        link,
        panel: (panel.width, panel.height),
        dp: dp_of(panel),
        rotation: Arc::default(),
        pictures: Mutex::default(),
        input: Mutex::default(),
        wheel: Mutex::default(),
        runtime: tokio::runtime::Handle::current(),
    });
    pictures_of(&pane, mender).await?;
    Ok(pane)
}

/// Asks for the pane's pictures at the size `mender` keeps, ending those asked before. Should
/// they end by themselves, `mender` makes the link anew.
async fn pictures_of(pane: &Arc<Pane>, mender: Mender) -> std::result::Result<(), String> {
    let view = mender.view;
    let format = proto::image_format(pixels(view, view.width), pixels(view, view.height));
    let asked = pane
        .link
        .server_stream("streamScreenshot", &format, link::CALL_LIMIT);
    let incoming = asked.await?;
    let (latest, seen) = watch::channel(None);
    let rotation = Arc::clone(&pane.rotation);
    let writer = tokio::spawn(write_pictures(
        mender.task,
        seen,
        mender.bus.clone(),
        rotation,
    ));
    let mut pictures = lock(&pane.pictures);
    let asked = pictures.as_ref().map_or(1, |(before, ..)| before + 1);
    let broken = Arc::downgrade(pane);
    let reader = tokio::spawn(async move {
        read_pictures(incoming, latest, &mender.tried).await;
        // Ended by itself: had the pane been hidden or forgotten, this would have been aborted.
        let ends = mender.shown.ends(mender.task);
        let broken = Broken {
            pane: broken,
            asked,
            ends,
        };
        drop(tokio::spawn(mend(mender, broken)));
    });
    *pictures = Some((asked, Aborting(reader), Aborting(writer)));
    Ok(())
}

/// Lifts the wheel's finger after [`WHEEL_LIFT`], unless it was turned again since its turn
/// `turns`.
async fn wheel_lift(pane: Arc<Pane>, turns: u64) {
    tokio::time::sleep(WHEEL_LIFT).await;
    let mut wheel = lock(&pane.wheel);
    if wheel.turns != turns {
        return;
    }
    if let Some((x, y)) = wheel.ended() {
        // Sent before the wheel is let go of, so that the next scroll's press comes after it.
        // Lifted even when the pane was hidden meanwhile, so that no finger stays down.
        let up = pane.touch(WHEEL_SLOT, x, y, false);
        pane.send(&proto::touch_event(up)).ok();
    }
}

/// The panel: from `getStatus`, else its size from a picture at full size.
async fn panel_of(link: &Link) -> std::result::Result<Panel, String> {
    let status = link.unary("getStatus", &[]).await?;
    if let Some(panel) = proto::panel(&status)? {
        return Ok(panel);
    }
    let full = link
        .unary("getScreenshot", &proto::image_format(0, 0))
        .await?;
    let image = proto::image(&full)?;
    let (width, height) = if image.rotation.sideways() {
        (image.height, image.width)
    } else {
        (image.width, image.height)
    };
    if width == 0 || height == 0 {
        return Err("its screen's size could not be read".to_string());
    }
    Ok(Panel {
        width,
        height,
        density: None,
    })
}

/// The panel's pixels a density-independent pixel: by its density, else as if it were
/// [`NARROWEST`] across.
fn dp_of(panel: Panel) -> f64 {
    match panel.density {
        Some(density) => f64::from(density) / 160.0,
        None => f64::from(panel.width.min(panel.height)) / NARROWEST,
    }
}

/// Reads the pictures as they come, keeping only the latest whole one for the writer. Each
/// that comes says the link works: the tries to make it anew are counted afresh.
async fn read_pictures(
    mut incoming: link::Incoming,
    latest: watch::Sender<Option<Arc<Image>>>,
    tried: &AtomicU32,
) {
    while let Ok(Some(message)) = incoming.next().await {
        let Ok(image) = proto::image(&message) else {
            continue;
        };
        tried.store(0, Ordering::Relaxed);
        // An empty one is a screen that is off: the last one stays shown.
        if is_whole(&image) {
            latest.send_replace(Some(Arc::new(image)));
        }
    }
}

/// Whether a picture has as many pixels as its size says, in RGB888.
fn is_whole(image: &Image) -> bool {
    let wanted = u64::from(image.width) * u64::from(image.height) * 3;
    wanted > 0 && image.pixels.len() as u64 == wanted
}

/// Writes the latest picture as a JPEG and publishes it, at most [`FRAMES_A_SECOND`] a second:
/// at [`MOVING`] while pictures keep coming, then once more at [`STILL`] once they stop.
async fn write_pictures(
    task_id: i64,
    mut seen: watch::Receiver<Option<Arc<Image>>>,
    bus: broadcast::Sender<DeviceEvent>,
    rotation: Arc<Mutex<Rotation>>,
) {
    let gap = Duration::from_secs(1) / FRAMES_A_SECOND;
    let mut pace = Pace::default();
    let mut next = tokio::time::Instant::now();
    loop {
        let came = if pace.sharp_due {
            tokio::time::timeout(SETTLE, seen.changed()).await
        } else {
            Ok(seen.changed().await)
        };
        let quality = match came {
            // The reader ended: the stream did.
            Ok(Err(_)) => return,
            Ok(Ok(())) => pace.came(Instant::now()),
            Err(_) => pace.settled(),
        };
        tokio::time::sleep_until(next).await;
        next = tokio::time::Instant::now() + gap;
        let image = seen.borrow_and_update().clone();
        let Some(image) = image else {
            continue;
        };
        *lock(&rotation) = image.rotation;
        if bus.receiver_count() == 0 {
            continue;
        }
        if let Some(frame) = framed(task_id, image, quality).await {
            bus.send(frame).ok();
        }
    }
}

/// Which quality the next picture is written at.
#[derive(Debug, Default)]
struct Pace {
    /// When the last picture came.
    last: Option<Instant>,
    /// Whether the last one was sent at [`MOVING`], to be sent again at [`STILL`] once still.
    sharp_due: bool,
}

impl Pace {
    /// A picture came at `now`: at [`MOVING`] if another came shortly before.
    fn came(&mut self, now: Instant) -> u8 {
        let moving = self
            .last
            .is_some_and(|last| now.duration_since(last) < SETTLE);
        self.last = Some(now);
        self.sharp_due = moving;
        if moving { MOVING } else { STILL }
    }

    /// No picture came for [`SETTLE`]: the last one again, at [`STILL`].
    fn settled(&mut self) -> u8 {
        self.sharp_due = false;
        STILL
    }
}

/// The picture as a JPEG at `quality`, written off the runtime.
async fn framed(task_id: i64, image: Arc<Image>, quality: u8) -> Option<DeviceEvent> {
    let (width, height) = (image.width, image.height);
    let data = tokio::task::spawn_blocking(move || jpeg(&image, quality))
        .await
        .ok()??;
    Some(DeviceEvent::Frame {
        task_id,
        data,
        width,
        height,
    })
}

/// An RGB888 picture as a JPEG at `quality`, in base64.
fn jpeg(image: &Image, quality: u8) -> Option<String> {
    let width = u16::try_from(image.width).ok()?;
    let height = u16::try_from(image.height).ok()?;
    let mut out = Vec::with_capacity(image.pixels.len() / 8);
    let encoder = jpeg_encoder::Encoder::new(&mut out, quality);
    encoder
        .encode(&image.pixels, width, height, jpeg_encoder::ColorType::Rgb)
        .ok()?;
    Some(base64::engine::general_purpose::STANDARD.encode(out))
}

/// Where fractions `x` and `y` of a picture turned by `rotation` land on a panel of `panel`
/// natural pixels: the picture is the panel turned, so its sides are the panel's swapped when
/// it is sideways.
fn on_panel(x: f64, y: f64, rotation: Rotation, panel: (u32, u32)) -> (i32, i32) {
    let (x, y) = (clamped(x), clamped(y));
    let (across, down) = match rotation {
        Rotation::Portrait => (x, y),
        Rotation::Landscape => (1.0 - y, x),
        Rotation::ReversePortrait => (1.0 - x, 1.0 - y),
        Rotation::ReverseLandscape => (y, 1.0 - x),
    };
    (on_side(across, panel.0), on_side(down, panel.1))
}

/// A fraction of a side of `side` pixels, as a pixel on it.
#[allow(
    clippy::cast_possible_truncation,
    reason = "a fraction from 0 to 1 of a panel's side is a few thousand pixels"
)]
fn on_side(fraction: f64, side: u32) -> i32 {
    let last = f64::from(side.saturating_sub(1));
    (fraction * f64::from(side)).round().min(last) as i32
}

/// `value` within 0 to 1; 0 for what is not a number.
fn clamped(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// `viewport` within what the pane may ask for, as the browser's is.
fn within_limits(viewport: Viewport) -> Viewport {
    let scale = if viewport.scale.is_finite() {
        viewport.scale.clamp(1.0, 3.0)
    } else {
        1.0
    };
    Viewport {
        width: viewport.width.clamp(100, MAX_SIDE),
        height: viewport.height.clamp(100, MAX_SIDE),
        scale,
    }
}

/// A side of `view`, in the screen's pixels, which pictures are asked for at.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a side and a scale within their limits give a few thousand pixels"
)]
fn pixels(view: Viewport, side: u32) -> u32 {
    (f64::from(side) * view.scale).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_on_the_picture_lands_on_the_panel_however_it_is_turned() {
        let panel = (1080, 2400);
        // The top right corner of the picture, a little inside.
        let (x, y) = (0.9, 0.1);
        assert_eq!(on_panel(x, y, Rotation::Portrait, panel), (972, 240));
        // Turned a quarter: the picture's top right is the panel's bottom right.
        assert_eq!(on_panel(x, y, Rotation::Landscape, panel), (972, 2160));
        assert_eq!(
            on_panel(x, y, Rotation::ReversePortrait, panel),
            (108, 2160)
        );
        assert_eq!(
            on_panel(x, y, Rotation::ReverseLandscape, panel),
            (108, 240)
        );
        // The edges stay on the panel, and what is not a number is its corner.
        assert_eq!(on_panel(1.0, 1.0, Rotation::Portrait, panel), (1079, 2399));
        assert_eq!(on_panel(f64::NAN, -2.0, Rotation::Portrait, panel), (0, 0));
    }

    /// A picture of 1000 by 2000 pixels, at 2.5 a dp: a slop of 50 pixels, edges of 160.
    const ROOM: Room = Room {
        sides: (1000.0, 2000.0),
        dp: 2.5,
    };

    #[test]
    fn the_wheel_presses_only_past_a_taps_slop_and_then_drags_by_all_of_it() {
        let scroll = DeviceWheel {
            x: 0.5,
            y: 0.6,
            dx: 0.0,
            dy: 0.01,
        };
        let mut wheel = Wheel::default();
        assert_eq!(wheel.turned(&scroll, ROOM), Turned::Gathering);
        assert_eq!(wheel.turned(&scroll, ROOM), Turned::Gathering);
        // Elsewhere, the scroll goes on from where it started: pressed there, the finger moves
        // just past the slop, 50 pixels up, where a list takes it over.
        let elsewhere = DeviceWheel {
            x: 0.3,
            y: 0.3,
            ..scroll
        };
        let Turned::Pressed(from, grip) = wheel.turned(&elsewhere, ROOM) else {
            panic!("pressed past the slop");
        };
        assert_eq!(from, (0.5, 0.6));
        assert!((grip.1 - 0.575).abs() < 1e-9, "{grip:?}");
        // While it grips, a turn sends nothing; once the grip is over, the finger goes on by
        // all of the scroll, the 60 pixels gathered and the 20 since.
        assert_eq!(wheel.turned(&scroll, ROOM), Turned::Held);
        let gripped = wheel.gripped().expect("down");
        assert!((gripped.1 - 0.535).abs() < 1e-9, "{gripped:?}");
        assert_eq!(wheel.gripped(), None, "once");
        let Turned::Moved(to) = wheel.turned(&scroll, ROOM) else {
            panic!("moved while down");
        };
        assert!((to.1 - 0.525).abs() < 1e-9, "{to:?}");
        assert_eq!(wheel.turns, 5);
        assert!(wheel.ended().is_some(), "lifted where it was dragged to");
        // A scroll too short to press is dropped as it ends, and the next starts afresh.
        assert_eq!(wheel.turned(&scroll, ROOM), Turned::Gathering);
        assert_eq!(wheel.ended(), None);
        assert_eq!(wheel.turned(&elsewhere, ROOM), Turned::Gathering);
        assert_eq!(wheel.gathered.map(|at| (at.x, at.y)), Some((0.3, 0.3)));
    }

    #[test]
    fn the_wheels_finger_stays_off_the_edges_and_grips_again_on_a_long_scroll() {
        // From the bottom edge, where a drag up would go home, it presses above it.
        let up = DeviceWheel {
            x: 0.01,
            y: 0.99,
            dx: 0.0,
            dy: 0.1,
        };
        let mut wheel = Wheel::default();
        let Turned::Pressed(from, grip) = wheel.turned(&up, ROOM) else {
            panic!("pressed past the slop");
        };
        assert!(
            (from.0 - 0.16).abs() < 1e-9 && (from.1 - 0.92).abs() < 1e-9,
            "{from:?}"
        );
        assert!((grip.1 - 0.895).abs() < 1e-9, "{grip:?}");
        // While it grips, a turn past the top's edge keeps it off the edge, down.
        let long = DeviceWheel { dy: 0.8, ..up };
        assert_eq!(wheel.turned(&long, ROOM), Turned::Held);
        let gripped = wheel.gripped().expect("down");
        assert!((gripped.1 - 0.08).abs() < 1e-9, "{gripped:?}");
        // Dragged on past the top's edge, it lifts there, and the next turn gathers afresh.
        let Turned::Lifted(at) = wheel.turned(&long, ROOM) else {
            panic!("lifted at the edge");
        };
        assert!((at.1 - 0.08).abs() < 1e-9, "{at:?}");
        assert_eq!(wheel.at, None);
        assert_eq!(
            wheel.turned(&DeviceWheel { dy: 0.01, ..up }, ROOM),
            Turned::Gathering
        );
        // What is not a number lifts the finger rather than sending it to a corner.
        let mut wheel = Wheel::default();
        assert!(matches!(wheel.turned(&up, ROOM), Turned::Pressed(..)));
        assert!(wheel.gripped().is_some());
        let wild = DeviceWheel { dy: f64::NAN, ..up };
        assert!(matches!(wheel.turned(&wild, ROOM), Turned::Lifted(..)));
    }

    #[test]
    fn a_scroll_keeps_to_one_axis_from_its_press_to_its_lift() {
        // Twice as far up as sideways, in pixels: it keeps to up and down.
        let drifting = DeviceWheel {
            x: 0.5,
            y: 0.5,
            dx: 0.04,
            dy: 0.04,
        };
        let mut wheel = Wheel::default();
        let Turned::Pressed(from, grip) = wheel.turned(&drifting, ROOM) else {
            panic!("pressed past the slop");
        };
        assert_eq!(from, (0.5, 0.5));
        assert_eq!(grip.0, 0.5, "never sideways: {grip:?}");
        assert!((grip.1 - 0.475).abs() < 1e-9, "{grip:?}");
        // A turn sideways alone moves it nowhere, gripping or not.
        let sideways = DeviceWheel {
            dx: 0.1,
            dy: 0.0,
            ..drifting
        };
        assert_eq!(wheel.turned(&sideways, ROOM), Turned::Held);
        let gripped = wheel.gripped().expect("down");
        assert!(
            gripped.0.to_bits() == 0.5_f64.to_bits() && (gripped.1 - 0.435).abs() < 1e-9,
            "{gripped:?}"
        );
        assert_eq!(wheel.turned(&sideways, ROOM), Turned::Moved(gripped));
        // Lifted, the next scroll chooses afresh: more than twice as far sideways, it keeps to
        // sideways.
        assert!(wheel.ended().is_some());
        let across = DeviceWheel {
            dx: 0.09,
            dy: 0.02,
            ..drifting
        };
        let Turned::Pressed(_, grip) = wheel.turned(&across, ROOM) else {
            panic!("pressed past the slop");
        };
        assert!(
            (grip.0 - 0.45).abs() < 1e-9 && grip.1.to_bits() == 0.5_f64.to_bits(),
            "{grip:?}"
        );
        let up = DeviceWheel {
            dx: 0.0,
            dy: 0.1,
            ..drifting
        };
        assert_eq!(wheel.turned(&up, ROOM), Turned::Held);
        let gripped = wheel.gripped().expect("down");
        assert!(
            (gripped.0 - 0.36).abs() < 1e-9 && gripped.1.to_bits() == 0.5_f64.to_bits(),
            "{gripped:?}"
        );
    }

    #[test]
    fn a_hide_knows_of_a_show_under_way_until_it_is_done() {
        let shown = Shown::default();
        let (pane, asked) = shown.end(7);
        assert!(pane.is_none() && !asked, "neither shown nor asked for");
        let gate = shown.gate(7);
        let (asking, ends) = shown.asking(7);
        assert_eq!(ends, 1);
        let (pane, asked) = shown.end(7);
        assert!(pane.is_none() && asked, "a show under way");
        drop(asking);
        drop(gate);
        assert!(!shown.end(7).1, "done");
        shown.prune(7);
        assert!(lock(&shown.gates).is_empty() && lock(&shown.tasks).is_empty());
    }

    #[test]
    fn a_tasks_gate_and_ends_go_once_nothing_is_shown_or_under_way() {
        let shown = Shown::default();
        let gate = shown.gate(7);
        drop(shown.end(7));
        shown.prune(7);
        assert_eq!(shown.ends(7), 1, "kept while a show holds the gate");
        drop(gate);
        shown.prune(7);
        assert_eq!(shown.ends(7), 0);
        assert!(lock(&shown.gates).is_empty() && lock(&shown.tasks).is_empty());
    }

    #[test]
    fn the_wheels_room_follows_the_panels_density() {
        let panel = Panel {
            width: 1080,
            height: 2400,
            density: Some(420),
        };
        assert!((dp_of(panel) - 2.625).abs() < 1e-9);
        let unsaid = Panel {
            density: None,
            ..panel
        };
        assert!((dp_of(unsaid) - 3.0).abs() < 1e-9, "as if 360 across");
    }

    #[test]
    fn pictures_come_sharp_unless_they_keep_coming() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut pace = Pace::default();
        assert_eq!(pace.came(at(0)), STILL, "one picture is a still screen");
        assert!(!pace.sharp_due);
        assert_eq!(pace.came(at(33)), MOVING);
        assert!(pace.sharp_due, "sent again sharp once still");
        assert_eq!(pace.settled(), STILL);
        assert!(!pace.sharp_due);
        assert_eq!(
            pace.came(at(1000)),
            STILL,
            "long after, a change on its own"
        );
    }

    #[test]
    fn the_pane_asks_within_its_limits_at_its_scale() {
        let asked = within_limits(Viewport {
            width: 400,
            height: 9000,
            scale: f64::NAN,
        });
        assert_eq!((asked.width, asked.height), (400, MAX_SIDE));
        let view = Viewport {
            width: 412,
            height: 915,
            scale: 2.0,
        };
        assert_eq!(
            (pixels(view, view.width), pixels(view, view.height)),
            (824, 1830)
        );
    }

    #[test]
    fn a_picture_is_written_as_a_jpeg_of_its_size_and_never_shown_in_debug() {
        let image = Image {
            width: 16,
            height: 8,
            rotation: Rotation::Portrait,
            pixels: bytes::Bytes::from(vec![200u8; 16 * 8 * 3]),
        };
        assert!(is_whole(&image));
        let written = jpeg(&image, STILL).expect("writes");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(written)
            .expect("base64");
        assert_eq!(&bytes[..2], [0xff, 0xd8], "a JPEG");
        let short = Image {
            pixels: bytes::Bytes::from(vec![0u8; 10]),
            ..image
        };
        assert!(!is_whole(&short));
        let frame = DeviceEvent::Frame {
            task_id: 1,
            data: "c2VjcmV0".to_string(),
            width: 16,
            height: 8,
        };
        assert!(!format!("{frame:?}").contains("c2VjcmV0"));
    }

    #[test]
    fn events_are_written_as_front_ends_read_them() {
        let shown = DeviceEvent::Show {
            task_id: 3,
            session_id: 7,
        };
        assert_eq!(
            serde_json::to_value(shown).expect("serialises"),
            serde_json::json!({ "kind": "show", "task_id": 3, "session_id": 7 })
        );
        let frame = DeviceEvent::Frame {
            task_id: 3,
            data: "AA==".to_string(),
            width: 2,
            height: 4,
        };
        assert_eq!(
            serde_json::to_value(frame).expect("serialises"),
            serde_json::json!({ "kind": "frame", "task_id": 3, "data": "AA==", "width": 2, "height": 4 })
        );
        assert_eq!(
            serde_json::to_value(DeviceEvent::Hidden { task_id: 3 }).expect("serialises"),
            serde_json::json!({ "kind": "hidden", "task_id": 3 })
        );
    }
}
