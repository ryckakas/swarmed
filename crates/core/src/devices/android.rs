//! A task's Android emulator: the SDK it comes from, the virtual device of the task's own, its
//! port, and its process. What is said here was seen of emulator 37.3 and adb 1.0.41 (#716).
//!
//! - **The task's AVD** is the picked one's two files. `<name>.ini`, in the AVD home, names
//!   its folder in `path`; `path.rel`, relative to `~/.android`, is read only where that folder
//!   is missing. That folder's `config.ini` names the system image relative to the SDK, and
//!   holds placeholders the emulator fills from the `.ini`'s name (`avd.id=<build>`). The
//!   task's `.ini` is the picked one's with its own folder, and a `path.rel` that names no
//!   other AVD's. Its `config.ini` is the picked one's as it is, but for its id and shown name
//!   where it has them (Android Studio writes them, `avdmanager` does not), without any line
//!   naming a file in the picked one's folder, such as an SD card's image, which the task's
//!   would write into, and with `hw.keyboard=yes`, also for one copied before, at its next
//!   start: Android Studio makes a phone without a hardware keyboard, and such an emulator
//!   passes on none of the keys the Device pane sends it, not even Home or Back (seen on
//!   API 37; `avd.rs`). The emulator makes the rest of the folder (its data, its snapshots) as
//!   it first boots.
//! - **Started** with `-no-metrics`, which a future emulator will otherwise ask about and wait
//!   for, and with `-no-snapshot` unless the `android_quick_boot` setting is on (what that
//!   changes is said there). Before a start without, the snapshot a quick-booted one saved is
//!   deleted: loaded at a later quick boot, it would put the disk back as it was then. Never
//!   `-no-snapshot-save`, whose writes the next loading of a snapshot throws away.
//! - **Shown** as the `android_display` setting says at its start: in a window of its own,
//!   started just as before the Device pane, or drawn in the pane, with
//!   `-no-window -grpc <console + 3000> -grpc-use-token`. A start shown otherwise than the last
//!   deletes the snapshot too, so that it boots afresh: a snapshot saved without a window
//!   failed to load with one. How it was started is kept in the task's folder beside the AVD
//!   (`records.rs`), for two jobs: it says how the running emulator is shown while it names
//!   the record's process, and how the snapshot was last saved, for this rule, past the
//!   emulator's stop, which deletes the record: so it is not under `run/` with the record.
//! - **Its gRPC is the pane's, and guarded.** Without `-grpc` an emulator listens on no gRPC,
//!   so one in a window has none. The pane's, which the pane draws and drives it through, asks
//!   every call for the token the emulator writes in its discovery file (`discovery.rs`), so
//!   that no emulator of Swarmed's has a gRPC anyone who reaches its port drives. The token is
//!   read from the emulator's file each time, held in memory only while the pane is connected,
//!   never written, logged or given to an agent.
//! - **Its own, or none.** An emulator whose console port or the next one is taken does not
//!   fail: it boots, binds neither, says nothing, and `adb` never sees it. Nor does the pane's
//!   whose gRPC port is taken: held on `127.0.0.1`, its gRPC listens on `[::1]` instead, where
//!   the token would be sent to whatever holds `127.0.0.1`; held on both, it has no gRPC. So
//!   one started is the task's only once its console names the task's AVD folder
//!   (`adb emu avd path`), and, for the pane's, once its discovery file names its gRPC's port
//!   and token and nothing answers on that port of `[::1]`: a good start does all of it within
//!   a second. One that does not is ended by its process and started on another free pair,
//!   looked for from a place in the range picked at random so as not to meet again what took
//!   the last. Where another emulator answers, it took the pair as this one started: that
//!   costs a moment, and the start goes on through every free pair. Where nothing answers
//!   within [`CLAIM_LIMIT`], something that is no emulator holds the pair, or the emulator
//!   cannot listen; where the pane's gRPC is not named within it, or is on `[::1]`, something
//!   holds its gRPC port: either costs the wait, and [`UNHEARD_TRIES`] such pairs end the
//!   start.
//! - **Ready** once `getprop sys.boot_completed` says `1` (before it, `adb` says the device is
//!   not found, then offline, then nothing), and once `/sdcard` takes a write, which on a cold
//!   boot it refuses for a few seconds more; that is waited for only briefly.
//! - **Stopped** only once its console says it is the task's, as another on its port is not
//!   the task's to close: with `adb emu kill`, which answers at once, the emulator ending 1 to
//!   9 seconds later. Then, or for one that is not the task's at once, a SIGTERM, which it takes
//!   as the same request, then a SIGKILL: to its process alone, never to its group. The first
//!   emulator to run starts the one `netsimd` that carries every emulator's Wi-Fi, in its own
//!   process group, where it stays after that emulator ends: ending the group took the Wi-Fi
//!   of every other emulator. `netsimd` ends by itself once no emulator is left. Once its
//!   process is gone, its discovery file is removed if it is left, as a SIGKILL leaves it
//!   (`discovery.rs`).
//! - **Its AVD's files** are made in `avd.rs`, and **its ports** picked in `ports.rs`.

