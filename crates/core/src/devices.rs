//! An iOS Simulator and an Android emulator for each task, in windows of their own (#716).
//!
//! An agent building a mobile app has no device of its task's own otherwise: its tools reach
//! for whatever is booted, two tasks building one app install over each other, `simctl …
//! booted` takes any simulator, and `adb` refuses to choose when several emulators run. So
//! each task gets one of each, started, written down and stopped as its Chrome is
//! (`browser.rs`, `browser/process.rs`).
//!
//! - **Picked once, made per task.** The settings name a device type and runtime for iOS
//!   (`ios_device_type`, `ios_runtime`) and an Android virtual device (`android_avd`); a
//!   platform with nothing picked has no device. A task's device is made on first use (the
//!   command line, the window, or an agent's `show_browser`) and stays what it was made as
//!   when the pick changes since: what was installed on it is the task's.
//! - **iOS** (`ios.rs`, through `xcrun simctl`): a simulator of the default device set, named
//!   after the task (`<repository>/<task> (Swarmed)`), made with `simctl create`, which prints
//!   its UDID, kept in `devices/<task>/ios/udid`. The default set and not one of Swarmed's own
//!   (`--set`): Device Hub and Safari's Web Inspector are reported to show only that one. Booted
//!   with `simctl bootstatus <udid> -b`, which waits; stopped with `simctl shutdown`, and
//!   deleted with `simctl delete` as its task goes. Its window is opened, and brought forward,
//!   with `open "devices://device/open?id=<udid>"` (Device Hub, Xcode 27), or where no app
//!   takes that address with `open -a Simulator --args -CurrentDeviceUDID <udid>`; for an
//!   agent, it is opened all the same, behind what the user is doing (`open -g`). Its data
//!   is in `~/Library/Developer/CoreSimulator/Devices/<udid>`. A simulator whose UDID is gone
//!   (deleted by hand), or that can no longer run (its runtime removed), is made again; one
//!   that can no longer run is deleted once the new one is made. Without an `xcrun` that
//!   answers, as on Linux, iOS is refused with why.
//! - **Android** (`android.rs`): each task runs an AVD of its own, `swarmed_<task id>`, in
//!   `devices/<task>/android/avd/`: the picked AVD's `.ini` and `config.ini` copied, not its
//!   data, so its system image stays shared and what one task installs never meets another's.
//!   The emulator runs as `emulator -avd swarmed_<id> -port <port> -no-metrics`, with
//!   `-no-snapshot` unless `android_quick_boot` is on, and `ANDROID_AVD_HOME` on that folder;
//!   its output goes to `android/emulator.log`. Its serial is `emulator-<port>`. Where
//!   `android_display` draws it in the Device pane (`pane.rs`), it runs without a window, with
//!   `-no-window -grpc <port + 3000> -grpc-use-token`: the pane draws and drives it through that
//!   gRPC, which asks for the token the emulator writes in its discovery file, so that no
//!   emulator of Swarmed's has a gRPC anyone who reaches its port drives. The token is read from
//!   the emulator's file each time, held in memory only while the pane is connected, never
//!   written, logged or given to an agent (`android/discovery.rs`). One in a window of its own
//!   has no gRPC, as before the pane.
//!   How it is shown is decided at its start, kept beside its AVD (`records.rs`), and told as
//!   [`DeviceState::windowed`] and on its sidebar mark ([`DeviceMark::windowed`]), which the
//!   header's menu follows; a change of the setting applies at its next start, which boots it
//!   afresh. Its Device pane lets go of it as it is stopped or a start ends it, and at the
//!   next look once it ended by itself or was stopped elsewhere (`Core::pane_forget`). The port
//!   is the task's (`android/port`), an even one of 5554 to 5682, up to 5584 where it can be,
//!   held only while its emulator runs (`android/ports.rs`), the pane's with its gRPC's port
//!   free; moved to another when something else took it, before the start or as it starts (one
//!   whose ports are taken runs unseen, or with its gRPC out of reach, and is ended), or when
//!   another task was given it while this one's did not run. It counts as ready when
//!   `adb -s <serial> shell getprop sys.boot_completed` prints `1` and `/sdcard` takes a write.
//!   It is stopped with `adb -s <serial> emu kill` once its console says it is
//!   the task's, then by signals to its process alone: never to its group, where the first
//!   emulator keeps the one `netsimd` that carries every emulator's Wi-Fi. The SDK is the
//!   `android_sdk` setting, else `ANDROID_HOME` or `ANDROID_SDK_ROOT` of the environment
//!   Swarmed was started with (an app opened from the Finder has none of the shell's), else
//!   where Android Studio puts it. Its window cannot be brought forward without `unsafe` code or
//!   the Accessibility permission, so only the simulator's is. A running emulator takes 6 to 7 GB
//!   of memory. A task's AVD takes about 1.4 GB of disk, about 5.3 GB with a quick-boot
//!   snapshot. The emulator also writes `~/.android/modem-nv-ram-<port>` for each console port:
//!   it belongs to the port, not the task, and whichever emulator next takes the port reads it.
//! - **A new device means new variables.** Made, or made again, or moved to another port, a
//!   device has another id than the task's sessions were started with, as has a task whose
//!   port pair another task took: those running in any Swarmed are started again between turns
//!   with everything a start works out anew, their variables, servers and guidance
//!   (`Core::restart_with_new_environment`), as for a new secret. The Swarmed that made, moved
//!   or took it does so at once, every other at its next look (`agents.rs`).
//! - **Written down as a stack is** (`records.rs`), under `run/devices/`: `<task>-ios` holds
//!   the UDID and whether it is `booting` or `ready`; `<task>-android.pid` the emulator's
//!   process, when it started (`process::keep`), its port, and the same word. A Swarmed that
//!   ended without stopping a device finds it again that way. What a sidebar shows is read from
//!   these alone, never from `simctl` ([`DeviceMark`]), and every change of them is told
//!   ([`AgentEvent::TreeChanged`]). One start of a task's device at a time, across Swarmeds:
//!   under `run/devices/<task>-<platform>.lock`, as a browser's, deleted as the task goes
//!   unless a start holds it at that moment.
//! - **Drawn booting from the first moment.** Making a device (`simctl create`, the AVD's
//!   copy) takes a while before anything of it runs: its record says `making` meanwhile, counted
//!   toward `max_devices` and marked as booting, and is forgotten as the start ends, however it
//!   ends, unless the device was written down as running (`Making`). Stopped while it is
//!   made, the start is refused. One that no start holds any more is forgotten at the house's
//!   next look.
//! - **At most `max_devices` run at once**, counted from the records under
//!   `run/devices/start.lock`, where the emulator's port is picked too: a booted device takes
//!   gigabytes of memory. Past it a start is refused with why, never by stopping another.
//! - **Booted by the agent's own tools.** `xcodebuild test -destination id=<udid>` and
//!   `XcodeBuildMCP` boot the task's simulator themselves, with nothing written of it. Stopping the
//!   task's devices shuts it down all the same, by the UDID in `ios/udid`, wherever `simctl`
//!   has it up; and the house writes one it finds up down as running, ready if booted, so that
//!   it is marked, counted toward `max_devices`, and stopped as any.
//! - **Stopped** when its task is put away or removed (and deleted with its folder then), when
//!   Swarmed quits (the first Swarmed to arrive stops every one, any other those it started
//!   that are still what it started: not one stopped since and started again by another; all
//!   at once, as an emulator can take 40 seconds), and after sitting unused for
//!   `device_idle_minutes`: none of the task's sessions recorded anything, and nobody started
//!   it or brought it forward (which touch its record), for that long.
//! - **Looked after every 30 seconds** ([`follow_devices`]). Every Swarmed starts its sessions
//!   again whose agents name other ids of their task's devices than it has now (`agents.rs`),
//!   and tells its front ends when the devices written down as running differ from its last
//!   look: one that ended by itself (its window closed, a crash) is forgotten as its record is
//!   read, which says nothing. The first Swarmed, besides, forgets what is written of a
//!   simulator no longer running, writes down a task's simulator found up, settles a record
//!   left booting that no start holds (by a Swarmed that went as it waited: ready once the
//!   device has booted, stopped once it has had longer than a boot is given), and stops the
//!   devices of tasks that are gone and those left unused.
//! - **Chats get no device**: they build no app. A group's task does.

