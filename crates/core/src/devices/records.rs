//! What is written down of the tasks' devices, and where.
//!
//! - **Which device is the task's** stays in its folder, `devices/<task>/`: `ios/udid` names
//!   its simulator, `android/port` the port its emulator takes, and `android/avd/` holds its
//!   Android virtual device. Every folder of it is made for the user alone
//!   ([`private_folder`]), as a browser's is: the AVD's data holds whatever the app under test
//!   stored, a login among it.
//! - **Which one runs** is written under `run/devices/`, as a stack is: `<task>-ios` holds the
//!   simulator's UDID and how far it booted, `<task>-android.pid` the emulator's process, when
//!   it started, its port and how far it booted. The record's time of change is when the
//!   device was last started or brought forward, which the idle rule counts as use.
//! - **How an emulator is shown**, drawn in the Device pane or in a window of its own, is kept
//!   apart from its record, in the task's folder beside the AVD: `android/display` holds the
//!   process and when it started, as the record's first two lines do, then `pane` or `window`,
//!   and is written just before the record, which is never written without it: an emulator
//!   whose display cannot be written down is ended, its start refused. It has two jobs. It says how the running emulator
//!   is shown ([`running_display`]), but only while those two lines are the record's: once the
//!   record is gone or names another process, it says nothing of what runs, an emulator
//!   running with nothing written of it has a window, as every one a Swarmed before the pane
//!   started has, and the settings say how the next start is shown. And it says how the AVD's
//!   quick-boot snapshot was last saved ([`last_display`]), which a start shown otherwise
//!   deletes: that has to outlive the record, which a stop deletes, so the file is not under
//!   `run/` but beside the AVD, and goes with the task's folder, never left stray. Not in the
//!   record either, as every Swarmed marks a record ready by its last line, and reads its fourth
//!   as how far it booted: a line after it would be overwritten by an older one, and a line
//!   before it read as its stage. A Swarmed before the pane writes none: after its start, the
//!   word still names the start before.
//! - **Which one is being made**: from a start's first moment until something of the device
//!   runs, its record holds `making` alone, with no UDID or process yet (making a simulator
//!   with `simctl create`, or copying an AVD, takes a while, and the device is drawn booting
//!   meanwhile). Such a record is never read as running ([`running`]): what is written of a
//!   device being made is told apart ([`is_making`]).
//! - **What they take up on disk** is the task's folder and its simulator's data, which the
//!   default device set keeps in `~/Library/Developer/CoreSimulator/Devices/<udid>`
//!   ([`Paths::devices_kept`]): the storage counts both, and the clean-up lists both as one
//!   for a task that is gone.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::DevicePlatform;
use crate::Paths;
use crate::browser::{holds, process};
use crate::pasted::private_folder;
use crate::settings::AndroidDisplay;
use crate::stacks;

/// What a record holds while the task's device is being made: nothing of it runs yet.
const MAKING: &str = "making";

/// How many times `ps` is asked when an emulator just started, for its display to be written
/// down, and how long is waited between: once is enough, but where `ps` itself could not run.
const START_TRIES: u32 = 3;
const START_PAUSE: Duration = Duration::from_millis(50);

/// How far a running device is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    /// Started, not yet booted.
    Booting,
    /// Booted.
    Ready,
}

impl Stage {
    fn word(self) -> &'static str {
        match self {
            Self::Booting => "booting",
            Self::Ready => "ready",
        }
    }

    fn of(word: Option<&str>) -> Self {
        if word.is_some_and(|word| word.trim() == "ready") {
            Self::Ready
        } else {
            Self::Booting
        }
    }
}

/// A device written down as running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Running {
    pub(super) task: i64,
    pub(super) platform: DevicePlatform,
    /// The simulator's UDID, or the emulator's serial.
    pub(super) id: String,
    pub(super) stage: Stage,
    /// The emulator's process.
    pub(super) pid: Option<u32>,
}

/// Where the records of running devices are, in the data directory.
pub(crate) fn records(data_dir: &Path) -> PathBuf {
    data_dir.join("run").join("devices")
}

/// The record of the task's device on `platform`, while it runs.
pub(super) fn record(data_dir: &Path, task: i64, platform: DevicePlatform) -> PathBuf {
    let name = match platform {
        DevicePlatform::Ios => format!("{task}-ios"),
        DevicePlatform::Android => format!("{task}-android.pid"),
    };
    records(data_dir).join(name)
}