mod avd;
mod discovery;
mod ports;

use std::ffi::OsString;
use std::fs::File;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::records::{self, Running, Stage};
use super::run::run_within;
use super::{BOOT_LIMIT, DevicePlatform, NOT_PICKED, refused};
use crate::browser::process;
use crate::error::{Error, Result};
use crate::settings::{AndroidDisplay, Settings};
use crate::store::Task;
use crate::{Core, stacks};
use avd::{copy_avd, keyboard_on, plain_name};
pub(in crate::devices) use discovery::{Discovery, Endpoint};
use ports::{answers_on_ipv6, grpc_port, port_for, port_free, scattered};

/// How long one `adb` command is given.
const ADB_LIMIT: Duration = Duration::from_secs(10);

/// How long `emulator -list-avds` is given.
const LIST_LIMIT: Duration = Duration::from_secs(30);

/// How often a starting emulator is asked how far it is.
const POLL: Duration = Duration::from_millis(500);

/// How long an emulator asked to close is given to, saving its state, before it is ended.
const CLOSE_GRACE: Duration = Duration::from_secs(20);

/// How long a started emulator's console is given to say it is the task's: a good start
/// listens within a second.
const CLAIM_LIMIT: Duration = Duration::from_secs(10);

/// How many pairs of ports where nothing answered a start tries before it gives up.
const UNHEARD_TRIES: usize = 3;

/// How long a booted emulator's `/sdcard` is waited for to take a write.
const STORAGE_WAIT: Duration = Duration::from_secs(20);

/// A write to `/sdcard` that leaves nothing behind.
const STORAGE_PROBE: &str = "touch /sdcard/Download/.swarmed && rm /sdcard/Download/.swarmed";

/// The name of the task's own AVD.
pub(super) fn avd_id(task: i64) -> String {
    format!("swarmed_{task}")
}

/// Whether the AVD `id` is made in the folder `home`.
pub(super) fn made(home: &Path, id: &str) -> bool {
    home.join(format!("{id}.ini")).is_file()
}

/// The Android SDK, and the emulator and `adb` in it.
#[derive(Debug)]
pub(super) struct Sdk {
    pub(super) root: PathBuf,
    emulator: PathBuf,
    adb: PathBuf,
}

impl Sdk {
    /// The SDK the settings name (`chosen`), else the one the environment names, else the one
    /// where Android Studio puts it; why not, if it has no emulator or no `adb`.
    pub(super) fn find(chosen: &str) -> std::result::Result<Self, String> {
        let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
        let home = std::env::home_dir();
        let places = places(chosen, var, home.as_deref());
        let Some(root) = places.iter().find(|place| has_emulator(place)) else {
            return Err(match places.first().filter(|_| !chosen.is_empty()) {
                Some(place) => format!(
                    "no Android emulator is in {}: install it with Android Studio's SDK \
                     Manager, or set the SDK's folder in Settings",
                    place.display()
                ),
                None => "the Android SDK was not found: install Android Studio, or set the \
                         SDK's folder in Settings"
                    .to_string(),
            });
        };
        let adb = root.join("platform-tools").join("adb");
        if !adb.is_file() {
            return Err(format!(
                "no adb is in {}: install the SDK's platform tools",
                root.display()
            ));
        }
        Ok(Self {
            emulator: root.join("emulator").join("emulator"),
            adb,
            root: root.clone(),
        })
    }

    /// The AVDs in `avd_home`, or where the emulator looks without one, by name.
    pub(super) async fn avds(
        &self,
        avd_home: Option<&Path>,
    ) -> std::result::Result<Vec<String>, String> {
        let mut command = tokio::process::Command::new(&self.emulator);
        command.arg("-list-avds");
        if let Some(home) = avd_home {
            command.env("ANDROID_AVD_HOME", home);
        }
        let listed = run_within(command, LIST_LIMIT).await?;
        // It may print lines of its own, such as where it keeps crash reports.
        Ok(listed
            .lines()
            .map(str::trim)
            .filter(|line| plain_name(line))
            .map(String::from)
            .collect())
    }

