//! A task's Android emulator: the SDK it comes from, the virtual device of the task's own, its
//! port, and its process. What is said here was seen of emulator 37.3 and adb 1.0.41 (#716).
//!
//! - **The task's AVD** is the picked one's two files. `<name>.ini`, in the AVD home, names
//!   its folder in `path`; `path.rel`, relative to `~/.android`, is read only where that folder
//!   is missing. That folder's `config.ini` names the system image relative to the SDK, and
//!   holds placeholders the emulator fills from the `.ini`'s name (`avd.id=<build>`). The
//!   task's `.ini` is the picked one's with its own folder, and a `path.rel` that names no
//!   other AVD's. Its `config.ini` is the picked one's as it is, but for its id and shown name
//!   where it has them (Android Studio writes them, `avdmanager` does not), and without any
//!   line naming a file in the picked one's folder, such as an SD card's image, which the
//!   task's would write into. The emulator makes the rest of the folder (its data, its
//!   snapshots) as it first boots.
//! - **Started** with `-no-metrics`, which a future emulator will otherwise ask about and wait
//!   for, and with `-no-snapshot` unless the `android_quick_boot` setting is on (what that
//!   changes is said there). Before a start without, the snapshot a quick-booted one saved is
//!   deleted: loaded at a later quick boot, it would put the disk back as it was then. Never
//!   `-no-snapshot-save`, whose writes the next loading of a snapshot throws away.
//! - **Its own, or none.** An emulator whose console port or the next one is taken does not
//!   fail: it boots, binds neither, says nothing, and `adb` never sees it. So one started is
//!   the task's only once its console names the task's AVD folder (`adb emu avd path`), which
//!   a good start does within a second. One that does not is ended by its process and started
//!   on another free pair, looked for from a place in the range picked at random so as not to
//!   meet again what took the last. Where another emulator answers, it took the pair as this
//!   one started: that costs a moment, and the start goes on through every free pair. Where
//!   nothing answers within [`CLAIM_LIMIT`], something that is no emulator holds the pair, or
//!   the emulator cannot listen: that costs the wait, and [`UNHEARD_TRIES`] such pairs end the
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
//!   of every other emulator. `netsimd` ends by itself once no emulator is left.

use std::ffi::OsString;
use std::fs::File;
use std::hash::BuildHasher;
use std::ops::RangeInclusive;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::records::{self, Running, Stage};
use super::{BOOT_LIMIT, DevicePlatform, NOT_PICKED, refused};
use crate::browser::process;
use crate::error::{Error, Result};
use crate::settings::Settings;
use crate::store::Task;
use crate::{Core, stacks};