pub(crate) mod agents;
mod android;
mod choices;
mod ios;
mod pane;
mod records;
pub(crate) mod run;
mod servers;

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

pub use choices::{AndroidChoices, DeviceChoice, DeviceChoices, IosChoices};
pub use pane::{DeviceEvent, DeviceKey, DeviceTouch, DeviceWheel};
pub(crate) use records::{emulator_pids, simulators_named};

use crate::account_usage::seconds_now;
use crate::agent::AgentEvent;
use crate::browser::lock_within;
use crate::error::{Error, Result};
use crate::settings::AndroidDisplay;
use crate::store::Task;
use crate::{Core, lock};
use records::{Running, Stage};
use run::together;

/// How many tasks' devices may run at once, as the settings take it (`max_devices`).
pub const DEVICE_LIMITS: RangeInclusive<usize> = 1..=8;

/// How many tasks' devices may run at once unless the settings say otherwise.
pub const DEVICES_AT_ONCE: usize = 2;

/// How often [`follow_devices`] looks after the devices.
const LOOK_EVERY: Duration = Duration::from_secs(30);

/// How long a device is given to boot.
const BOOT_LIMIT: Duration = Duration::from_secs(300);

/// How long a start waits for another Swarmed that is starting the same task's device: as long
/// as that one may take, booting, and trying the emulator's ports.
const START_WAIT: Duration = Duration::from_secs(420);

/// How long a start waits for another that counts the devices that run.
const COUNT_WAIT: Duration = Duration::from_secs(30);

/// What is said when a platform has no device picked.
const NOT_PICKED: &str = "no device is picked for it: pick one in Settings";

/// Every simulator `simctl` lists, by UDID, with its state.
type States = HashMap<String, String>;

/// What a look saw: the devices written down as running, and those being made.
type Seen = (Vec<Running>, Vec<(i64, DevicePlatform)>);

/// One of the two kinds of device a task can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DevicePlatform {
    /// An iOS Simulator.
    Ios,
    /// An Android emulator.
    Android,
}

impl DevicePlatform {
    /// Both, iOS first.
    pub(crate) const ALL: [Self; 2] = [Self::Ios, Self::Android];

    /// How it is written in the names of its files.
    fn key(self) -> &'static str {
        match self {
            Self::Ios => "ios",
            Self::Android => "android",
        }
    }
}

impl fmt::Display for DevicePlatform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Ios => "iOS",
            Self::Android => "Android",
        })
    }
}