    /// Starts the emulator on the AVD `id` in `start`'s AVD home, on `port`, its output in
    /// `output`, as [`start_args`] has it.
    fn start(
        &self,
        id: &str,
        port: u16,
        start: &Start<'_>,
        output: &Path,
    ) -> std::result::Result<Child, String> {
        if let Some(folder) = output.parent() {
            crate::pasted::private_folder(folder).map_err(|error| error.to_string())?;
        }
        let out = File::create(output).map_err(|error| error.to_string())?;
        let err = out.try_clone().map_err(|error| error.to_string())?;
        // With the standard library, not Tokio: the emulator is to outlive whatever runtime
        // asked for it, as a command line that prints the serial and ends.
        Command::new(&self.emulator)
            .args(start_args(id, port, start.quick_boot, start.display))
            .env("ANDROID_AVD_HOME", &start.avds)
            .env("ANDROID_HOME", &self.root)
            .env("ANDROID_SDK_ROOT", &self.root)
            .env("PATH", crate::shellenv::path())
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err)
            // A group of its own, so that what a terminal sends the command line that asked
            // for it never reaches it. Never ended as a group: see the module's doc.
            .process_group(0)
            .spawn()
            .map_err(|error| format!("the emulator could not be started: {error}"))
    }

    /// Runs `adb -s <serial>` with `args`: what it printed, or why not.
    async fn adb(&self, serial: &str, args: &[&str]) -> std::result::Result<String, String> {
        let mut command = tokio::process::Command::new(&self.adb);
        command.args(["-s", serial]).args(args);
        run_within(command, ADB_LIMIT).await
    }

    /// What the console of the emulator `serial` says of its AVD's folder; `None` where
    /// nothing answers on its port.
    async fn avd_path(&self, serial: &str) -> Option<String> {
        self.adb(serial, &["emu", "avd", "path"]).await.ok()
    }

    /// Asks the emulator `serial` to close, if its console says it is the one whose AVD is in
    /// `folder`. Says whether it was asked.
    async fn close_if_of(&self, serial: &str, folder: &Path) -> bool {
        let said = self.avd_path(serial).await;
        let own = said.is_some_and(|said| names_folder(&said, folder));
        own && self.adb(serial, &["emu", "kill"]).await.is_ok()
    }
}

/// Waits until the emulator `serial` of `sdk` has booted; why not if it is `ended` first (with
/// how, to follow the words) or takes too long.
async fn booted(
    sdk: &Sdk,
    serial: &str,
    mut ended: impl FnMut() -> Option<String>,
) -> std::result::Result<(), String> {
    let until = Instant::now() + BOOT_LIMIT;
    loop {
        if let Some(how) = ended() {
            return Err(format!("it ended before it booted{how}"));
        }
        let asked = sdk.adb(serial, &["shell", "getprop", "sys.boot_completed"]);
        if asked.await.is_ok_and(|said| said.trim() == "1") {
            return Ok(());
        }
        if Instant::now() >= until {
            return Err("it did not boot in time".to_string());
        }
        tokio::time::sleep(POLL).await;
    }
}

/// Waits, briefly, for the shared storage of the emulator `serial` to take a write: on a cold
/// boot `/sdcard` refuses one for a few seconds after the emulator says it booted, and what an
/// agent pushed first would fail. One that never does counts as ready all the same once
/// [`STORAGE_WAIT`] is up.
async fn storage_ready(sdk: &Sdk, serial: &str) {
    let until = Instant::now() + STORAGE_WAIT;
    while sdk.adb(serial, &["shell", STORAGE_PROBE]).await.is_err() && Instant::now() < until {
        tokio::time::sleep(POLL).await;
    }
}

/// What a started emulator's console and discovery file say of it.
#[derive(Debug, PartialEq, Eq)]
enum Claim {
    /// Its console names the task's AVD, and its gRPC, if it has one, listens where Swarmed
    /// reaches it.
    Own,
    /// Its console names another's: another emulator took the ports as this one started, and
    /// this one runs unseen.
    Another,
    /// Nothing answered in time: something else holds the ports, or it cannot listen.
    Unheard,
    /// Its console names the task's AVD, but its gRPC is not where Swarmed reaches it: no
    /// discovery file names it in time (its port is held on both loopback addresses), or it
    /// listens on `[::1]` (its port is held on `127.0.0.1`).
    Unreachable,
    /// The emulator ended by itself, as said.
    Ended(String),
}

/// Waits for the console of the emulator `child`, started on `port` as `start` has it, to say
/// whether it is the one whose AVD is in `start`'s folder, and then, for the pane's, for its
/// gRPC to be where Swarmed reaches it.
async fn claim(start: &Start<'_>, port: u16, child: &mut Child) -> Claim {
    let (serial, until) = (records::serial(port), Instant::now() + CLAIM_LIMIT);
    let grpc = has_grpc(start.display);
    loop {
        if let Some(how) = ended_how(child) {
            return Claim::Ended(format!("it ended before it booted{how}"));
        }
        if let Some(said) = start.sdk.avd_path(&serial).await {
            return match claim_of(&said, &start.folder) {
                Claim::Own if grpc => grpc_claim(&start.discovery, child, until).await,
                other => other,
            };
        }
        if Instant::now() >= until {
            return Claim::Unheard;
        }
        tokio::time::sleep(POLL).await;
    }
}

/// Waits, `until` at most, for the task's emulator `child` to name its gRPC in its discovery
/// file, as found by `discovery`: its own if nothing answers on that port of `[::1]`.
async fn grpc_claim(discovery: &Discovery, child: &mut Child, until: Instant) -> Claim {
    loop {
        if let Some(how) = ended_how(child) {
            return Claim::Ended(format!("it ended before it booted{how}"));
        }
        if let Some(endpoint) = discovery.read(child.id()) {
            return grpc_reached(answers_on_ipv6(endpoint.port));
        }
        if Instant::now() >= until {
            return Claim::Unreachable;
        }
        tokio::time::sleep(POLL).await;
    }
}

