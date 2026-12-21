//! A task's Android emulator: the SDK it comes from, the virtual device of the task's own, its
//! port, and its process.
//!
//! An Android virtual device (AVD) is two files: `<name>.ini` in the AVD home, whose `path`
//! names its folder, and that folder's `config.ini`, which names its system image relative to
//! the SDK (`image.sysdir.1`) and its hardware. The task's is those two copied and renamed;
//! the emulator makes the rest of its folder (its data, its snapshots) as it first boots. A
//! line of the picked AVD's `config.ini` that names a file in the picked AVD's own folder,
//! such as an SD card's image, is left out: the task's would write into the picked one's.

use std::ffi::OsString;
use std::fs::File;
use std::ops::RangeInclusive;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::records::{self, Running, Stage};
use super::{BOOT_LIMIT, DevicePlatform, NOT_PICKED, refused};
use crate::Core;
use crate::browser::process;
use crate::error::{Error, Result};
use crate::settings::Settings;
use crate::store::Task;

/// The ports an emulator's console may take; `adb`'s is the next one up.
pub(super) const PORTS: RangeInclusive<u16> = 5554..=5682;

/// How long one `adb` command is given.
const ADB_LIMIT: Duration = Duration::from_secs(10);

/// How long `emulator -list-avds` is given.
const LIST_LIMIT: Duration = Duration::from_secs(30);

/// How often a booting emulator is asked whether it has.
const POLL: Duration = Duration::from_millis(500);

/// How long an emulator asked to close is given to, saving its state, before its processes are
/// ended.
const CLOSE_GRACE: Duration = Duration::from_secs(20);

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

    /// Starts the emulator on the AVD `id` in `avd_home`, on `port`, its output in `output`.
    fn start(
        &self,
        id: &str,
        port: u16,
        avd_home: &Path,
        output: &Path,
    ) -> std::result::Result<Child, String> {
        if let Some(folder) = output.parent() {
            std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        }
        let out = File::create(output).map_err(|error| error.to_string())?;
        let err = out.try_clone().map_err(|error| error.to_string())?;
        // With the standard library, not Tokio: the emulator is to outlive whatever runtime
        // asked for it, as a command line that prints the serial and ends.
        Command::new(&self.emulator)
            .args(["-avd", id, "-port", &port.to_string()])
            .env("ANDROID_AVD_HOME", avd_home)
            .env("ANDROID_HOME", &self.root)
            .env("ANDROID_SDK_ROOT", &self.root)
            .env("PATH", crate::shellenv::path())
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err)
            // A group of its own, so that the emulator's helpers can be ended with it.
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
async fn booted(sdk: &Sdk, serial: &str, child: &mut Child) -> std::result::Result<(), String> {
    let until = Instant::now() + BOOT_LIMIT;
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!("it ended before it booted ({status})"));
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

/// The port the task's emulator takes: the one in `file`, unless another task holds it
/// (`held`) or something else listens on it, else the lowest free one, written there. Says
/// whether it is another than it had.
fn port_for(file: &Path, held: &[u16]) -> std::result::Result<(u16, bool), String> {
    let kept = records::read_port(file).filter(|port| !held.contains(port) && port_free(*port));
    if let Some(port) = kept {
        return Ok((port, false));
    }
    let port = free_port(held).ok_or_else(|| {
        format!(
            "every port an emulator can take ({} to {}) is in use",
            PORTS.start(),
            PORTS.end()
        )
    })?;
    records::write_id(file, &port.to_string()).map_err(|error| error.to_string())?;
    Ok((port, true))
}

/// Where the SDK is looked for, in order: the folder the settings name alone, if they name one
/// (`~/` as the home folder); else those the environment's `ANDROID_HOME` and
/// `ANDROID_SDK_ROOT` name, then Android Studio's.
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
    std::fs::create_dir_all(&own).map_err(written)?;
    std::fs::write(
        own.join("config.ini"),
        config_for(&config, &folder, id, display),
    )
    .map_err(written)?;
    // Last: its being there says the AVD is made.
    std::fs::write(to_home.join(format!("{id}.ini")), ini_for(&ini, &own, id)).map_err(written)
}

/// The `.ini` of the AVD `id` in `folder`, from the picked one's: the same target, its own
/// folder.
fn ini_for(picked: &str, folder: &Path, id: &str) -> String {
    let mut lines: Vec<String> = picked
        .lines()
        .filter(|line| !matches!(line.split_once('='), Some((key, _)) if key.trim().starts_with("path")))
        .map(String::from)
        .collect();
    lines.push(format!("path={}", folder.display()));
    lines.push(format!("path.rel=avd/{id}.avd"));
    lines.join("\n") + "\n"
}

/// The `config.ini` of the AVD `id`, from the picked one's, whose folder is `picked_folder`:
/// its own id and name, and nothing that points into the picked one's folder.
fn config_for(picked: &str, picked_folder: &Path, id: &str, display: &str) -> String {
    let theirs = picked_folder.to_string_lossy();
    let mut lines: Vec<String> = picked
        .lines()
        .filter(|line| {
            let Some((key, value)) = line.split_once('=') else {
                return true;
            };
            let key = key.trim();
            key != "AvdId" && key != "avd.ini.displayname" && !value.contains(theirs.as_ref())
        })
        .map(String::from)
        .collect();
    lines.push(format!("AvdId={id}"));
    lines.push(format!("avd.ini.displayname={display}"));
    lines.join("\n") + "\n"
}

/// The lowest port of [`PORTS`] that is not `held` and that nothing listens on, with the one
/// after it.
fn free_port(held: &[u16]) -> Option<u16> {
    PORTS
        .step_by(2)
        .find(|port| !held.contains(port) && port_free(*port))
}