/// How a task's device stands, as written down: nothing here asks the simulator or the
/// emulator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "what front ends read of a device, each fact apart from the others"
)]
pub struct DeviceState {
    /// The task it belongs to.
    pub task_id: i64,
    /// Which of the task's devices it is.
    pub platform: DevicePlatform,
    /// Whether the task's device has been made: a simulator of its own, or an AVD.
    pub made: bool,
    /// Whether it runs, booted or booting, here or in another Swarmed; or is being made, to boot.
    pub running: bool,
    /// Whether it has booted.
    pub ready: bool,
    /// The simulator's UDID, or the emulator's serial (`emulator-<port>`), once made.
    pub id: Option<String>,
    /// Its name, once made.
    pub name: Option<String>,
    /// Whether it runs, or would start, in a window of its own rather than in the Device pane:
    /// an iOS Simulator always; an Android emulator as it was started while it runs, else as
    /// the settings say (`android_display`).
    pub windowed: bool,
}

/// A running device, as the sidebar marks it: running work is never hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DeviceMark {
    /// Which of the task's devices runs.
    pub platform: DevicePlatform,
    /// Whether it has booted; it boots while not.
    pub ready: bool,
    /// Whether it runs in a window of its own rather than in the Device pane, as
    /// [`DeviceState::windowed`] says: an emulator as it was started, whatever the settings
    /// say since; one still being made as the settings would start it.
    pub windowed: bool,
}

/// The ids of a task's devices already made, for its sessions' variables: `None` for a
/// platform whose device is not made.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DeviceIds {
    /// The simulator's UDID.
    pub(crate) ios: Option<String>,
    /// The emulator's serial, `emulator-<port>`.
    pub(crate) android: Option<String>,
}

/// One start at a time per task and platform, in this process.
type Gates = HashMap<(i64, DevicePlatform), Arc<tokio::sync::Mutex<()>>>;

/// A device this process started, which it stops as it quits.
#[derive(Debug)]
struct Ours {
    /// The emulator's process, to end and reap.
    child: Option<Child>,
    /// When its record was written first: a start since, by any Swarmed, writes another.
    record_made: Option<SystemTime>,
}

/// What this process knows of the tasks' devices beyond their records.
#[derive(Debug, Default)]
pub(crate) struct Devices {
    /// One start at a time per task and platform, in this process.
    gates: Mutex<Gates>,
    /// The devices this process started, which it stops as it quits, as long as they are what
    /// it started.
    started: Mutex<HashMap<(i64, DevicePlatform), Ours>>,
    /// Where the user's own Android virtual devices are, when not where the emulator keeps
    /// them (tests).
    avd_home: Option<PathBuf>,
    /// Where emulators write their discovery files, when not where the emulator does (tests).
    discovery_dir: Option<PathBuf>,
    /// The devices written down as running, and as being made, at the last look, to tell front
    /// ends when that changes.
    seen: Mutex<Seen>,
    /// The devices this process writes down as being made, until the start counts them again
    /// to boot them ([`Core::counted`]).
    making: Mutex<HashSet<(i64, DevicePlatform)>>,
    /// The Android emulators drawn in the Device pane: their pictures and input (`pane.rs`).
    panes: pane::Panes,
}

/// A start's device written down as being made. Forgotten as the start ends, however it ends
/// (refused, failed, or given up by whoever asked), unless the device was written down as
/// running meanwhile; and before the start's lock is let go of, which goes after it.
struct Making<'a> {
    core: &'a Core,
    task: i64,
    platform: DevicePlatform,
}

impl Drop for Making<'_> {
    fn drop(&mut self) {
        let key = (self.task, self.platform);
        lock(&self.core.devices.making).remove(&key);
        let record = records::record(&self.core.paths.data_dir, self.task, self.platform);
        if records::forget_making(&record) {
            self.core.devices_changed();
        }
    }
}

impl Devices {
    fn gate(&self, task: i64, platform: DevicePlatform) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(lock(&self.gates).entry((task, platform)).or_default())
    }

    /// Notes that this process started the task's device, whose record in `data_dir` is
    /// written.
    fn started(&self, data_dir: &Path, task: i64, platform: DevicePlatform, child: Option<Child>) {
        let record_made = records::made_at(&records::record(data_dir, task, platform));
        let ours = Ours { child, record_made };
        lock(&self.started).insert((task, platform), ours);
    }

    /// The devices this process started, as they are now.
    fn started_here(&self) -> Vec<(i64, DevicePlatform)> {
        lock(&self.started).keys().copied().collect()
    }

    /// Forgets that this process started the device, handing its process back if it has one.
    fn take(&self, task: i64, platform: DevicePlatform) -> Option<Child> {
        let ours = lock(&self.started).remove(&(task, platform));
        ours.and_then(|ours| ours.child)
    }

    /// Forgets the devices this process started that are no longer what it started: an
    /// emulator whose process ended, reaped; and any device whose record in `data_dir` is gone
    /// or written anew, stopped by whoever, and perhaps started again since by another
    /// Swarmed, whose it is then. Returns those it forgot.
    fn reap(&self, data_dir: &Path) -> Vec<(i64, DevicePlatform)> {
        let mut started = lock(&self.started);
        let gone = started.extract_if(|&(task, platform), ours| {
            let record = records::record(data_dir, task, platform);
            let runs = |child: &mut Child| matches!(child.try_wait(), Ok(None));
            !(ours.child.as_mut().is_none_or(runs)
                && record.exists()
                && records::made_at(&record) == ours.record_made)
        });
        gone.map(|(key, _)| key).collect()
    }
}