/// The lock held while the task's device on `platform` is started.
pub(super) fn start_lock(data_dir: &Path, task: i64, platform: DevicePlatform) -> PathBuf {
    records(data_dir).join(format!("{task}-{}.lock", platform.key()))
}

/// Deletes the locks the task's devices are started under, for a task that goes, as its
/// setup's is (`forget_setup_files`): not one held at the moment, by this process or another,
/// whose start still runs and goes on under it.
pub(super) fn forget_start_locks(data_dir: &Path, task: i64) {
    for platform in DevicePlatform::ALL {
        let lock = start_lock(data_dir, task, platform);
        if !crate::elsewhere::held_elsewhere(&lock) {
            std::fs::remove_file(lock).ok();
        }
    }
}

/// The lock held while the devices that run are counted, and an emulator's port is picked.
pub(super) fn count_lock(data_dir: &Path) -> PathBuf {
    records(data_dir).join("start.lock")
}

/// Whether some process, this one or another, is starting the task's device on `platform`.
pub(super) fn busy(data_dir: &Path, task: i64, platform: DevicePlatform) -> bool {
    let Ok(file) = File::open(start_lock(data_dir, task, platform)) else {
        return false;
    };
    // Taken, it is let go of at once as the file closes.
    !holds(&file).unwrap_or(true)
}

/// The task's device on `platform`, if it is written down as running. What is written of an
/// emulator that is no longer that process, or that ended, is forgotten ([`emulator_runs`]).
pub(super) fn running(data_dir: &Path, task: i64, platform: DevicePlatform) -> Option<Running> {
    let path = record(data_dir, task, platform);
    if is_making(&path) {
        return None;
    }
    let (pid, skip) = match platform {
        DevicePlatform::Ios => (None, 0),
        DevicePlatform::Android => (Some(emulator_runs(&path)?), 2),
    };
    let written = std::fs::read_to_string(&path).ok()?;
    let mut lines = written.lines().skip(skip).map(str::trim);
    let id = match platform {
        DevicePlatform::Ios => lines.next().filter(|udid| !udid.is_empty())?.to_string(),
        DevicePlatform::Android => serial(lines.next()?.parse().ok()?),
    };
    Some(Running {
        task,
        platform,
        id,
        stage: Stage::of(lines.next()),
        pid,
    })
}

/// The emulator the record at `path` names, while it is that process and runs. One that ended
/// is still that process until whoever started it takes note (a window closed by the user, an
/// emulator that crashed): its record is forgotten then too, never read as running.
fn emulator_runs(path: &Path) -> Option<u32> {
    let pid = process::kept(path)?;
    if stacks::alive_now(pid) {
        return Some(pid);
    }
    process::forget(path, pid);
    None
}

/// The processes of the emulators written down as running, of any task, whoever started them:
/// what they take is counted with Swarmed's (`usage.rs`).
pub(crate) fn emulator_pids(data_dir: &Path) -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir(records(data_dir)) else {
        return vec![];
    };
    let emulators = entries.flatten().filter(|entry| {
        let name = entry.file_name();
        named(&name.to_string_lossy())
            .is_some_and(|(_, platform)| platform == DevicePlatform::Android)
    });
    emulators
        .filter_map(|entry| emulator_runs(&entry.path()))
        .collect()
}

/// Every device written down as running, of any task.
pub(super) fn all_running(data_dir: &Path) -> Vec<Running> {
    let Ok(entries) = std::fs::read_dir(records(data_dir)) else {
        return vec![];
    };
    let mut found: Vec<(i64, DevicePlatform)> = entries
        .flatten()
        .filter_map(|entry| named(&entry.file_name().to_string_lossy()))
        .collect();
    found.sort_unstable();
    found
        .into_iter()
        .filter_map(|(task, platform)| running(data_dir, task, platform))
        .collect()
}

/// The task and platform a record is of, by its name.
fn named(name: &str) -> Option<(i64, DevicePlatform)> {
    if let Some(task) = name.strip_suffix("-ios") {
        return Some((task.parse().ok()?, DevicePlatform::Ios));
    }
    let task = name.strip_suffix("-android.pid")?;
    Some((task.parse().ok()?, DevicePlatform::Android))
}