/// The claim of an emulator whose gRPC is named, by whether that port of `[::1]` answers: the
/// emulator listens on one loopback address alone, and on `[::1]` only where `127.0.0.1` is
/// another's.
fn grpc_reached(on_ipv6: bool) -> Claim {
    if on_ipv6 {
        Claim::Unreachable
    } else {
        Claim::Own
    }
}

fn claim_of(said: &str, folder: &Path) -> Claim {
    if names_folder(said, folder) {
        Claim::Own
    } else {
        Claim::Another
    }
}

/// Whether what an emulator's console said names `folder` on a line of its own.
fn names_folder(said: &str, folder: &Path) -> bool {
    let ours = folder.canonicalize().ok();
    said.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .any(|line| {
            let named = Path::new(line);
            named == folder || (ours.is_some() && named.canonicalize().ok() == ours)
        })
}

/// Ends the emulator `pid`, and only that process, never its group (see the module's doc):
/// waits `grace` for one asked to close, then sends a SIGTERM, which it takes as the same
/// request, then a SIGKILL. Says whether it is gone; once it is, removes the discovery file a
/// SIGKILL leaves behind, as `discovery` finds it.
async fn end_emulator(
    pid: u32,
    child: Option<Child>,
    grace: Duration,
    discovery: &Discovery,
) -> bool {
    let gone = match process::ended_within(pid, child, grace).await {
        None => true,
        Some(mut child) => {
            let left = stacks::end_leftovers(vec![pid]).await;
            if let Some(child) = &mut child {
                child.try_wait().ok();
            }
            left.is_empty()
        }
    };
    if gone {
        discovery.forget(pid);
    }
    gone
}

/// How the emulator `child` ended, if it did: its status, to follow the words.
fn ended_how(child: &mut Child) -> Option<String> {
    let status = child.try_wait().ok().flatten();
    status.map(|status| format!(" ({status})"))
}

fn would_not_end(pid: u32) -> String {
    format!("its emulator (process {pid}) would not end, and is left running")
}

/// What became of one start of the task's emulator.
enum Started {
    /// It is the task's.
    Own(Child),
    /// It was ended, as it was not: `heard` if another emulator answered on its ports.
    Lost { heard: bool },
}

/// Starts the task's emulator until one is the task's own: on the pair its port file names, if
/// nothing else has it, then on other free ones, while there are any, and until nothing
/// answered on [`UNHEARD_TRIES`] of them. Each start is counted as the first is, so that two
/// never take one port.
async fn started_own(core: &Core, task: &Task, start: &Start<'_>) -> Result<(Child, u16)> {
    let (mut tried, mut unheard) = (Vec::new(), 0);
    loop {
        let spawned = || core.emulator_spawn(task, start, &tried);
        let spawned = core.counted(task, DevicePlatform::Android, spawned).await?;
        let (child, port) = (spawned.child, spawned.port);
        if let Some(reason) = spawned.unkept {
            let pid = child.id();
            let gone = end_emulator(pid, Some(child), Duration::ZERO, &start.discovery).await;
            return Err(core.emulator_failed(task, pid, gone, &reason));
        }
        core.devices_changed();
        match core.emulator_claimed(task, start, child, port).await? {
            Started::Own(child) => return Ok((child, port)),
            Started::Lost { heard } => unheard += usize::from(!heard),
        }
        tried.push(port);
        if unheard >= UNHEARD_TRIES {
            let reason = format!(
                "it was started on the ports {tried:?} and never answered as the task's: \
                 something else may hold them or their gRPC ports (each plus 3000), or keep \
                 it from listening"
            );
            return Err(refused(task, DevicePlatform::Android, reason));
        }
    }
}

/// One start of the task's emulator, as it was spawned.
struct Spawned {
    child: Child,
    port: u16,
    /// Why it was not written down, if it was not: it is ended then.
    unkept: Option<String>,
}

/// What a start of the task's emulator goes by.
struct Start<'a> {
    sdk: &'a Sdk,
    /// The task's AVD home.
    avds: PathBuf,
    /// The task's AVD's folder, which its console names.
    folder: PathBuf,
    /// Whether it starts from its snapshot (`android_quick_boot`).
    quick_boot: bool,
    /// Where it is shown (`android_display`).
    display: AndroidDisplay,
    /// Where its discovery file is looked for.
    discovery: Discovery,
}