impl Core {
    /// Looks for the user's own Android virtual devices in `dir`, instead of where the emulator
    /// keeps them (`ANDROID_AVD_HOME`, else `~/.android/avd`).
    pub fn set_android_avd_home(&mut self, dir: PathBuf) {
        self.devices.avd_home = Some(dir);
    }

    /// Looks for the emulators' discovery files, which name their gRPC's port and token, in
    /// `dir` alone, instead of where the emulator writes them (`android/discovery.rs`).
    pub fn set_android_discovery_dir(&mut self, dir: PathBuf) {
        self.devices.discovery_dir = Some(dir);
    }

    /// How the task's device stands, as written down, without starting or asking it.
    pub fn device_state(&self, task_id: i64, platform: DevicePlatform) -> Result<DeviceState> {
        let task = self.device_task(task_id, platform)?;
        Ok(self.device_state_of(&task, platform))
    }

    /// Opens the task's device for the user: makes it on first use, boots it, and opens its
    /// window, or brings the simulator's forward if it runs already. Refused for a chat, for a
    /// platform with no device picked, and past `max_devices`.
    pub async fn device_open(&self, task_id: i64, platform: DevicePlatform) -> Result<DeviceState> {
        self.device_up(task_id, platform, true).await
    }

    /// Starts the task's device for an agent, as [`Core::device_open`] does, without bringing
    /// a window forward: an agent's tools never take the focus from what the user is doing.
    pub(crate) async fn device_for_agent(
        &self,
        task_id: i64,
        platform: DevicePlatform,
    ) -> Result<DeviceState> {
        self.device_up(task_id, platform, false).await
    }

    /// Stops the task's device, wherever it was started. What it is and holds stays.
    pub async fn device_stop(&self, task_id: i64, platform: DevicePlatform) -> Result<()> {
        let task = self.device_task(task_id, platform)?;
        match self.stop_device(task.id, platform).await {
            Some(note) => Err(refused(&task, platform, note)),
            None => Ok(()),
        }
    }

    /// Stops every task's devices, for when the first Swarmed to arrive quits: every one
    /// written down, by any Swarmed, and every task's simulator up with nothing written of it.
    /// All at once.
    pub async fn devices_stop_all(&self) {
        let data = &self.paths.data_dir;
        let named = simulators_named(&self.paths);
        let states = self.simulator_states(!named.is_empty()).await;
        self.simulators_adopted(&named, states.as_ref());
        let running = records::all_running(data);
        together(
            running
                .iter()
                .map(|one| self.stop_device(one.task, one.platform)),
        )
        .await;
    }

    /// Stops the devices this process started, and no others: not one stopped since, by
    /// whoever, nor one another Swarmed started again in its place. All at once.
    pub async fn devices_stop_started(&self) {
        let making: Vec<_> = lock(&self.devices.making).drain().collect();
        for (task, platform) in making {
            records::forget_making(&records::record(&self.paths.data_dir, task, platform));
        }
        self.panes_gone(self.devices.reap(&self.paths.data_dir));
        let started = self.devices.started_here();
        together(
            started
                .into_iter()
                .map(|(task, platform)| self.stop_device(task, platform)),
        )
        .await;
    }

    /// Looks after the devices: every Swarmed starts its sessions again for a device made or
    /// moved elsewhere and tells its front ends when those written down as running changed
    /// since its last look, and the one that keeps house tends them (`Core::devices_tended`).
    pub async fn devices_look(&self) -> Result<()> {
        // Every Swarmed forgets what it started that was stopped elsewhere.
        let reaped = self.devices.reap(&self.paths.data_dir);
        // And starts its sessions again for a device made or moved elsewhere (`agents.rs`).
        self.restart_all_on_new_devices();
        let tended = self.devices_tended().await;
        self.devices_seen(&reaped);
        tended
    }

    /// Tells every front end that the devices written down as running changed since the last
    /// look, or that this process `reaped` one: an emulator that ended by itself (its window
    /// closed, a crash) is forgotten as its record is next read, which tells nobody. The Device
    /// pane of an emulator reaped, or gone since the last look, is ended.
    fn devices_seen(&self, reaped: &[(i64, DevicePlatform)]) {
        let data = &self.paths.data_dir;
        let now = (records::all_running(data), records::all_making(data));
        let before = std::mem::replace(&mut *lock(&self.devices.seen), now.clone());
        self.panes_gone(reaped.iter().copied().chain(gone(&before.0, &now.0)));
        if !reaped.is_empty() || before != now {
            self.devices_changed();
        }
    }

    /// Ends the Device panes of the emulators among `devices`, which stop, ended, or are
    /// forgotten: no pane holds on to an emulator that is not there.
    fn panes_gone(&self, devices: impl IntoIterator<Item = (i64, DevicePlatform)>) {
        devices
            .into_iter()
            .filter(|&(_, platform)| platform == DevicePlatform::Android)
            .for_each(|(task, _)| self.pane_forget(task));
    }