/// Writes down, at `path`, that the task's device is being made.
pub(super) fn keep_making(path: &Path) {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).ok();
    }
    std::fs::write(path, format!("{MAKING}\n")).ok();
}

/// Whether the record at `path` says that its device is being made.
pub(super) fn is_making(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|written| written.trim() == MAKING)
}

/// Forgets the record at `path` if it still says that its device is being made. Says whether
/// it did.
pub(super) fn forget_making(path: &Path) -> bool {
    is_making(path) && std::fs::remove_file(path).is_ok()
}

/// Every device written down as being made, of any task.
pub(super) fn all_making(data_dir: &Path) -> Vec<(i64, DevicePlatform)> {
    let Ok(entries) = std::fs::read_dir(records(data_dir)) else {
        return vec![];
    };
    let mut found: Vec<(i64, DevicePlatform)> = entries
        .flatten()
        .filter(|entry| is_making(&entry.path()))
        .filter_map(|entry| named(&entry.file_name().to_string_lossy()))
        .collect();
    found.sort_unstable();
    found
}

/// Writes down that the simulator `udid` runs as the task's.
pub(super) fn keep_simulator(path: &Path, udid: &str, stage: Stage) {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).ok();
    }
    std::fs::write(path, format!("{udid}\n{}\n", stage.word())).ok();
}

/// Writes down that the emulator `pid` runs as the task's, on `port`.
pub(super) fn keep_emulator(path: &Path, pid: u32, port: u16, stage: Stage) {
    process::keep_noting(path, pid, &[&port.to_string(), stage.word()]);
}

/// Writes down that the device the record at `path` names by `first` (a UDID, or an
/// emulator's process) has booted; nothing if the record names another, or none: it was
/// stopped meanwhile.
pub(super) fn mark_ready(path: &Path, first: &str) {
    let Ok(written) = std::fs::read_to_string(path) else {
        return;
    };
    let mut lines: Vec<&str> = written.lines().collect();
    if lines.first().map(|line| line.trim()) != Some(first) {
        return;
    }
    if let Some(stage) = lines.last_mut() {
        *stage = Stage::Ready.word();
    }
    std::fs::write(path, format!("{}\n", lines.join("\n"))).ok();
}

/// Forgets the record of a simulator at `path` if it still names `udid`: a simulator started
/// since in its place keeps its record. (An emulator's is forgotten by its process,
/// `process::forget`.)
pub(super) fn forget_simulator(path: &Path, udid: &str) {
    let written = std::fs::read_to_string(path).unwrap_or_default();
    let first = written.lines().next().map(str::trim);
    if first == Some(udid) {
        std::fs::remove_file(path).ok();
    }
}

/// When the record at `path` was written first, where the file system keeps that: writing it
/// again in place keeps it, forgetting it and writing another does not.
pub(super) fn made_at(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.created().ok()
}

/// Says the device of the record at `path` was used now: started or brought forward.
pub(super) fn touch(path: &Path) {
    if let Ok(file) = File::options().write(true).open(path) {
        file.set_modified(SystemTime::now()).ok();
    }
}

/// When the device of the record at `path` was last started or brought forward, in seconds
/// since 1970.
pub(super) fn touched(path: &Path) -> Option<i64> {
    let changed = std::fs::metadata(path).ok()?.modified().ok()?;
    let since = changed.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_secs()).ok()
}

/// What names the task's simulator.
pub(crate) fn udid_file(paths: &Paths, task: i64) -> PathBuf {
    paths.device(task).join("ios").join("udid")
}

/// What names the port of the task's emulator.
pub(super) fn port_file(paths: &Paths, task: i64) -> PathBuf {
    paths.device(task).join("android").join("port")
}

/// The folder of the task's own Android virtual device, `ANDROID_AVD_HOME` for its emulator.
pub(super) fn avd_home(paths: &Paths, task: i64) -> PathBuf {
    paths.device(task).join("android").join("avd")
}

/// Where the task's emulator writes what it prints.
pub(super) fn emulator_output(paths: &Paths, task: i64) -> PathBuf {
    paths.device(task).join("android").join("emulator.log")
}

/// What says how the task's emulator was last started: in the Device pane or a window.
fn display_file(paths: &Paths, task: i64) -> PathBuf {
    paths.device(task).join("android").join("display")
}