/// What the emulator is started with: the AVD `id` on `port`, never asking about metrics,
/// without snapshots unless `quick_boot`; and for the Device pane, without a window, with its
/// gRPC on the port above it, guarded by a token.
fn start_args(id: &str, port: u16, quick_boot: bool, display: AndroidDisplay) -> Vec<String> {
    let mut args = vec![
        "-avd".to_string(),
        id.to_string(),
        "-port".to_string(),
        port.to_string(),
        "-no-metrics".to_string(),
    ];
    if !quick_boot {
        args.push("-no-snapshot".to_string());
    }
    if has_grpc(display) {
        let grpc = grpc_port(port).to_string();
        args.extend(["-no-window", "-grpc", &grpc, "-grpc-use-token"].map(String::from));
    }
    args
}

/// Whether an emulator shown as `display` is started with a gRPC: only the Device pane's,
/// which draws and drives it through it.
fn has_grpc(display: AndroidDisplay) -> bool {
    display == AndroidDisplay::Pane
}

/// The folder of the task's AVD, in its AVD home `avds`.
fn avd_folder(avds: &Path, task: i64) -> PathBuf {
    avds.join(format!("{}.avd", avd_id(task)))
}

/// Deletes the quick-boot snapshot the AVD in `folder` saved, if it has one.
fn forget_snapshot(folder: &Path) -> std::result::Result<(), String> {
    match std::fs::remove_dir_all(folder.join("snapshots").join("default_boot")) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(format!(
            "the snapshot it saved to boot quickly could not be deleted, and would be loaded \
             over what it holds since: {error}"
        )),
        _ => Ok(()),
    }
}

/// Where the SDK is looked for, in order: the folder the settings name alone, if they name one
/// (`~/` as the home folder); else those `ANDROID_HOME` and `ANDROID_SDK_ROOT` name in the
/// environment Swarmed was started with, which has none of the shell's variables for an app
/// opened from the Finder (`shellenv` learns only `PATH`); then Android Studio's.
fn places(
    chosen: &str,
    var: impl Fn(&str) -> Option<OsString>,
    home: Option<&Path>,
) -> Vec<PathBuf> {
    if !chosen.is_empty() {
        let expanded = chosen
            .strip_prefix("~/")
            .zip(home)
            .map(|(rest, home)| home.join(rest));
        return vec![expanded.unwrap_or_else(|| PathBuf::from(chosen))];
    }
    let mut places: Vec<PathBuf> = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .into_iter()
        .filter_map(var)
        .map(PathBuf::from)
        .collect();
    if let Some(home) = home {
        let studio = if cfg!(target_os = "macos") {
            home.join("Library").join("Android").join("sdk")
        } else {
            home.join("Android").join("Sdk")
        };
        places.push(studio);
    }
    places
}

fn has_emulator(sdk: &Path) -> bool {
    sdk.join("emulator").join("emulator").is_file()
}

/// Where the user's own AVDs are: `ANDROID_AVD_HOME`, else `avd` in `ANDROID_USER_HOME`, else
/// `~/.android/avd`.
pub(super) fn user_avd_home() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    var("ANDROID_AVD_HOME")
        .map(PathBuf::from)
        .or_else(|| var("ANDROID_USER_HOME").map(|home| PathBuf::from(home).join("avd")))
        .or_else(|| std::env::home_dir().map(|home| home.join(".android").join("avd")))
}

impl Core {
    /// Starts the task's emulator, making its AVD first if it has none. Its sessions running
    /// here are started again if its port moved, even if it then would not start: their
    /// variables name the port.
    pub(super) async fn emulator_up(&self, task: &Task) -> Result<()> {
        let platform = DevicePlatform::Android;
        if let Some(one) = records::running(&self.paths.data_dir, task.id, platform) {
            return self.emulator_found(task, &one).await;
        }
        let refuse = |reason: String| refused(task, platform, reason);
        let settings = self.settings()?;
        if settings.android_avd.is_empty() {
            return Err(refuse(NOT_PICKED.to_string()));
        }
        let sdk = Sdk::find(&settings.android_sdk).map_err(refuse)?;
        let avds = records::avd_home(&self.paths, task.id);
        if !made(&avds, &avd_id(task.id)) {
            self.emulator_made(task, &settings, &avds).map_err(refuse)?;
        }
        let folder = avd_folder(&avds, task.id);
        // One copied before Swarmed gave a task's AVD a keyboard gets it now (`avd.rs`).
        keyboard_on(&folder).map_err(refuse)?;
        let display = settings.android_display;
        let shown_otherwise = records::last_display(&self.paths, task.id) != display;
        if !settings.android_quick_boot || shown_otherwise {
            forget_snapshot(&folder).map_err(refuse)?;
        }
        let start = Start {
            sdk: &sdk,
            avds,
            folder,
            quick_boot: settings.android_quick_boot,
            display,
            discovery: self.discovery(),
        };
        let port_file = records::port_file(&self.paths, task.id);
        let before = records::read_port(&port_file);
        let started = started_own(self, task, &start).await;
        if records::read_port(&port_file) != before {
            self.restart_task_sessions(task.id);
        }
        let (child, port) = started?;
        let (pid, serial) = (child.id(), records::serial(port));
        self.emulator_wait(task, &sdk, pid, &serial, Some(child))
            .await
    }