/// Whether nothing listens on `port`, nor on the one after it, which `adb` takes.
fn port_free(port: u16) -> bool {
    [port, port + 1]
        .into_iter()
        .all(|port| std::net::TcpListener::bind(("127.0.0.1", port)).is_ok())
}

impl Core {
    /// Starts the task's emulator, making its AVD first if it has none.
    pub(super) async fn emulator_up(&self, task: &Task) -> Result<()> {
        let platform = DevicePlatform::Android;
        if records::running(&self.paths.data_dir, task.id, platform).is_some() {
            return Ok(());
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
        let spawned = || self.emulator_spawn(task, &sdk, &avds);
        let (child, port, moved) = self.counted(task, platform, spawned).await?;
        self.devices_changed();
        if moved {
            self.restart_task_sessions(task.id);
        }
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

    /// Starts the task's emulator on its port, or on a free one if it has none or something
    /// else took it, and writes it down. Says whether its port moved.
    fn emulator_spawn(&self, task: &Task, sdk: &Sdk, avds: &Path) -> Result<(Child, u16, bool)> {
        let refuse = |reason: String| refused(task, DevicePlatform::Android, reason);
        let file = records::port_file(&self.paths, task.id);
        let held = records::ports_held(&self.paths, task.id);
        let (port, moved) = port_for(&file, &held).map_err(refuse)?;
        let output = records::emulator_output(&self.paths, task.id);
        let child = sdk
            .start(&avd_id(task.id), port, avds, &output)
            .map_err(refuse)?;
        let record = records::record(&self.paths.data_dir, task.id, DevicePlatform::Android);
        records::keep_emulator(&record, child.id(), port, Stage::Booting);
        Ok((child, port, moved))
    }

    /// Waits for the task's emulator to boot. One that does not is ended and forgotten, with
    /// what it printed said.
    async fn emulator_wait(
        &self,
        task: &Task,
        sdk: &Sdk,
        mut child: Child,
        port: u16,
    ) -> Result<()> {
        let platform = DevicePlatform::Android;
        let record = records::record(&self.paths.data_dir, task.id, platform);
        let pid = child.id();
        if let Err(reason) = booted(sdk, &records::serial(port), &mut child).await {
            let gone = process::end(pid, Some(child), false).await;
            gone.then(|| process::forget(&record, pid));
            self.devices_changed();
            let said = process::said(&records::emulator_output(&self.paths, task.id));
            return Err(refused(task, platform, format!("{reason}{said}")));
        }
        records::mark_ready(&record, &pid.to_string());
        self.devices.started(task.id, platform, Some(child));
        self.devices_changed();
        Ok(())
    }

    /// Asks the emulator to close, then ends its processes. Says why not if they would not end.
    pub(super) async fn emulator_stop(
        &self,
        one: &Running,
        child: Option<Child>,
    ) -> Option<String> {
        let pid = one.pid?;
        let chosen = self.settings().map(|settings| settings.android_sdk);
        if let Ok(sdk) = Sdk::find(&chosen.unwrap_or_default()) {
            sdk.adb(&one.id, &["emu", "kill"]).await.ok();
        }
        let left = process::ended_within(pid, child, CLOSE_GRACE).await;
        let gone = match left {
            None => true,
            Some(child) => process::end(pid, child, false).await,
        };
        let record = records::record(&self.paths.data_dir, one.task, DevicePlatform::Android);
        if gone {
            process::forget(&record, pid);
        }
        (!gone).then(|| format!("its emulator (process {pid}) would not end, and is left running"))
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
    fn a_tasks_avd_is_the_picked_ones_two_files_with_its_own_name_and_folder() {
        let picked_folder = Path::new("/Users/a/.android/avd/Pixel_9.avd");
        let config = "AvdId=Pixel_9\nhw.ramSize=4096\nimage.sysdir.1=system-images/android-36/google_apis/arm64-v8a/\navd.ini.displayname=Pixel 9\nsdcard.path=/Users/a/.android/avd/Pixel_9.avd/sdcard.img\n";
        let own = config_for(config, picked_folder, "swarmed_7", "demo/one (Swarmed)");
        assert_eq!(value(&own, "AvdId"), Some("swarmed_7"));
        assert_eq!(
            value(&own, "avd.ini.displayname"),
            Some("demo/one (Swarmed)")
        );
        assert_eq!(value(&own, "hw.ramSize"), Some("4096"));
        assert_eq!(
            value(&own, "image.sysdir.1"),
            Some("system-images/android-36/google_apis/arm64-v8a/")
        );
        assert_eq!(
            value(&own, "sdcard.path"),
            None,
            "the picked one's own card"
        );

        let ini = "avd.ini.encoding=UTF-8\npath=/Users/a/.android/avd/Pixel_9.avd\npath.rel=avd/Pixel_9.avd\ntarget=android-36\n";
        let folder = Path::new("/data/devices/7/android/avd/swarmed_7.avd");
        let own = ini_for(ini, folder, "swarmed_7");
        assert_eq!(
            value(&own, "path"),
            Some("/data/devices/7/android/avd/swarmed_7.avd")
        );
        assert_eq!(value(&own, "path.rel"), Some("avd/swarmed_7.avd"));
        assert_eq!(value(&own, "target"), Some("android-36"));
        assert_eq!(own.matches("path=").count(), 1);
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
        let port = free_port(&held).expect("a port is free");
        assert!(port.is_multiple_of(2) && PORTS.contains(&port));
        assert!(!held.contains(&port));
        let taken = std::net::TcpListener::bind(("127.0.0.1", port)).expect("binds");
        assert!(!port_free(port), "something listens on it");
        assert_ne!(free_port(&held), Some(port));
        drop(taken);
    }
}