/// Writes down that the task's emulator, process `pid`, is started with `display`: before its
/// record is written, under the same two first lines, which tie the one to the other. Why not,
/// where it cannot be: `ps` gives the process no start, even asked again a moment later, as
/// for one that is gone; or the file cannot be written. Its record is not written then, and
/// it is ended: written down as running without it, one drawn in the Device pane would be read
/// as in a window it does not have.
pub(super) fn keep_display(
    paths: &Paths,
    task: i64,
    pid: u32,
    display: AndroidDisplay,
) -> Result<(), String> {
    let started = start_of(pid).ok_or_else(|| {
        format!("its emulator (process {pid}) was gone as it started: `ps` gives it no start")
    })?;
    let word = match display {
        AndroidDisplay::Pane => "pane",
        AndroidDisplay::Window => "window",
    };
    write_id(
        &display_file(paths, task),
        &format!("{pid}\n{started}\n{word}"),
    )
    .map_err(|error| format!("how its emulator is shown could not be written down: {error}"))
}

/// When the process `pid` started, as `ps` words it ([`stacks::started_at`]), asked again
/// briefly where it says nothing. It waits without Tokio, as it runs within the count of a
/// start (`Core::counted`), which takes no `async` code.
fn start_of(pid: u32) -> Option<String> {
    (0..START_TRIES).find_map(|tried| {
        if tried > 0 {
            std::thread::sleep(START_PAUSE);
        }
        stacks::started_at(pid)
    })
}

/// How the task's emulator written down as running was started: what `android/display` says
/// while it names the process the record does, else a window.
pub(super) fn running_display(paths: &Paths, task: i64) -> AndroidDisplay {
    let record = record(&paths.data_dir, task, DevicePlatform::Android);
    let record = std::fs::read_to_string(record).unwrap_or_default();
    let kept = std::fs::read_to_string(display_file(paths, task)).unwrap_or_default();
    let head = |written: &str| -> Vec<String> {
        written
            .lines()
            .take(2)
            .map(|line| line.trim().to_string())
            .collect()
    };
    if head(&record).len() == 2 && head(&record) == head(&kept) {
        display_of(&kept)
    } else {
        AndroidDisplay::Window
    }
}

/// How the task's emulator was last started, by a Swarmed that writes it down: a window where
/// nothing is, as before the Device pane.
pub(super) fn last_display(paths: &Paths, task: i64) -> AndroidDisplay {
    display_of(&std::fs::read_to_string(display_file(paths, task)).unwrap_or_default())
}

/// The display `android/display` names on its third line: the pane only where it says so.
fn display_of(written: &str) -> AndroidDisplay {
    match written.lines().nth(2).map(str::trim) {
        Some("pane") => AndroidDisplay::Pane,
        _ => AndroidDisplay::Window,
    }
}

/// What one of the files naming a task's device says.
pub(super) fn read_id(path: &Path) -> Option<String> {
    let written = std::fs::read_to_string(path).ok()?;
    let id = written.trim();
    (!id.is_empty()).then(|| id.to_string())
}

/// The port the file at `path` names.
pub(super) fn read_port(path: &Path) -> Option<u16> {
    read_id(path)?.parse().ok()
}

/// Writes one of the files naming a task's device, in a folder of the user's alone, as every
/// folder of the task's devices is.
pub(super) fn write_id(path: &Path, id: &str) -> crate::error::Result<()> {
    if let Some(folder) = path.parent() {
        private_folder(folder)?;
    }
    std::fs::write(path, format!("{id}\n"))?;
    Ok(())
}

/// The tasks with a folder of devices, by their ids.
fn tasks_with_devices(paths: &Paths) -> Vec<i64> {
    let Ok(entries) = std::fs::read_dir(paths.devices_root()) else {
        return vec![];
    };
    let task = |entry: std::fs::DirEntry| entry.file_name().to_str()?.parse::<i64>().ok();
    let mut tasks: Vec<i64> = entries.flatten().filter_map(task).collect();
    tasks.sort_unstable();
    tasks
}

/// The port each task but `except` is given for its emulator, by task.
pub(super) fn ports_given(paths: &Paths, except: i64) -> Vec<(i64, u16)> {
    let tasks = tasks_with_devices(paths)
        .into_iter()
        .filter(|task| *task != except);
    let given = |task| Some((task, read_port(&port_file(paths, task))?));
    tasks.filter_map(given).collect()
}