    /// Tends the devices, for the Swarmed that keeps house: one written down as being made that
    /// no start holds is forgotten; a task's simulator found up with nothing written of it is
    /// written down; what is written of one no longer running is forgotten; one written down as
    /// booting that no start holds is settled; and one whose task is gone, or that sat unused
    /// longer than the settings allow, is stopped. One being started is left.
    async fn devices_tended(&self) -> Result<()> {
        if lock(&self.house).is_none() {
            return Ok(());
        }
        self.making_left();
        let minutes = self.settings()?.device_idle_minutes;
        let named = simulators_named(&self.paths);
        let mut running = records::all_running(&self.paths.data_dir);
        let ios = running
            .iter()
            .any(|one| one.platform == DevicePlatform::Ios);
        let states = self.simulator_states(ios || !named.is_empty()).await;
        running.extend(self.simulators_adopted(&named, states.as_ref()));
        let mut settled = Vec::new();
        for one in self.still_standing(running, states.as_ref()) {
            settled.extend(self.booting_settled(one, states.as_ref()).await);
        }
        let due: Vec<bool> = settled
            .iter()
            .map(|one| self.device_due(one, minutes))
            .collect::<Result<_>>()?;
        let stops = settled.iter().zip(due).filter(|(_, due)| *due);
        together(stops.map(|(one, _)| self.stop_device(one.task, one.platform))).await;
        Ok(())
    }

    /// Forgets what is written of a device being made that no start holds: one left by a
    /// Swarmed that went as it made it.
    fn making_left(&self) {
        let data = &self.paths.data_dir;
        let left = records::all_making(data)
            .into_iter()
            .filter(|&(task, platform)| !records::busy(data, task, platform));
        let forgot = left
            .filter(|&(task, platform)| {
                records::forget_making(&records::record(data, task, platform))
            })
            .count();
        if forgot > 0 {
            self.devices_changed();
        }
    }

    /// Stops both of the task's devices, at once, as it is put away or removed. Returns what
    /// did not work, to be said.
    pub(crate) async fn stop_devices(&self, task: i64) -> Vec<String> {
        let stops = DevicePlatform::ALL.map(|platform| self.stop_device(task, platform));
        together(stops).await.into_iter().flatten().collect()
    }