    /// Waits for the task's emulator found running to boot, if a start left it booting as it
    /// went: this one holds the lock.
    async fn emulator_found(&self, task: &Task, one: &Running) -> Result<()> {
        let Some(pid) = one.pid.filter(|_| one.stage == Stage::Booting) else {
            return Ok(());
        };
        let sdk = self.sdk();
        let sdk = sdk.map_err(|reason| refused(task, DevicePlatform::Android, reason))?;
        self.emulator_wait(task, &sdk, pid, &one.id, None).await
    }

    /// The gRPC endpoint of the task's emulator while it runs: the port and token its discovery
    /// file names, read anew at each call. Why not, where it does not run, or has no gRPC: one
    /// started in a window of its own, or by an older Swarmed, has none.
    #[allow(
        dead_code,
        reason = "the Device pane (pane.rs) reaches the emulator by it"
    )]
    pub(in crate::devices) fn emulator_endpoint(
        &self,
        task_id: i64,
    ) -> std::result::Result<Endpoint, String> {
        let platform = DevicePlatform::Android;
        let one = records::running(&self.paths.data_dir, task_id, platform);
        let pid = one
            .and_then(|one| one.pid)
            .ok_or("its emulator does not run")?;
        self.discovery().read(pid).ok_or_else(|| {
            "its emulator has no gRPC: it was started in a window of its own, or by an older \
             Swarmed; stop it and start it again to show it in the Device pane"
                .to_string()
        })
    }

    /// Where the emulators' discovery files are: the folder a test named, else the emulator's
    /// own; read only where they are of whoever owns the data directory.
    pub(in crate::devices) fn discovery(&self) -> Discovery {
        let dirs = match &self.devices.discovery_dir {
            Some(dir) => vec![dir.clone()],
            None => discovery::dirs(),
        };
        let owner = discovery::owner_of(&self.paths.data_dir);
        Discovery { dirs, owner }
    }

    /// The SDK the settings name, or else is found.
    pub(super) fn sdk(&self) -> std::result::Result<Sdk, String> {
        let chosen = self.settings().map_err(|error| error.to_string())?;
        Sdk::find(&chosen.android_sdk)
    }

    /// Makes the task's own AVD in `avds`, from the one the settings pick.
    fn emulator_made(
        &self,
        task: &Task,
        settings: &Settings,
        avds: &Path,
    ) -> std::result::Result<(), String> {
        let from = self.devices.avd_home.clone().or_else(user_avd_home);
        let from = from.ok_or("the folder of Android's virtual devices was not found")?;
        let (id, display) = (avd_id(task.id), self.device_name(task));
        copy_avd(&from, &settings.android_avd, avds, &id, &display)
    }

    /// Starts the task's emulator on its port, or on a free one if it has none, or something
    /// else took it, or it was `tried`; and writes it down, or says why it could not be. A task
    /// whose pair it takes has its sessions started again.
    fn emulator_spawn(&self, task: &Task, start: &Start<'_>, tried: &[u16]) -> Result<Spawned> {
        let refuse = |reason: String| refused(task, DevicePlatform::Android, reason);
        let seed = if tried.is_empty() { 0 } else { scattered() };
        let grpc = has_grpc(start.display);
        let free = |port| port_free(port, grpc);
        let (port, taken) = port_for(&self.paths, task.id, tried, seed, free).map_err(refuse)?;
        if let Some(other) = taken {
            // Its sessions name the serial that is this task's now: they are started again
            // without it, here at once, and in other Swarmeds at their next look.
            self.restart_task_sessions(other);
        }
        let output = records::emulator_output(&self.paths, task.id);
        let id = avd_id(task.id);
        let child = start.sdk.start(&id, port, start, &output).map_err(refuse)?;
        // How it is shown first, then the record that names the same process; never the record
        // alone, which would have the pane's read as in a window (`records.rs`).
        let unkept = records::keep_display(&self.paths, task.id, child.id(), start.display).err();
        if unkept.is_none() {
            let record = records::record(&self.paths.data_dir, task.id, DevicePlatform::Android);
            records::keep_emulator(&record, child.id(), port, Stage::Booting);
        }
        Ok(Spawned {
            child,
            port,
            unkept,
        })
    }

    /// The emulator `child`, started on `port`, if its console says it is the task's and its
    /// gRPC is where Swarmed reaches it; else it is ended by its process, for another pair of
    /// ports to be tried. One that ended by itself is forgotten, and why said.
    async fn emulator_claimed(
        &self,
        task: &Task,
        start: &Start<'_>,
        mut child: Child,
        port: u16,
    ) -> Result<Started> {
        let pid = child.id();
        let lost = |heard| move |()| Started::Lost { heard };
        match claim(start, port, &mut child).await {
            Claim::Own => Ok(Started::Own(child)),
            Claim::Another => self.emulator_unseen(task, pid, child).await.map(lost(true)),
            Claim::Unheard | Claim::Unreachable => self
                .emulator_unseen(task, pid, child)
                .await
                .map(lost(false)),
            Claim::Ended(reason) => Err(self.emulator_failed(task, pid, true, &reason)),
        }
    }

    /// Ends an emulator of the task's that runs unseen, or whose gRPC Swarmed cannot reach, by
    /// its process, and forgets it, and its pane if one was opened on it meanwhile.
    async fn emulator_unseen(&self, task: &Task, pid: u32, child: Child) -> Result<()> {
        let platform = DevicePlatform::Android;
        self.pane_forget(task.id);
        if !end_emulator(pid, Some(child), Duration::ZERO, &self.discovery()).await {
            return Err(refused(task, platform, would_not_end(pid)));
        }
        process::forget(
            &records::record(&self.paths.data_dir, task.id, platform),
            pid,
        );
        Ok(())
    }

    /// Why the task's emulator `pid` would not start, with what it printed; forgotten if it is
    /// `gone`, and its pane, if one was opened on it as it booted, ended either way.
    fn emulator_failed(&self, task: &Task, pid: u32, gone: bool, reason: &str) -> Error {
        let platform = DevicePlatform::Android;
        self.pane_forget(task.id);
        if gone {
            process::forget(
                &records::record(&self.paths.data_dir, task.id, platform),
                pid,
            );
        }
        self.devices_changed();
        let said = process::said(&records::emulator_output(&self.paths, task.id));
        refused(task, platform, format!("{reason}{said}"))
    }

    /// Waits for the task's emulator `pid`, `serial`, to boot, and briefly for its storage, then
    /// writes it down as ready: one this process started, `child`, or one a start left booting
    /// as it went (a Swarmed that quit or ended as it waited), followed by its record alone. One
    /// that does not boot is ended by its process and forgotten, with why said: never left
    /// booting.
    async fn emulator_wait(
        &self,
        task: &Task,
        sdk: &Sdk,
        pid: u32,
        serial: &str,
        mut child: Option<Child>,
    ) -> Result<()> {
        let platform = DevicePlatform::Android;
        let data = &self.paths.data_dir;
        let unwritten = || {
            let still = records::running(data, task.id, platform);
            still
                .is_none_or(|one| one.pid != Some(pid))
                .then(String::new)
        };
        let ended = || child.as_mut().map_or_else(&unwritten, ended_how);
        if let Err(reason) = booted(sdk, serial, ended).await {
            let gone = end_emulator(pid, child, Duration::ZERO, &self.discovery()).await;
            return Err(self.emulator_failed(task, pid, gone, &reason));
        }
        storage_ready(sdk, serial).await;
        records::mark_ready(&records::record(data, task.id, platform), &pid.to_string());
        if child.is_some() {
            self.devices.started(data, task.id, platform, child);
        }
        self.devices_changed();
        Ok(())
    }

    /// Whether the emulator of a record no start holds has booted, as the task's own: its
    /// console names the task's AVD, and Android says it has booted.
    pub(super) async fn emulator_booted(&self, one: &Running) -> bool {
        let Ok(sdk) = self.sdk() else {
            return false;
        };
        let folder = avd_folder(&records::avd_home(&self.paths, one.task), one.task);
        let own = sdk.avd_path(&one.id).await;
        if !own.is_some_and(|said| names_folder(&said, &folder)) {
            return false;
        }
        let asked = sdk.adb(&one.id, &["shell", "getprop", "sys.boot_completed"]);
        asked.await.is_ok_and(|said| said.trim() == "1")
    }

    /// Asks the emulator to close if its console says it is the task's, then ends its process
    /// alone. Says why not if it would not end.
    pub(super) async fn emulator_stop(
        &self,
        one: &Running,
        child: Option<Child>,
    ) -> Option<String> {
        let pid = one.pid?;
        let folder = avd_folder(&records::avd_home(&self.paths, one.task), one.task);
        let asked = match self.sdk() {
            Ok(sdk) => sdk.close_if_of(&one.id, &folder).await,
            Err(_) => false,
        };
        let grace = if asked { CLOSE_GRACE } else { Duration::ZERO };
        let gone = end_emulator(pid, child, grace, &self.discovery()).await;
        let record = records::record(&self.paths.data_dir, one.task, DevicePlatform::Android);
        if gone {
            process::forget(&record, pid);
        }
        (!gone).then(|| would_not_end(pid))
    }

    /// The user's own AVDs by name, as the folder the emulator lists them from holds them:
    /// read there, without running the emulator, for a pick to be checked at once. Why not,
    /// where that folder is not found or cannot be read.
    pub(crate) fn avds_kept(&self) -> std::result::Result<Vec<String>, String> {
        let home = self.devices.avd_home.clone().or_else(user_avd_home);
        let home = home.ok_or("the folder of Android's virtual devices was not found")?;
        let entries = std::fs::read_dir(&home).map_err(|error| {
            format!(
                "no Android virtual devices were found in {}: {error}",
                home.display()
            )
        })?;
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name();
                let name = name.to_str()?.strip_suffix(".ini")?;
                plain_name(name).then(|| name.to_string())
            })
            .collect();
        names.sort();
        Ok(names)
    }

    /// The AVDs the user can pick, with the SDK they run on, or why there are none.
    pub(super) async fn android_choices(
        &self,
    ) -> std::result::Result<(Vec<String>, PathBuf), String> {
        let sdk = self.sdk()?;
        let home = self.devices.avd_home.clone().or_else(user_avd_home);
        let avds = sdk.avds(home.as_deref()).await?;
        Ok((avds, sdk.root))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sdk_is_the_one_the_settings_name_else_the_environments_else_android_studios() {
        let home = Path::new("/Users/a");
        let none = |_: &str| None;
        assert_eq!(
            places("/opt/sdk", none, Some(home)),
            [PathBuf::from("/opt/sdk")]
        );
        assert_eq!(
            places("~/sdk", none, Some(home)),
            [PathBuf::from("/Users/a/sdk")]
        );
        let set = |name: &str| (name == "ANDROID_SDK_ROOT").then(|| OsString::from("/env/sdk"));
        let found = places("", set, Some(home));
        assert_eq!(found[0], PathBuf::from("/env/sdk"));
        assert_eq!(found.len(), 2);
        assert!(found[1].starts_with(home));
        assert_eq!(places("", none, None), Vec::<PathBuf>::new());
    }

    #[test]
    fn an_emulator_never_asks_about_metrics_and_boots_afresh_unless_quick_boot_is_on() {
        let window = AndroidDisplay::Window;
        let cold = start_args("swarmed_7", 5556, false, window);
        let started = vec!["-avd", "swarmed_7", "-port", "5556", "-no-metrics"];
        assert_eq!(cold, [started.clone(), vec!["-no-snapshot"]].concat());
        let quick = start_args("swarmed_7", 5556, true, window);
        assert_eq!(quick, started);
        for args in [cold, quick] {
            assert!(!args.iter().any(|arg| arg == "-no-snapshot-save"));
        }
    }

    #[test]
    fn only_the_panes_emulator_has_a_grpc_guarded_by_a_token_and_no_window() {
        let started = |quick_boot, display| start_args("swarmed_7", 5600, quick_boot, display);
        let pane_only = ["-no-window", "-grpc", "8600", "-grpc-use-token"];
        for quick_boot in [false, true] {
            let pane = started(quick_boot, AndroidDisplay::Pane);
            let window = started(quick_boot, AndroidDisplay::Window);
            // The window's is stage one's start, as it was before the pane.
            assert_eq!(
                pane,
                [window.clone(), pane_only.map(String::from).to_vec()].concat()
            );
            assert!(
                !window.iter().any(|arg| arg.starts_with("-grpc")),
                "{window:?}"
            );
            assert!(!window.iter().any(|arg| arg == "-no-window"), "{window:?}");
            assert!(!pane.iter().any(|arg| arg == "-grpc-use-jwt"), "{pane:?}");
        }
        assert!(has_grpc(AndroidDisplay::Pane));
        assert!(!has_grpc(AndroidDisplay::Window));
    }

    #[test]
    fn its_grpc_is_its_own_only_where_nothing_answers_on_ipv6() {
        assert_eq!(grpc_reached(false), Claim::Own);
        assert_eq!(grpc_reached(true), Claim::Unreachable);
    }

    #[test]
    fn an_emulator_is_the_tasks_only_if_its_console_names_the_tasks_folder() {
        let folder = tempfile::tempdir().expect("a folder");
        let own = folder.path().join("swarmed_7.avd");
        std::fs::create_dir_all(&own).expect("makes");
        let said = format!("{}\nOK\n", own.display());
        assert!(matches!(claim_of(&said, &own), Claim::Own));
        // Written another way to the same folder.
        let roundabout = format!("{}/../swarmed_7.avd/\r\nOK\r\n", own.display());
        assert!(names_folder(&roundabout, &own));
        let another = folder.path().join("swarmed_8.avd");
        let said = format!("{}\nOK\n", another.display());
        assert!(matches!(claim_of(&said, &own), Claim::Another));
        assert!(!names_folder("KO: unknown command\n", &own));
    }

    #[test]
    fn a_cold_start_deletes_the_snapshot_a_quick_one_saved_and_nothing_else() {
        let folder = tempfile::tempdir().expect("a folder");
        let saved = folder.path().join("snapshots/default_boot");
        std::fs::create_dir_all(&saved).expect("makes");
        std::fs::write(saved.join("ram.bin"), "ram").expect("writes");
        let data = folder.path().join("userdata-qemu.img.qcow2");
        std::fs::write(&data, "data").expect("writes");
        forget_snapshot(folder.path()).expect("deletes");
        assert!(!saved.exists());
        assert!(data.exists(), "what the task wrote stays");
        forget_snapshot(folder.path()).expect("none is fine");
    }
}