/// Takes the port the task was given back, if it is still `port`: another task is given it.
pub(super) fn forget_port(paths: &Paths, task: i64, port: u16) {
    let file = port_file(paths, task);
    if read_port(&file) == Some(port) {
        std::fs::remove_file(file).ok();
    }
}

/// Each task's simulator, by its UDID where that is written as a UDID is ([`plain_udid`]).
pub(crate) fn simulators_named(paths: &Paths) -> Vec<(i64, String)> {
    let named = |task| {
        let udid = read_id(&udid_file(paths, task)).filter(|udid| plain_udid(udid))?;
        Some((task, udid))
    };
    tasks_with_devices(paths)
        .into_iter()
        .filter_map(named)
        .collect()
}

/// The serial of the emulator on `port`, by which `adb` takes it.
pub(super) fn serial(port: u16) -> String {
    format!("emulator-{port}")
}

/// Where the simulators of the default device set keep their data, each in a folder named by
/// its UDID: in the user's home as Swarmed knows it (`Paths::user_home`), which a test sets.
fn simulators_root(paths: &Paths) -> PathBuf {
    paths
        .user_home()
        .join("Library")
        .join("Developer")
        .join("CoreSimulator")
        .join("Devices")
}

/// Whether `udid` is written as a UDID is, letters, digits and dashes, and so names one folder
/// and no other place.
fn plain_udid(udid: &str) -> bool {
    !udid.is_empty()
        && udid
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '-')
}

/// What of a task's devices is on disk, for what they take up and the clean-up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DevicesKept {
    /// The task's own folder, `devices/<task>/`, which may be gone.
    pub(crate) folder: PathBuf,
    /// Its simulator's folder in the default device set, if its UDID is written down; which
    /// may be gone too.
    pub(crate) simulator: Option<PathBuf>,
    /// Whether its Android virtual device is made.
    pub(crate) avd: bool,
}

impl DevicesKept {
    /// Every folder of it, whose sizes add up to what it takes: the task's own, then its
    /// simulator's.
    pub(crate) fn folders(&self) -> Vec<PathBuf> {
        std::iter::once(self.folder.clone())
            .chain(self.simulator.clone())
            .collect()
    }
}

impl Paths {
    /// What of the devices of the task with id `task` is on disk: its folder, its simulator's
    /// data where the default device set keeps it, and whether its AVD is made.
    pub(crate) fn devices_kept(&self, task: i64) -> DevicesKept {
        let udid = read_id(&udid_file(self, task)).filter(|udid| plain_udid(udid));
        let avd = super::android::made(&avd_home(self, task), &super::android::avd_id(task));
        DevicesKept {
            folder: self.device(task),
            simulator: udid.map(|udid| simulators_root(self).join(udid)),
            avd,
        }
    }

    /// Every folder the tasks' devices take: `devices/`, and the simulator's data of each task
    /// whose UDID is written down there.
    pub(crate) fn devices_folders(&self) -> Vec<PathBuf> {
        let root = simulators_root(self);
        let simulators = simulators_named(self).into_iter();
        std::iter::once(self.devices_root())
            .chain(simulators.map(|(_, udid)| root.join(udid)))
            .collect()
    }
}