    /// Stops the task's devices and deletes them, its simulator and its folder, for a task that
    /// goes. A simulator that could not be deleted keeps the folder that names it, for the
    /// clean-up to list. Returns what did not work, to be said.
    pub(crate) async fn device_forget(&self, task: i64) -> Vec<String> {
        let mut notes = self.stop_devices(task).await;
        records::forget_start_locks(&self.paths.data_dir, task);
        let udid = records::read_id(&records::udid_file(&self.paths, task));
        if let Some(note) = self.simulator_delete(udid.as_deref()).await {
            notes.push(note);
            return notes;
        }
        match std::fs::remove_dir_all(self.paths.device(task)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                notes.push(format!("its devices' folder could not be deleted: {error}"));
            }
            _ => {}
        }
        notes
    }

    /// The task's running devices, as written down, for the sidebar: one being made is booting.
    pub(crate) fn device_marks(&self, task: i64) -> Vec<DeviceMark> {
        DevicePlatform::ALL
            .into_iter()
            .filter_map(|platform| self.device_mark(task, platform))
            .collect()
    }

    /// The task's device on `platform` as the sidebar marks it, if it runs or is being made.
    fn device_mark(&self, task: i64, platform: DevicePlatform) -> Option<DeviceMark> {
        let data = &self.paths.data_dir;
        let running = records::running(data, task, platform);
        let ready = match &running {
            Some(one) => one.stage == Stage::Ready,
            None if records::is_making(&records::record(data, task, platform)) => false,
            None => return None,
        };
        let windowed = self.windowed(task, platform, running.is_some());
        Some(DeviceMark {
            platform,
            ready,
            windowed,
        })
    }

    /// The ids of the task's devices already made, from what is written in its folder.
    pub(crate) fn device_ids(&self, task: i64) -> DeviceIds {
        DeviceIds {
            ios: self.made_id(task, DevicePlatform::Ios),
            android: self.made_id(task, DevicePlatform::Android),
        }
    }

    /// Starts the task's device, making it first if it is not, and opens its window if
    /// `raise`.
    async fn device_up(
        &self,
        task_id: i64,
        platform: DevicePlatform,
        raise: bool,
    ) -> Result<DeviceState> {
        let task = self.device_task(task_id, platform)?;
        if self.device_project(&task)?.chats {
            return Err(refused(&task, platform, "a chat has no device".to_string()));
        }
        let gate = self.devices.gate(task.id, platform);
        let _one_at_a_time = gate.lock().await;
        let held = records::start_lock(&self.paths.data_dir, task.id, platform);
        let _starting = lock_within(&held, START_WAIT).await?.ok_or_else(|| {
            let reason = "another Swarmed is still starting it".to_string();
            refused(&task, platform, reason)
        })?;
        let _making = self.device_making(&task, platform).await?;
        match platform {
            DevicePlatform::Ios => self.simulator_up(&task, raise).await?,
            DevicePlatform::Android => self.emulator_up(&task).await?,
        }
        records::touch(&records::record(&self.paths.data_dir, task.id, platform));
        // A task that was put away is worked on again.
        self.bring_back(task.id)?;
        Ok(self.device_state_of(&task, platform))
    }

    /// Writes the task's device down as being made, if it is not made yet and can be, once
    /// there is room for one more: drawn booting, and counted, until it is written down as
    /// running. What forgets it again as the start ends.
    async fn device_making(
        &self,
        task: &Task,
        platform: DevicePlatform,
    ) -> Result<Option<Making<'_>>> {
        let data = &self.paths.data_dir;
        let made = match platform {
            DevicePlatform::Ios => {
                records::read_id(&records::udid_file(&self.paths, task.id)).is_some()
            }
            DevicePlatform::Android => android::made(
                &records::avd_home(&self.paths, task.id),
                &android::avd_id(task.id),
            ),
        };
        if made
            || records::running(data, task.id, platform).is_some()
            || !self.device_makeable(platform)?
        {
            return Ok(None);
        }
        let record = records::record(data, task.id, platform);
        let written = || {
            records::keep_making(&record);
            Ok(())
        };
        self.counted(task, platform, written).await?;
        lock(&self.devices.making).insert((task.id, platform));
        self.devices_changed();
        Ok(Some(Making {
            core: self,
            task: task.id,
            platform,
        }))
    }

    /// Whether a device can be made on `platform`: one is picked, and its tools are found.
    /// Otherwise the start is refused with why, before anything is written.
    fn device_makeable(&self, platform: DevicePlatform) -> Result<bool> {
        let settings = self.settings()?;
        Ok(match platform {
            DevicePlatform::Ios => {
                !settings.ios_device_type.is_empty() && ios::Simctl::find(&self.tool_dirs).is_some()
            }
            DevicePlatform::Android => !settings.android_avd.is_empty() && self.sdk().is_ok(),
        })
    }

    /// Takes the count of the devices that run, and of those being made, and does `then` if
    /// one more may: under one lock across Swarmeds, so that two starts never both take the
    /// last place, nor one port. A start whose device was stopped while it was made is refused.
    async fn counted<T>(
        &self,
        task: &Task,
        platform: DevicePlatform,
        then: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let data = &self.paths.data_dir;
        let held = records::count_lock(data);
        let _counting = lock_within(&held, COUNT_WAIT).await?.ok_or_else(|| {
            let reason = "another Swarmed is still starting a device".to_string();
            refused(task, platform, reason)
        })?;
        let key = (task.id, platform);
        let made = lock(&self.devices.making).remove(&key);
        if made && !records::is_making(&records::record(data, task.id, platform)) {
            let reason = "it was stopped while it was made".to_string();
            return Err(refused(task, platform, reason));
        }
        let most = self.settings()?.max_devices;
        let running = self
            .live_devices()
            .await
            .into_iter()
            .map(|one| (one.task, one.platform));
        // One whose start is gone is not counted: the house forgets it.
        let making = records::all_making(data)
            .into_iter()
            .filter(|&(task, platform)| records::busy(data, task, platform));
        let others = running.chain(making).filter(|&one| one != key).count();
        if others >= most {
            let reason = format!(
                "the settings allow {most} at once, and as many run already: stop one, or allow \
                 more in Settings"
            );
            return Err(refused(task, platform, reason));
        }
        then()
    }

    /// The devices written down as running, of every task, without what is written of a
    /// simulator that no longer runs, which is forgotten unless it is being started. Every
    /// simulator is asked of at once, and only if one is written down.
    async fn live_devices(&self) -> Vec<Running> {
        let running = records::all_running(&self.paths.data_dir);
        let ios = running
            .iter()
            .any(|one| one.platform == DevicePlatform::Ios);
        let states = self.simulator_states(ios).await;
        self.still_standing(running, states.as_ref())
    }

    /// Every simulator by its UDID with its state, if `asked` and `simctl` answers.
    async fn simulator_states(&self, asked: bool) -> Option<States> {
        if !asked {
            return None;
        }
        let simctl = ios::Simctl::find(&self.tool_dirs)?;
        simctl.devices().await.ok()
    }

    /// Of the devices written down as `running`, those that still run as `states` has the
    /// simulators; what is written of the others is forgotten. Without `states`, all of them.
    fn still_standing(&self, running: Vec<Running>, states: Option<&States>) -> Vec<Running> {
        let Some(states) = states else {
            return running;
        };
        let (stand, fell): (Vec<Running>, Vec<Running>) = running
            .into_iter()
            .partition(|one| self.stands(one, states));
        for one in &fell {
            self.simulator_forget(one);
        }
        if !fell.is_empty() {
            self.devices_changed();
        }
        stand
    }

    /// Whether what is written of a running device still holds, as `states` has the
    /// simulators: an emulator's was looked at as it was read, and a simulator being started
    /// may not be up yet.
    fn stands(&self, one: &Running, states: &States) -> bool {
        one.platform != DevicePlatform::Ios
            || ios::up(states.get(&one.id))
            || records::busy(&self.paths.data_dir, one.task, one.platform)
    }

    /// Forgets what is written of a simulator that no longer runs, and that this process
    /// started it.
    fn simulator_forget(&self, one: &Running) {
        let record = records::record(&self.paths.data_dir, one.task, one.platform);
        records::forget_simulator(&record, &one.id);
        self.devices.take(one.task, one.platform);
    }

    /// Writes down as running each task's simulator, of those `named`, that `states` has up
    /// with nothing written of it: booted by the agent's own tools, by hand, or by a Swarmed
    /// that went. Ready if it has booted, else booting, which a later look settles. One being
    /// started is left to its start. Returns those written down.
    fn simulators_adopted(&self, named: &[(i64, String)], states: Option<&States>) -> Vec<Running> {
        let Some(states) = states else {
            return vec![];
        };
        let data = &self.paths.data_dir;
        let found = named.iter().filter(|(task, udid)| {
            ios::up(states.get(udid))
                && records::running(data, *task, DevicePlatform::Ios).is_none()
                && !records::busy(data, *task, DevicePlatform::Ios)
        });
        let adopted: Vec<Running> = found
            .map(|(task, udid)| self.simulator_adopted(*task, udid, states.get(udid)))
            .collect();
        if !adopted.is_empty() {
            self.devices_changed();
        }
        adopted
    }

    /// Writes down the task's simulator `udid`, found `listed` as it is, as running.
    fn simulator_adopted(&self, task: i64, udid: &str, listed: Option<&String>) -> Running {
        let stage = if ios::booted(listed) {
            Stage::Ready
        } else {
            Stage::Booting
        };
        let record = records::record(&self.paths.data_dir, task, DevicePlatform::Ios);
        records::keep_simulator(&record, udid, stage);
        Running {
            task,
            platform: DevicePlatform::Ios,
            id: udid.to_string(),
            stage,
            pid: None,
        }
    }

    /// Settles a device written down as booting that no start holds, as a Swarmed that went as
    /// it waited leaves it: marked ready once it has booted, stopped once it has been booting
    /// for longer than a boot is given. What is left of it running, as it is then.
    async fn booting_settled(&self, one: Running, states: Option<&States>) -> Option<Running> {
        let data = &self.paths.data_dir;
        if one.stage == Stage::Ready || records::busy(data, one.task, one.platform) {
            return Some(one);
        }
        let booted = match one.platform {
            DevicePlatform::Ios => ios::booted(states.and_then(|states| states.get(&one.id))),
            DevicePlatform::Android => self.emulator_booted(&one).await,
        };
        let record = records::record(data, one.task, one.platform);
        if booted {
            let named = one
                .pid
                .map_or_else(|| one.id.clone(), |pid| pid.to_string());
            records::mark_ready(&record, &named);
            self.devices_changed();
            return Some(Running {
                stage: Stage::Ready,
                ..one
            });
        }
        let since = records::touched(&record).unwrap_or_default();
        let limit = i64::try_from(BOOT_LIMIT.as_secs()).unwrap_or(i64::MAX);
        if seconds_now() - since < limit {
            return Some(one);
        }
        self.stop_device(one.task, one.platform).await;
        None
    }

    /// Whether a running device is to be stopped now: its task is gone, or it sat unused for
    /// `minutes`, which never happens at 0. Never one being started.
    fn device_due(&self, one: &Running, minutes: u32) -> Result<bool> {
        if records::busy(&self.paths.data_dir, one.task, one.platform) {
            return Ok(false);
        }
        let task = self.store().task_by_id(one.task)?;
        if task.is_none_or(|task| task.archived) {
            return Ok(true);
        }
        let (_, active) = self.store().task_activity(one.task)?;
        let record = records::record(&self.paths.data_dir, one.task, one.platform);
        let touched = records::touched(&record).unwrap_or_default();
        Ok(unused(active.max(touched), seconds_now(), minutes))
    }

    /// Stops the task's device on `platform`, wherever it was started; its simulator also with
    /// nothing written of it. Says why not if it would not stop.
    async fn stop_device(&self, task: i64, platform: DevicePlatform) -> Option<String> {
        // Its pane lets go of it before it closes, and of one that ended by itself meanwhile.
        self.panes_gone([(task, platform)]);
        let record = records::record(&self.paths.data_dir, task, platform);
        if records::forget_making(&record) {
            // Its start, which is making it, is refused as it comes to boot it.
            self.devices_changed();
            return None;
        }
        let Some(one) = records::running(&self.paths.data_dir, task, platform) else {
            return match platform {
                DevicePlatform::Ios => self.simulator_stop_unwritten(task).await,
                DevicePlatform::Android => None,
            };
        };
        let child = self.devices.take(task, platform);
        let note = match platform {
            DevicePlatform::Ios => self.simulator_stop(&one).await,
            DevicePlatform::Android => self.emulator_stop(&one, child).await,
        };
        self.devices_changed();
        note
    }

    /// Shuts the task's simulator down if `simctl` has it up with nothing written of it: booted
    /// by the agent's own tools (`xcodebuild test -destination id=<udid>`, `XcodeBuildMCP`), by
    /// hand, or since the house last looked. Says why not if it would not.
    async fn simulator_stop_unwritten(&self, task: i64) -> Option<String> {
        let udid = records::read_id(&records::udid_file(&self.paths, task))?;
        let states = self.simulator_states(true).await?;
        if !ios::up(states.get(&udid)) {
            return None;
        }
        let one = Running {
            task,
            platform: DevicePlatform::Ios,
            id: udid,
            stage: Stage::Ready,
            pid: None,
        };
        self.simulator_stop(&one).await
    }

    /// How the task's device stands, from what is written down.
    fn device_state_of(&self, task: &Task, platform: DevicePlatform) -> DeviceState {
        let data = &self.paths.data_dir;
        let running = records::running(data, task.id, platform);
        let making = records::is_making(&records::record(data, task.id, platform));
        let made = self.made_id(task.id, platform);
        let name = made.is_some().then(|| self.device_name(task));
        let windowed = self.windowed(task.id, platform, running.is_some());
        DeviceState {
            task_id: task.id,
            platform,
            made: made.is_some(),
            running: running.is_some() || making,
            ready: running
                .as_ref()
                .is_some_and(|one| one.stage == Stage::Ready),
            id: running.map(|one| one.id).or(made),
            name,
            windowed,
        }
    }

    /// Whether the task's device on `platform` has a window of its own: a simulator always; an
    /// emulator as it was started if it `runs`, else as it would start now.
    fn windowed(&self, task: i64, platform: DevicePlatform, runs: bool) -> bool {
        let display = match platform {
            DevicePlatform::Ios => return true,
            DevicePlatform::Android if runs => records::running_display(&self.paths, task),
            DevicePlatform::Android => self
                .settings()
                .map_or_default(|settings| settings.android_display),
        };
        display == AndroidDisplay::Window
    }

    /// The id of the task's device on `platform`, if it is made: the simulator's UDID, or the
    /// serial its port gives the emulator of its AVD.
    fn made_id(&self, task: i64, platform: DevicePlatform) -> Option<String> {
        match platform {
            DevicePlatform::Ios => records::read_id(&records::udid_file(&self.paths, task)),
            DevicePlatform::Android => self.emulator_made_id(task),
        }
    }

    /// The serial of the task's emulator, if its AVD is made and its port given.
    fn emulator_made_id(&self, task: i64) -> Option<String> {
        let avds = records::avd_home(&self.paths, task);
        let made = android::made(&avds, &android::avd_id(task));
        let port = records::read_port(&records::port_file(&self.paths, task))?;
        made.then(|| records::serial(port))
    }

    /// The name a task's device is made under, which says whose it is wherever it is listed.
    fn device_name(&self, task: &Task) -> String {
        let project = self.store().project_by_id(task.project_id);
        match project {
            Ok(Some(project)) => format!("{}/{} (Swarmed)", project.name, task.name),
            _ => format!("{} (Swarmed)", task.name),
        }
    }

    /// A task that is not removed, by its id.
    fn device_task(&self, task_id: i64, platform: DevicePlatform) -> Result<Task> {
        let task = self.store().task_by_id(task_id)?;
        task.filter(|task| !task.archived)
            .ok_or_else(|| Error::Device {
                task: format!("task {task_id}"),
                platform,
                reason: "there is no such task".to_string(),
            })
    }

    fn device_project(&self, task: &Task) -> Result<crate::store::Project> {
        let project = self.store().project_by_id(task.project_id)?;
        project.ok_or_else(|| Error::ProjectNotFound(format!("project {}", task.project_id)))
    }

    /// Restarts the task's sessions that run here between turns, those whose agents name other
    /// ids of its devices than it has now, with everything a start works out anew
    /// (`agents.rs`).
    fn restart_task_sessions(&self, task: i64) {
        self.restart_task_on_new_devices(task);
    }

    /// Tells every front end that a device started, booted or stopped.
    fn devices_changed(&self) {
        self.live.publish_apart(AgentEvent::TreeChanged);
    }
}