/// The ports an emulator's console may take; `adb`'s is the next one up. Past the 5584 the
/// emulator's help gives, 5682 and 5684 were seen to work.
pub(super) const PORTS: RangeInclusive<u16> = 5554..=5682;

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
        let listed = self.run(command, LIST_LIMIT).await?;
        // It may print lines of its own, such as where it keeps crash reports.
        Ok(listed
            .lines()
            .map(str::trim)
            .filter(|line| plain_name(line))
            .map(String::from)
            .collect())
    }

    /// Starts the emulator on the AVD `id` in `avd_home`, on `port`, its output in `output`;
    /// from its snapshot if `quick_boot`.
    fn start(
        &self,
        id: &str,
        port: u16,
        avd_home: &Path,
        output: &Path,
        quick_boot: bool,
    ) -> std::result::Result<Child, String> {
        if let Some(folder) = output.parent() {
            crate::pasted::private_folder(folder).map_err(|error| error.to_string())?;
        }
        let out = File::create(output).map_err(|error| error.to_string())?;
        let err = out.try_clone().map_err(|error| error.to_string())?;
        // With the standard library, not Tokio: the emulator is to outlive whatever runtime
        // asked for it, as a command line that prints the serial and ends.
        Command::new(&self.emulator)
            .args(start_args(id, port, quick_boot))
            .env("ANDROID_AVD_HOME", avd_home)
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
        self.run(command, ADB_LIMIT).await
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

    async fn run(
        &self,
        mut command: tokio::process::Command,
        limit: Duration,
    ) -> std::result::Result<String, String> {
        command
            .env("PATH", crate::shellenv::path())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let ran = tokio::time::timeout(limit, command.output()).await;
        let output = ran
            .map_err(|_| "it did not answer in time".to_string())?
            .map_err(|error| error.to_string())?;
        if !output.status.success() {
            return Err(output.status.to_string());
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

/// Waits until the emulator `serial` of `sdk`, which is `child`, has booted; why not if it ends
/// first or takes too long.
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

/// What a started emulator's console says of it.
enum Claim {
    /// It names the task's AVD.
    Own,
    /// It names another's: another emulator took the ports as this one started, and this one
    /// runs unseen.
    Another,
    /// Nothing answered in time: something else holds the ports, or it cannot listen.
    Unheard,
    /// The emulator ended by itself, as said.
    Ended(String),
}

/// Waits for the console of the emulator `child`, started on `port`, to say whether it is the
/// one whose AVD is in `folder`.
async fn claim(sdk: &Sdk, port: u16, folder: &Path, child: &mut Child) -> Claim {
    let (serial, until) = (records::serial(port), Instant::now() + CLAIM_LIMIT);
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Claim::Ended(format!("it ended before it booted ({status})"));
        }
        if let Some(said) = sdk.avd_path(&serial).await {
            return claim_of(&said, folder);
        }
        if Instant::now() >= until {
            return Claim::Unheard;
        }
        tokio::time::sleep(POLL).await;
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
/// request, then a SIGKILL. Says whether it is gone.
async fn end_emulator(pid: u32, child: Option<Child>, grace: Duration) -> bool {
    let Some(mut child) = process::ended_within(pid, child, grace).await else {
        return true;
    };
    let left = stacks::end_leftovers(vec![pid]).await;
    if let Some(child) = &mut child {
        child.try_wait().ok();
    }
    left.is_empty()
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
        let (child, port) = core.counted(task, DevicePlatform::Android, spawned).await?;
        core.devices_changed();
        match core.emulator_claimed(task, start, child, port).await? {
            Started::Own(child) => return Ok((child, port)),
            Started::Lost { heard } => unheard += usize::from(!heard),
        }
        tried.push(port);
        if unheard >= UNHEARD_TRIES {
            let reason = format!(
                "it was started on the ports {tried:?} and never answered as the task's: \
                 something else may hold them, or keep it from listening"
            );
            return Err(refused(task, DevicePlatform::Android, reason));
        }
    }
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
}

/// What the emulator is started with: the AVD `id` on `port`, never asking about metrics, and
/// without snapshots unless `quick_boot`.
fn start_args(id: &str, port: u16, quick_boot: bool) -> Vec<String> {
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
    args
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

/// The port the task's emulator takes: the one in `file`, unless another task holds it, or it
/// was tried (`held`), or something else listens on it; else a free one, written there. That is
/// the lowest from the `from`th pair of [`PORTS`] on, round the range: the first for a first
/// try, a scattered one for another ([`scattered`]).
fn port_for(file: &Path, held: &[u16], from: usize) -> std::result::Result<u16, String> {
    let kept = records::read_port(file).filter(|port| !held.contains(port) && port_free(*port));
    if let Some(port) = kept {
        return Ok(port);
    }
    let port = free_port_from(held, from).ok_or_else(|| {
        format!(
            "every port an emulator can take ({} to {}) is in use",
            PORTS.start(),
            PORTS.end()
        )
    })?;
    records::write_id(file, &port.to_string()).map_err(|error| error.to_string())?;
    Ok(port)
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

/// Whether `name` can be an AVD's: letters, digits, `.`, `_` and `-`, not starting with a dot.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// The value of `key` in an AVD's `.ini` or `config.ini`.
fn value<'a>(ini: &'a str, key: &str) -> Option<&'a str> {
    ini.lines().find_map(|line| {
        let (named, value) = line.split_once('=')?;
        (named.trim() == key).then(|| value.trim())
    })
}

/// Makes the AVD `id` in `to_home` from the user's AVD `picked` in `from_home`, shown as
/// `display`: its two files copied, not its data.
pub(super) fn copy_avd(
    from_home: &Path,
    picked: &str,
    to_home: &Path,
    id: &str,
    display: &str,
) -> std::result::Result<(), String> {
    if !plain_name(picked) {
        return Err(format!(
            "`{picked}` is not the name of an Android virtual device"
        ));
    }
    let not_found = |error: std::io::Error| {
        format!(
            "the Android virtual device {picked} was not found in {}: {error}",
            from_home.display()
        )
    };
    let ini =
        std::fs::read_to_string(from_home.join(format!("{picked}.ini"))).map_err(not_found)?;
    let folder = value(&ini, "path")
        .map(PathBuf::from)
        .filter(|folder| folder.is_dir())
        .unwrap_or_else(|| from_home.join(format!("{picked}.avd")));
    let config = std::fs::read_to_string(folder.join("config.ini")).map_err(not_found)?;
    let own = to_home.join(format!("{id}.avd"));
    let written = |error: std::io::Error| format!("its virtual device could not be made: {error}");
    crate::pasted::private_folder(&own)
        .map_err(|error| format!("its virtual device could not be made: {error}"))?;
    std::fs::write(
        own.join("config.ini"),
        config_for(&config, &folder, id, display),
    )
    .map_err(written)?;
    // Last: its being there says the AVD is made.
    std::fs::write(to_home.join(format!("{id}.ini")), ini_for(&ini, &own, id)).map_err(written)
}

/// The `.ini` of the AVD `id` in `folder`, from the picked one's: the same, but for its own
/// folder in `path`, and a `path.rel` that names no other AVD's.
fn ini_for(picked: &str, folder: &Path, id: &str) -> String {
    let path = format!("path={}", folder.display());
    let own = |line: &str| match line.split_once('=').map(|(key, _)| key.trim()) {
        Some("path") => path.clone(),
        Some("path.rel") => format!("path.rel=avd/{id}.avd"),
        _ => line.to_string(),
    };
    let mut lines: Vec<String> = picked.lines().map(own).collect();
    if !lines.contains(&path) {
        lines.push(path);
    }
    lines.join("\n") + "\n"
}

/// The `config.ini` of the AVD `id`, from the picked one's, whose folder is `picked_folder`:
/// the same, but for its own id and shown name where it has them, and without any line that
/// names a file in the picked one's folder.
fn config_for(picked: &str, picked_folder: &Path, id: &str, display: &str) -> String {
    let theirs = picked_folder.to_string_lossy();
    let own = |line: &str| -> Option<String> {
        let Some((key, value)) = line.split_once('=') else {
            return Some(line.to_string());
        };
        match key.trim() {
            "AvdId" => Some(format!("AvdId={id}")),
            "avd.ini.displayname" => Some(format!("avd.ini.displayname={display}")),
            _ if value.contains(theirs.as_ref()) => None,
            _ => Some(line.to_string()),
        }
    };
    let lines: Vec<String> = picked.lines().filter_map(own).collect();
    lines.join("\n") + "\n"
}

/// The first even port of [`PORTS`] from its `from`th on, round the range, that is not `held`
/// and that nothing listens on, with the one after it.
fn free_port_from(held: &[u16], from: usize) -> Option<u16> {
    let pairs: Vec<u16> = PORTS.step_by(2).collect();
    let (earlier, onward) = pairs.split_at(from % pairs.len());
    onward
        .iter()
        .chain(earlier)
        .copied()
        .find(|port| !held.contains(port) && port_free(*port))
}

/// A place in [`PORTS`] picked at random, for a start tried again: one that lost its port to
/// another starting at the same moment (another Swarmed on other data, which no lock of these
/// keeps apart) would otherwise go for the same next one as that other's next start.
fn scattered() -> usize {
    let random = std::collections::hash_map::RandomState::new().hash_one(Instant::now());
    usize::try_from(random % u64::from(*PORTS.end())).unwrap_or_default()
}

/// Whether nothing listens on `port`, nor on the one after it, which `adb` takes.
fn port_free(port: u16) -> bool {
    [port, port + 1]
        .into_iter()
        .all(|port| std::net::TcpListener::bind(("127.0.0.1", port)).is_ok())
}

impl Core {
    /// Starts the task's emulator, making its AVD first if it has none. Its sessions running
    /// here are started again if its port moved, even if it then would not start: their
    /// variables name the port.
    pub(super) async fn emulator_up(&self, task: &Task) -> Result<()> {
        let platform = DevicePlatform::Android;
        if let Some(one) = records::running(&self.paths.data_dir, task.id, platform) {
            return match (one.stage, one.pid) {
                // The start that wrote it went before it booted: this one holds the lock.
                (Stage::Booting, Some(pid)) => self.emulator_left_booting(task, pid, &one.id).await,
                _ => Ok(()),
            };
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
        if !settings.android_quick_boot {
            forget_snapshot(&folder).map_err(refuse)?;
        }
        let start = Start {
            sdk: &sdk,
            avds,
            folder,
            quick_boot: settings.android_quick_boot,
        };
        let port_file = records::port_file(&self.paths, task.id);
        let before = records::read_port(&port_file);
        let started = started_own(self, task, &start).await;
        if records::read_port(&port_file) != before {
            self.restart_task_sessions(task.id);
        }
        let (child, port) = started?;
        self.emulator_wait(task, &sdk, child, port).await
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
    /// else took it, or it was `tried`; and writes it down.
    fn emulator_spawn(
        &self,
        task: &Task,
        start: &Start<'_>,
        tried: &[u16],
    ) -> Result<(Child, u16)> {
        let refuse = |reason: String| refused(task, DevicePlatform::Android, reason);
        let file = records::port_file(&self.paths, task.id);
        let mut held = records::ports_held(&self.paths, task.id);
        held.extend_from_slice(tried);
        let from = if tried.is_empty() { 0 } else { scattered() };
        let port = port_for(&file, &held, from).map_err(refuse)?;
        let output = records::emulator_output(&self.paths, task.id);
        let id = avd_id(task.id);
        let child = start
            .sdk
            .start(&id, port, &start.avds, &output, start.quick_boot)
            .map_err(refuse)?;
        let record = records::record(&self.paths.data_dir, task.id, DevicePlatform::Android);
        records::keep_emulator(&record, child.id(), port, Stage::Booting);
        Ok((child, port))
    }

    /// The emulator `child`, started on `port`, if its console says it is the task's; else
    /// it is ended by its process, for another pair of ports to be tried. One that ended by
    /// itself is forgotten, and why said.
    async fn emulator_claimed(
        &self,
        task: &Task,
        start: &Start<'_>,
        mut child: Child,
        port: u16,
    ) -> Result<Started> {
        let pid = child.id();
        let lost = |heard| move |()| Started::Lost { heard };
        match claim(start.sdk, port, &start.folder, &mut child).await {
            Claim::Own => Ok(Started::Own(child)),
            Claim::Another => self.emulator_unseen(task, pid, child).await.map(lost(true)),
            Claim::Unheard => self
                .emulator_unseen(task, pid, child)
                .await
                .map(lost(false)),
            Claim::Ended(reason) => Err(self.emulator_failed(task, pid, true, &reason)),
        }
    }

    /// Ends an emulator of the task's that runs unseen, by its process, and forgets it.
    async fn emulator_unseen(&self, task: &Task, pid: u32, child: Child) -> Result<()> {
        let platform = DevicePlatform::Android;
        if !end_emulator(pid, Some(child), Duration::ZERO).await {
            return Err(refused(task, platform, would_not_end(pid)));
        }
        process::forget(
            &records::record(&self.paths.data_dir, task.id, platform),
            pid,
        );
        Ok(())
    }

    /// Why the task's emulator `pid` would not start, with what it printed; forgotten if it is
    /// `gone`.
    fn emulator_failed(&self, task: &Task, pid: u32, gone: bool, reason: &str) -> Error {
        let platform = DevicePlatform::Android;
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

    /// Waits for the task's emulator to boot, and briefly for its storage. One that does not
    /// boot is ended and forgotten, with what it printed said.
    async fn emulator_wait(
        &self,
        task: &Task,
        sdk: &Sdk,
        mut child: Child,
        port: u16,
    ) -> Result<()> {
        let platform = DevicePlatform::Android;
        let (pid, serial) = (child.id(), records::serial(port));
        let ended = || {
            let status = child.try_wait().ok().flatten();
            status.map(|status| format!(" ({status})"))
        };
        if let Err(reason) = booted(sdk, &serial, ended).await {
            let gone = end_emulator(pid, Some(child), Duration::ZERO).await;
            return Err(self.emulator_failed(task, pid, gone, &reason));
        }
        storage_ready(sdk, &serial).await;
        let record = records::record(&self.paths.data_dir, task.id, platform);
        records::mark_ready(&record, &pid.to_string());
        self.devices
            .started(&self.paths.data_dir, task.id, platform, Some(child));
        self.devices_changed();
        Ok(())
    }

    /// Waits for the task's emulator `pid`, `serial`, to boot, and briefly for its storage, as
    /// [`Core::emulator_wait`] does, for one a start left booting as it went (a Swarmed that
    /// quit or ended as it waited): with its process alone, not a child of this one. One that
    /// does not boot is ended by its process and forgotten, with why said; never left booting.
    async fn emulator_left_booting(&self, task: &Task, pid: u32, serial: &str) -> Result<()> {
        let platform = DevicePlatform::Android;
        let settings = self.settings()?;
        let sdk =
            Sdk::find(&settings.android_sdk).map_err(|reason| refused(task, platform, reason))?;
        let record = records::record(&self.paths.data_dir, task.id, platform);
        let ended = || (process::kept(&record) != Some(pid)).then(String::new);
        if let Err(reason) = booted(&sdk, serial, ended).await {
            let gone = end_emulator(pid, None, Duration::ZERO).await;
            return Err(self.emulator_failed(task, pid, gone, &reason));
        }
        storage_ready(&sdk, serial).await;
        records::mark_ready(&record, &pid.to_string());
        self.devices_changed();
        Ok(())
    }

    /// Asks the emulator to close if its console says it is the task's, then ends its process
    /// alone. Says why not if it would not end.
    pub(super) async fn emulator_stop(
        &self,
        one: &Running,
        child: Option<Child>,
    ) -> Option<String> {
        let pid = one.pid?;
        let chosen = self.settings().map(|settings| settings.android_sdk);
        let folder = avd_folder(&records::avd_home(&self.paths, one.task), one.task);
        let asked = match Sdk::find(&chosen.unwrap_or_default()) {
            Ok(sdk) => sdk.close_if_of(&one.id, &folder).await,
            Err(_) => false,
        };
        let grace = if asked { CLOSE_GRACE } else { Duration::ZERO };
        let gone = end_emulator(pid, child, grace).await;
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
        let chosen = self.settings().map_err(|error: Error| error.to_string())?;
        let sdk = Sdk::find(&chosen.android_sdk)?;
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
    fn a_tasks_avd_is_the_picked_ones_two_files_with_its_own_folder() {
        // As `avdmanager` writes them: no absolute path in `config.ini`, and placeholders the
        // emulator fills from the `.ini`'s name.
        let picked_folder = Path::new("/Users/a/.android/avd/Pixel_9_API_37.2.avd");
        let config = "PlayStore.enabled=false\nabi.type=arm64-v8a\navd.id=<build>\n\
                      avd.ini.encoding=UTF-8\navd.name=<build>\n\
                      disk.dataPartition.path=<temp>\nhw.ramSize=4096\n\
                      image.sysdir.1=system-images/android-37.2/google_apis/arm64-v8a/\n\
                      target=android-37.2\n";
        let display = "demo/one (Swarmed)";
        assert_eq!(
            config_for(config, picked_folder, "swarmed_7", display),
            config,
            "the same, byte for byte"
        );
        // As Android Studio writes them: its own id and name, and perhaps a card of its own.
        let studio = "AvdId=Pixel_9\nhw.ramSize=4096\navd.ini.displayname=Pixel 9\n\
                      sdcard.path=/Users/a/.android/avd/Pixel_9_API_37.2.avd/sdcard.img\n";
        let own = config_for(studio, picked_folder, "swarmed_7", display);
        assert_eq!(
            own,
            "AvdId=swarmed_7\nhw.ramSize=4096\navd.ini.displayname=demo/one (Swarmed)\n"
        );

        let ini = "avd.ini.encoding=UTF-8\npath=/Users/a/.android/avd/Pixel_9_API_37.2.avd\n\
                   path.rel=avd/Pixel_9_API_37.2.avd\ntarget=android-37.2\n";
        let folder = Path::new("/data/devices/7/android/avd/swarmed_7.avd");
        assert_eq!(
            ini_for(ini, folder, "swarmed_7"),
            "avd.ini.encoding=UTF-8\npath=/data/devices/7/android/avd/swarmed_7.avd\n\
             path.rel=avd/swarmed_7.avd\ntarget=android-37.2\n"
        );
    }

    #[test]
    fn an_emulator_never_asks_about_metrics_and_boots_afresh_unless_quick_boot_is_on() {
        let cold = start_args("swarmed_7", 5556, false);
        assert_eq!(
            cold,
            [
                "-avd",
                "swarmed_7",
                "-port",
                "5556",
                "-no-metrics",
                "-no-snapshot"
            ]
        );
        let quick = start_args("swarmed_7", 5556, true);
        assert_eq!(quick, ["-avd", "swarmed_7", "-port", "5556", "-no-metrics"]);
        for args in [cold, quick] {
            assert!(!args.iter().any(|arg| arg == "-no-snapshot-save"));
        }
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

    #[test]
    fn only_a_plain_name_is_taken_for_an_avd() {
        assert!(plain_name("Pixel_9_API_36"));
        assert!(plain_name("my-phone.2"));
        for odd in ["", ".hidden", "../x", "a b", "INFO    | Storing crashdata"] {
            assert!(!plain_name(odd), "{odd}");
        }
    }

    #[test]
    fn a_port_is_even_free_and_held_by_no_other_task() {
        let held: Vec<u16> = PORTS.step_by(2).take(3).collect();
        let port = free_port_from(&held, 0).expect("a port is free");
        assert!(port.is_multiple_of(2) && PORTS.contains(&port));
        assert!(!held.contains(&port));
        let taken = std::net::TcpListener::bind(("127.0.0.1", port)).expect("binds");
        assert!(!port_free(port), "something listens on it");
        assert_ne!(free_port_from(&held, 0), Some(port));
        drop(taken);
    }

    #[test]
    fn a_port_tried_again_is_looked_for_from_a_scattered_place_round_the_range() {
        let pairs: Vec<u16> = PORTS.step_by(2).collect();
        let free = free_port_from(&[], 0).expect("a port is free");
        let at = pairs
            .iter()
            .position(|port| *port == free)
            .expect("one of them");
        let others: Vec<u16> = pairs.iter().copied().filter(|port| *port != free).collect();
        // From just past the only one not held, the look goes round to it.
        assert_eq!(free_port_from(&others, at + 1), Some(free));
        assert_eq!(free_port_from(&others, at + 1 + pairs.len()), Some(free));
        assert!((0..20).all(|_| scattered() < usize::from(*PORTS.end())));
    }
}
