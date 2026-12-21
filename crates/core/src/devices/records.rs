//! What is written down of the tasks' devices, and where.
//!
//! - **Which device is the task's** stays in its folder, `devices/<task>/`: `ios/udid` names
//!   its simulator, `android/port` the port its emulator takes, and `android/avd/` holds its
//!   Android virtual device.
//! - **Which one runs** is written under `run/devices/`, as a stack is: `<task>-ios` holds the
//!   simulator's UDID and how far it booted, `<task>-android.pid` the emulator's process, when
//!   it started, its port and how far it booted. The record's time of change is when the
//!   device was last started or brought forward, which the idle rule counts as use.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::DevicePlatform;
use crate::Paths;
use crate::browser::{holds, process};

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
/// emulator that is no longer that process is forgotten.
pub(super) fn running(data_dir: &Path, task: i64, platform: DevicePlatform) -> Option<Running> {
    let path = record(data_dir, task, platform);
    let (pid, skip) = match platform {
        DevicePlatform::Ios => (None, 0),
        DevicePlatform::Android => (Some(process::kept(&path)?), 2),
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

/// Forgets the record at `path` if it still names `id` (a UDID or a serial) and nothing else:
/// a device started since in its place keeps its record.
pub(super) fn forget(path: &Path, id: &str) {
    let written = std::fs::read_to_string(path).unwrap_or_default();
    let first = written.lines().next().map(str::trim);
    if first == Some(id) {
        std::fs::remove_file(path).ok();
    }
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

/// Writes one of the files naming a task's device.
pub(super) fn write_id(path: &Path, id: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(path, format!("{id}\n"))
}

/// The ports other tasks' emulators are given, which no other takes.
pub(super) fn ports_held(paths: &Paths, except: i64) -> Vec<u16> {
    let Ok(entries) = std::fs::read_dir(paths.devices_root()) else {
        return vec![];
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_string_lossy().parse::<i64>().ok())
        .filter(|task| *task != except)
        .filter_map(|task| read_port(&port_file(paths, task)))
        .collect()
}

/// The serial of the emulator on `port`, by which `adb` takes it.
pub(super) fn serial(port: u16) -> String {
    format!("emulator-{port}")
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
        forget(&path, "BBBB");
        assert!(path.exists(), "another simulator's record stays");
        forget(&path, "AAAA");
        assert_eq!(running(data, 3, DevicePlatform::Ios), None);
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
}