/// Why the task's device on `platform` could not do what was asked.
fn refused(task: &Task, platform: DevicePlatform, reason: String) -> Error {
    Error::Device {
        task: task.name.clone(),
        platform,
        reason,
    }
}

/// The devices running at the last look, `before`, that run no longer: gone, or another
/// process in their place.
fn gone<'a>(
    before: &'a [Running],
    now: &'a [Running],
) -> impl Iterator<Item = (i64, DevicePlatform)> + 'a {
    let which = |one: &Running| (one.task, one.platform, one.pid);
    before
        .iter()
        .filter(move |one| !now.iter().any(|other| which(other) == which(one)))
        .map(|one| (one.task, one.platform))
}

/// Whether a device last used at `last` has sat unused for `minutes` by `now`, all in seconds
/// since 1970 but the minutes. Never at 0 minutes, which is how the settings say never.
fn unused(last: i64, now: i64, minutes: u32) -> bool {
    minutes > 0 && now - last >= i64::from(minutes) * 60
}

/// Looks after the devices for as long as the core is there ([`Core::devices_look`]).
///
/// Every Swarmed starts its sessions again for a device made or moved elsewhere and tells its
/// front ends what changed; only the first to arrive on the data tends them.
pub async fn follow_devices(core: Weak<Core>) {
    let mut looks = tokio::time::interval(LOOK_EVERY);
    looks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        looks.tick().await;
        let Some(core) = core.upgrade() else {
            return;
        };
        // A look that failed is made again at the next.
        core.devices_look().await.ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_unused_once_its_minutes_are_up_and_never_at_zero() {
        let now = 10_000;
        assert!(unused(now - 600, now, 10));
        assert!(!unused(now - 599, now, 10));
        assert!(!unused(0, now, 0), "0 is never");
    }

    #[test]
    fn an_emulator_is_gone_once_it_runs_no_longer_or_another_process_runs_in_its_place() {
        let one = |task, platform, pid| Running {
            task,
            platform,
            id: format!("device-{task}"),
            stage: Stage::Ready,
            pid,
        };
        let android = DevicePlatform::Android;
        let mut booting = one(1, android, Some(10));
        booting.stage = Stage::Booting;
        let before = [
            booting,
            one(2, android, Some(20)),
            one(3, android, Some(30)),
            one(4, DevicePlatform::Ios, None),
        ];
        let now = [
            one(1, android, Some(10)),
            one(3, android, Some(31)),
            one(4, DevicePlatform::Ios, None),
        ];
        let left: Vec<_> = gone(&before, &now).collect();
        assert_eq!(
            left,
            [(2, android), (3, android)],
            "ended, and started again"
        );
        assert_eq!(gone(&now, &now).count(), 0, "nothing changed");
    }

    #[test]
    fn platforms_are_written_as_the_front_ends_read_them() {
        let written = serde_json::to_string(&DevicePlatform::ALL).expect("serialises");
        assert_eq!(written, r#"["ios","android"]"#);
        assert_eq!(DevicePlatform::Ios.to_string(), "iOS");
        let mark = DeviceMark {
            platform: DevicePlatform::Android,
            ready: false,
            windowed: false,
        };
        assert_eq!(
            serde_json::to_value(mark).expect("serialises"),
            serde_json::json!({ "platform": "android", "ready": false, "windowed": false })
        );
    }
}