/// Paths under `root` alone, for tests.
#[cfg(test)]
pub(super) fn paths_in(root: &Path) -> Paths {
    Paths {
        data_dir: root.join("data"),
        worktrees_root: root.join("worktrees"),
        claude_config: root.join("claude.json"),
        codex_config: root.join("codex.toml"),
        opencode_config_dir: root.join("opencode"),
        grok_config: root.join("grok/config.toml"),
        cursor_mcp: root.join("cursor/mcp.json"),
        chrome_caches: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_are_named_by_task_and_platform_and_nothing_else_is_taken() {
        assert_eq!(named("7-ios"), Some((7, DevicePlatform::Ios)));
        assert_eq!(named("12-android.pid"), Some((12, DevicePlatform::Android)));
        assert_eq!(named("7-ios.lock"), None);
        assert_eq!(named("start.lock"), None);
        assert_eq!(named("x-ios"), None);
        let data = Path::new("/data");
        assert_eq!(
            record(data, 7, DevicePlatform::Android),
            Path::new("/data/run/devices/7-android.pid")
        );
        assert_eq!(
            start_lock(data, 7, DevicePlatform::Ios),
            Path::new("/data/run/devices/7-ios.lock")
        );
    }

    #[test]
    fn a_device_being_made_is_never_read_as_running_and_is_forgotten_only_as_such() {
        let folder = tempfile::tempdir().expect("a folder");
        let data = folder.path();
        for platform in DevicePlatform::ALL {
            let path = record(data, 6, platform);
            keep_making(&path);
            assert!(is_making(&path));
            assert_eq!(running(data, 6, platform), None);
            assert!(path.exists(), "not taken for a record gone stale");
        }
        assert_eq!(all_running(data), vec![]);
        assert_eq!(emulator_pids(data), Vec::<u32>::new());
        let both = vec![(6, DevicePlatform::Ios), (6, DevicePlatform::Android)];
        assert_eq!(all_making(data), both);
        let ios = record(data, 6, DevicePlatform::Ios);
        keep_simulator(&ios, "AAAA", Stage::Booting);
        assert!(!forget_making(&ios), "made since: its record stays");
        assert!(ios.exists());
        assert!(forget_making(&record(data, 6, DevicePlatform::Android)));
        assert_eq!(all_making(data), vec![]);
    }

    #[test]
    fn a_simulator_is_marked_ready_only_while_its_record_names_it() {
        let folder = tempfile::tempdir().expect("a folder");
        let data = folder.path();
        let path = record(data, 3, DevicePlatform::Ios);
        keep_simulator(&path, "AAAA", Stage::Booting);
        let one = running(data, 3, DevicePlatform::Ios).expect("written down");
        assert_eq!((one.id.as_str(), one.stage), ("AAAA", Stage::Booting));
        mark_ready(&path, "BBBB");
        assert_eq!(
            running(data, 3, DevicePlatform::Ios).map(|one| one.stage),
            Some(Stage::Booting)
        );
        mark_ready(&path, "AAAA");
        assert_eq!(
            running(data, 3, DevicePlatform::Ios).map(|one| one.stage),
            Some(Stage::Ready)
        );
        forget_simulator(&path, "BBBB");
        assert!(path.exists(), "another simulator's record stays");
        forget_simulator(&path, "AAAA");
        assert_eq!(running(data, 3, DevicePlatform::Ios), None);
    }

    #[test]
    fn a_tasks_devices_are_its_folder_and_its_simulators_data_named_by_a_plain_udid() {
        let folder = tempfile::tempdir().expect("a folder");
        let paths = paths_in(folder.path());
        let simulators = folder
            .path()
            .join("Library/Developer/CoreSimulator/Devices");
        let none = paths.devices_kept(3);
        assert_eq!((none.simulator, none.avd), (None, false));
        assert_eq!(none.folder, folder.path().join("data/devices/3"));
        write_id(&udid_file(&paths, 3), "AAAA-1111").expect("writes");
        std::fs::create_dir_all(avd_home(&paths, 3)).expect("makes");
        std::fs::write(avd_home(&paths, 3).join("swarmed_3.ini"), "").expect("writes");
        let kept = paths.devices_kept(3);
        assert_eq!(kept.simulator, Some(simulators.join("AAAA-1111")));
        assert!(kept.avd);
        assert_eq!(
            kept.folders(),
            [paths.device(3), simulators.join("AAAA-1111")]
        );
        // What would name another place than one folder of the set is never taken for a UDID.
        write_id(&udid_file(&paths, 4), "../../..").expect("writes");
        assert_eq!(paths.devices_kept(4).simulator, None);
        std::fs::create_dir_all(paths.devices_root().join("notes")).expect("makes");
        assert_eq!(
            paths.devices_folders(),
            [paths.devices_root(), simulators.join("AAAA-1111")]
        );
    }

    #[test]
    fn an_emulator_is_read_from_its_record_while_it_is_that_process() {
        let folder = tempfile::tempdir().expect("a folder");
        let data = folder.path();
        let path = record(data, 4, DevicePlatform::Android);
        keep_emulator(&path, std::process::id(), 5556, Stage::Booting);
        mark_ready(&path, &std::process::id().to_string());
        let one = running(data, 4, DevicePlatform::Android).expect("this process runs");
        assert_eq!(one.id, "emulator-5556");
        assert_eq!(one.stage, Stage::Ready);
        assert_eq!(one.pid, Some(std::process::id()));
        assert_eq!(all_running(data), vec![one]);
        // A process that is gone: what was written is forgotten.
        std::fs::write(&path, "999999\nMon Jan  1 00:00:00 2001\n5556\nready\n").expect("writes");
        assert_eq!(running(data, 4, DevicePlatform::Android), None);
        assert!(!path.exists());
    }

    #[test]
    fn an_emulators_display_is_its_own_only_while_it_names_the_process_its_record_does() {
        let folder = tempfile::tempdir().expect("a folder");
        let paths = paths_in(folder.path());
        let data = &paths.data_dir;
        let path = record(data, 4, DevicePlatform::Android);
        let me = std::process::id();
        // Nothing written: a window, as before the pane.
        assert_eq!(running_display(&paths, 4), AndroidDisplay::Window);
        assert_eq!(last_display(&paths, 4), AndroidDisplay::Window);
        keep_display(&paths, 4, me, AndroidDisplay::Pane).expect("written");
        assert_eq!(last_display(&paths, 4), AndroidDisplay::Pane);
        assert_eq!(
            running_display(&paths, 4),
            AndroidDisplay::Window,
            "no record yet"
        );
        keep_emulator(&path, me, 5556, Stage::Booting);
        assert_eq!(running_display(&paths, 4), AndroidDisplay::Pane);
        mark_ready(&path, &me.to_string());
        assert_eq!(running_display(&paths, 4), AndroidDisplay::Pane);
        let one = running(data, 4, DevicePlatform::Android).expect("read as it was");
        assert_eq!(
            (one.id.as_str(), one.stage),
            ("emulator-5556", Stage::Ready)
        );
        // Started since by a Swarmed that writes no display: a window of its own.
        let written = std::fs::read_to_string(&path).expect("written");
        let other = written.replacen(&me.to_string(), "1", 1);
        std::fs::write(&path, other).expect("writes");
        assert_eq!(running_display(&paths, 4), AndroidDisplay::Window);
        keep_display(&paths, 4, me, AndroidDisplay::Window).expect("written");
        std::fs::write(&path, written).expect("writes");
        assert_eq!(running_display(&paths, 4), AndroidDisplay::Window);
        assert_eq!(
            display_of("1\nThu\ntab\n"),
            AndroidDisplay::Window,
            "a word unknown"
        );
    }

    #[test]
    fn a_display_is_not_written_for_a_process_with_no_start_or_where_it_cannot_be_and_says_why() {
        let folder = tempfile::tempdir().expect("a folder");
        let paths = paths_in(folder.path());
        let mut child = std::process::Command::new("true").spawn().expect("starts");
        let pid = child.id();
        child.wait().expect("ends");
        let refused = keep_display(&paths, 4, pid, AndroidDisplay::Pane).expect_err("gone");
        assert!(refused.contains("was gone as it started"), "{refused}");
        assert!(!display_file(&paths, 4).exists());
        // A folder in the file's place: it cannot be written.
        std::fs::create_dir_all(display_file(&paths, 4)).expect("test setup");
        let me = std::process::id();
        let refused = keep_display(&paths, 4, me, AndroidDisplay::Pane).expect_err("unwritten");
        assert!(refused.contains("could not be written down"), "{refused}");
    }

    #[test]
    fn an_emulator_that_ended_is_not_read_as_running_before_it_is_reaped() {
        let folder = tempfile::tempdir().expect("a folder");
        let data = folder.path();
        let path = record(data, 5, DevicePlatform::Android);
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("starts");
        keep_emulator(&path, child.id(), 5558, Stage::Ready);
        assert!(running(data, 5, DevicePlatform::Android).is_some());
        assert_eq!(emulator_pids(data), [child.id()]);
        child.kill().expect("ends");
        // Ended, and not yet taken note of by whoever started it.
        assert_eq!(running(data, 5, DevicePlatform::Android), None);
        assert!(!path.exists(), "what was written is forgotten");
        assert_eq!(emulator_pids(data), Vec::<u32>::new());
        child.wait().expect("reaps");
    }
}
