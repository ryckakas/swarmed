//! A task's iOS Simulator, through `xcrun simctl`, and its window, through `open`.
//!
//! What `simctl` lists is read as JSON (`simctl list -j`): `devicetypes` and `runtimes` are
//! lists with an `identifier` and a `name` each, `devices` lists the simulators by runtime,
//! each with its `udid` and `state` (`Shutdown`, `Booting`, `Booted`, `Shutting Down`).
//! Anything else in it is read past. `simctl list` takes one section, or none for all of them:
//! a word after the section is a search term (`simctl list -j devicetypes runtimes` lists the
//! device types named like "runtimes", none), so the choices are read from one `simctl list -j`.
//!
//! A start for an agent opens the window too, behind what the user is doing (`open -g`): the
//! simulator boots without one (`bootstatus -b`), and agents and the user are told it runs in
//! a window the user sees.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use tokio::process::Command;

use super::records::{self, Running, Stage};
use super::{BOOT_LIMIT, DeviceChoice, DevicePlatform, IosChoices, NOT_PICKED, refused};
use crate::Core;
use crate::agent_setup::find_program;
use crate::error::Result;
use crate::settings::Settings;
use crate::store::Task;

/// How long a `simctl` command other than a boot is given.
const COMMAND_LIMIT: Duration = Duration::from_secs(60);

/// How long `open` is given.
const OPEN_LIMIT: Duration = Duration::from_secs(20);

/// The most of what a tool printed that is said when it failed.
const LAST_WORDS: usize = 1_000;

/// Why there is no iOS Simulator here, when no `xcrun` is found.
pub(super) fn missing() -> &'static str {
    if cfg!(target_os = "macos") {
        "Xcode was not found: the iOS Simulator comes with it"
    } else {
        "the iOS Simulator runs only on a Mac"
    }
}

/// `simctl`, run through the `xcrun` found.
#[derive(Debug)]
pub(super) struct Simctl {
    xcrun: PathBuf,
}

impl Simctl {
    /// The `xcrun` among `tool_dirs`, if there is one.
    pub(super) fn find(tool_dirs: &[PathBuf]) -> Option<Self> {
        find_program("xcrun", tool_dirs).map(|xcrun| Self { xcrun })
    }

    /// Every simulator by its UDID, with its state.
    pub(super) async fn devices(&self) -> std::result::Result<HashMap<String, String>, String> {
        let listed = self.run(&["list", "-j", "devices"], COMMAND_LIMIT).await?;
        states_in(&listed)
    }

    /// The device types and runtimes a simulator can be made of.
    pub(super) async fn choices(&self) -> std::result::Result<IosChoices, String> {
        let listed = self.run(&["list", "-j"], COMMAND_LIMIT).await?;
        choices_in(&listed)
    }

    /// Makes a simulator called `name` of `device_type`, on `runtime` or the newest that takes
    /// it, and says its UDID.
    async fn create(
        &self,
        name: &str,
        device_type: &str,
        runtime: Option<&str>,
    ) -> std::result::Result<String, String> {
        let mut asked = vec!["create", name, device_type];
        asked.extend(runtime);
        let printed = self.run(&asked, COMMAND_LIMIT).await?;
        udid_in(&printed)
            .map(str::to_string)
            .ok_or_else(|| format!("simctl made no simulator it named: {}", printed.trim()))
    }

    /// Boots the simulator, and waits until it has.
    async fn boot(&self, udid: &str) -> std::result::Result<(), String> {
        self.run(&["bootstatus", udid, "-b"], BOOT_LIMIT)
            .await
            .map(drop)
    }

    async fn shutdown(&self, udid: &str) -> std::result::Result<(), String> {
        self.run(&["shutdown", udid], COMMAND_LIMIT).await.map(drop)
    }

    async fn delete(&self, udid: &str) -> std::result::Result<(), String> {
        self.run(&["delete", udid], COMMAND_LIMIT).await.map(drop)
    }

    /// Runs `simctl` with `args`, for at most `limit`: what it printed, or why not.
    async fn run(&self, args: &[&str], limit: Duration) -> std::result::Result<String, String> {
        let what = args.first().copied().unwrap_or_default();
        let mut command = Command::new(&self.xcrun);
        command.arg("simctl").args(args);
        let printed = run(command, limit).await;
        printed.map_err(|reason| format!("`simctl {what}` failed: {reason}"))
    }
}

/// Runs `command` with the user's `PATH`, for at most `limit`: what it printed, or why not.
async fn run(mut command: Command, limit: Duration) -> std::result::Result<String, String> {
    command
        .env("PATH", crate::shellenv::path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let ran = tokio::time::timeout(limit, command.output()).await;
    let output = ran
        .map_err(|_| "it did not answer in time".to_string())?
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let said = said.trim();
    let mut from = said.len().saturating_sub(LAST_WORDS);
    while !said.is_char_boundary(from) {
        from += 1;
    }
    let status = output.status;
    Err(match &said[from..] {
        "" => status.to_string(),
        said => format!("{said} ({status})"),
    })
}

/// The UDID `simctl create` printed: its last line that says anything, if that is a UDID.
fn udid_in(printed: &str) -> Option<&str> {
    let last = printed
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())?;
    is_udid(last).then_some(last)
}

/// Whether `said` is a UDID as `simctl` writes one: five groups of 8, 4, 4, 4 and 12 hex digits.
fn is_udid(said: &str) -> bool {
    let groups: Vec<&str> = said.split('-').collect();
    let lengths: Vec<usize> = groups.iter().map(|group| group.len()).collect();
    lengths == [8, 4, 4, 4, 12] && said.chars().all(|c| c == '-' || c.is_ascii_hexdigit())
}

/// Whether a simulator in `state` runs: booted, or booting.
pub(super) fn up(state: Option<&String>) -> bool {
    state.is_some_and(|state| state == "Booted" || state == "Booting")
}

/// Opens the simulator's window, brought forward if `raise`, else behind what the user is
/// doing (`open -g`): in Device Hub, by its id, or in `Simulator.app` where no app takes
/// Device Hub's addresses (before Xcode 27). `Simulator.app` reads `-CurrentDeviceUDID` only
/// as it is launched: one that runs already only comes forward, with a window for each
/// simulator booted.
async fn open_window(
    tool_dirs: &[PathBuf],
    udid: &str,
    raise: bool,
) -> std::result::Result<(), String> {
    let open = find_program("open", tool_dirs)
        .ok_or_else(|| "it runs, but no `open` was found to show its window".to_string())?;
    let behind = if raise { None } else { Some("-g") };
    let mut hub = Command::new(&open);
    hub.args(behind)
        .arg(format!("devices://device/open?id={udid}"));
    if run(hub, OPEN_LIMIT).await.is_ok() {
        return Ok(());
    }
    let mut simulator = Command::new(&open);
    simulator
        .args(behind)
        .args(["-a", "Simulator", "--args", "-CurrentDeviceUDID", udid]);
    let opened = run(simulator, OPEN_LIMIT).await;
    opened
        .map(drop)
        .map_err(|reason| format!("it runs, but its window could not be opened: {reason}"))
}

/// What `simctl list -j` says, as far as it is read.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Listed {
    devicetypes: Vec<Listing>,
    runtimes: Vec<Listing>,
    devices: HashMap<String, Vec<Simulator>>,
}

/// A device type or a runtime.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Listing {
    identifier: String,
    name: String,
    /// A device type's: `iPhone`, `iPad`, `Apple Watch`, ...
    product_family: String,
    /// A runtime's: `iOS`, `watchOS`, ...
    platform: String,
    /// A runtime's, such as `27.0`.
    version: String,
    /// A runtime's; one that is not is missing parts.
    #[serde(default = "yes")]
    is_available: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
struct Simulator {
    udid: String,
    state: String,
}

fn listed(json: &str) -> std::result::Result<Listed, String> {
    serde_json::from_str(json)
        .map_err(|error| format!("simctl said what was not understood: {error}"))
}

/// Every simulator `simctl list -j devices` lists, by UDID, with its state.
fn states_in(json: &str) -> std::result::Result<HashMap<String, String>, String> {
    let devices = listed(json)?.devices.into_values().flatten();
    Ok(devices.map(|device| (device.udid, device.state)).collect())
}

/// What a simulator can be made of, from `simctl list -j`: iPhones and iPads, and the iOS
/// runtimes that are there whole, newest first.
fn choices_in(json: &str) -> std::result::Result<IosChoices, String> {
    let listed = listed(json)?;
    let phone_or_pad = |kind: &Listing| match kind.product_family.as_str() {
        "iPhone" | "iPad" => true,
        "" => kind.name.starts_with("iPhone") || kind.name.starts_with("iPad"),
        _ => false,
    };
    let device_types = listed
        .devicetypes
        .into_iter()
        .filter(phone_or_pad)
        .map(choice)
        .collect();
    let mut runtimes: Vec<Listing> = listed
        .runtimes
        .into_iter()
        .filter(|runtime| runtime.is_available && runtime.platform == "iOS")
        .collect();
    runtimes.sort_by_key(|runtime| std::cmp::Reverse(version_of(&runtime.version)));
    Ok(IosChoices {
        device_types,
        runtimes: runtimes.into_iter().map(choice).collect(),
    })
}

fn choice(listing: Listing) -> DeviceChoice {
    DeviceChoice {
        id: listing.identifier,
        name: listing.name,
    }
}

/// A version such as `27.0.1`, as numbers to sort by.
fn version_of(written: &str) -> Vec<u32> {
    written
        .split('.')
        .map(|part| part.parse().unwrap_or_default())
        .collect()
}

impl Core {
    /// Starts the task's simulator, making it first if it has none or the one it had is gone,
    /// and opens its window: brought forward if `raise`, else behind what the user is doing.
    pub(super) async fn simulator_up(&self, task: &Task, raise: bool) -> Result<()> {
        let refuse = |reason: String| refused(task, DevicePlatform::Ios, reason);
        let settings = self.settings()?;
        if settings.ios_device_type.is_empty() {
            return Err(refuse(NOT_PICKED.to_string()));
        }
        let simctl = Simctl::find(&self.tool_dirs).ok_or_else(|| refuse(missing().to_string()))?;
        let states = simctl.devices().await.map_err(refuse)?;
        let file = records::udid_file(&self.paths, task.id);
        let kept = records::read_id(&file).filter(|udid| states.contains_key(udid));
        let udid = if let Some(udid) = kept {
            udid
        } else {
            self.simulator_made(task, &settings, &simctl).await?
        };
        let record = records::record(&self.paths.data_dir, task.id, DevicePlatform::Ios);
        if states.get(&udid).is_some_and(|state| state == "Booted") {
            self.simulator_found_booted(task, &udid, &record);
        } else {
            self.simulator_boot(task, &simctl, &udid, &record).await?;
        }
        open_window(&self.tool_dirs, &udid, raise)
            .await
            .map_err(refuse)
    }

    /// Makes the task's simulator, of the device type and runtime the settings pick, and
    /// restarts its sessions, which name the one it had, if any. Says its UDID.
    async fn simulator_made(
        &self,
        task: &Task,
        settings: &Settings,
        simctl: &Simctl,
    ) -> Result<String> {
        let name = self.device_name(task);
        let runtime = Some(settings.ios_runtime.as_str()).filter(|r| !r.is_empty());
        let made = simctl
            .create(&name, &settings.ios_device_type, runtime)
            .await;
        let udid = made.map_err(|reason| refused(task, DevicePlatform::Ios, reason))?;
        records::write_id(&records::udid_file(&self.paths, task.id), &udid)?;
        self.restart_task_sessions(task.id);
        Ok(udid)
    }

    /// Writes down the task's simulator, found booted, as running, if it is not yet: booted by
    /// hand, or by a Swarmed that went.
    fn simulator_found_booted(&self, task: &Task, udid: &str, record: &Path) {
        let known = records::running(&self.paths.data_dir, task.id, DevicePlatform::Ios);
        if known.is_some_and(|one| one.id == udid && one.stage == Stage::Ready) {
            return;
        }
        records::keep_simulator(record, udid, Stage::Ready);
        self.devices_changed();
    }

    /// Boots the task's simulator, once there is room for one more device. One stopped while it
    /// booted (its record forgotten, by this Swarmed or another) is shut down again once
    /// `bootstatus -b` has booted it all the same, and the start refused: none runs that
    /// nothing is written of.
    async fn simulator_boot(
        &self,
        task: &Task,
        simctl: &Simctl,
        udid: &str,
        record: &Path,
    ) -> Result<()> {
        let platform = DevicePlatform::Ios;
        let kept = || {
            records::keep_simulator(record, udid, Stage::Booting);
            Ok(())
        };
        self.counted(task, platform, kept).await?;
        self.devices_changed();
        if let Err(reason) = simctl.boot(udid).await {
            // One given up on may boot all the same: none runs that nobody knows of.
            simctl.shutdown(udid).await.ok();
            records::forget(record, udid);
            self.devices_changed();
            return Err(refused(
                task,
                platform,
                format!("it would not boot: {reason}"),
            ));
        }
        let still = records::running(&self.paths.data_dir, task.id, platform);
        if still.is_none_or(|one| one.id != udid) {
            simctl.shutdown(udid).await.ok();
            let reason = "it was stopped while it started".to_string();
            return Err(refused(task, platform, reason));
        }
        records::mark_ready(record, udid);
        self.devices
            .started(&self.paths.data_dir, task.id, platform, None);
        self.devices_changed();
        Ok(())
    }

    /// Shuts the simulator down. Says why not if it would not; one that was not running is
    /// stopped as well as any.
    pub(super) async fn simulator_stop(&self, one: &Running) -> Option<String> {
        let record = records::record(&self.paths.data_dir, one.task, DevicePlatform::Ios);
        let Some(simctl) = Simctl::find(&self.tool_dirs) else {
            records::forget(&record, &one.id);
            return None;
        };
        let Err(reason) = simctl.shutdown(&one.id).await else {
            records::forget(&record, &one.id);
            return None;
        };
        let states = simctl.devices().await.unwrap_or_default();
        if up(states.get(&one.id)) {
            return Some(format!(
                "its simulator would not shut down, and is left running: {reason}"
            ));
        }
        records::forget(&record, &one.id);
        None
    }

    /// Deletes the simulator `udid`, if there is one and it is still there. Says why not if it
    /// could not be, or `simctl` could not say whether it is there: the folder that names it is
    /// then kept, for the clean-up to list.
    pub(super) async fn simulator_delete(&self, udid: Option<&str>) -> Option<String> {
        let udid = udid?;
        let Some(simctl) = Simctl::find(&self.tool_dirs) else {
            return Some(format!(
                "its simulator {udid} could not be deleted: {}",
                missing()
            ));
        };
        let states = match simctl.devices().await {
            Ok(states) => states,
            Err(reason) => {
                return Some(format!(
                    "its simulator {udid} could not be deleted: {reason}"
                ));
            }
        };
        if !states.contains_key(udid) {
            return None;
        }
        let deleted = simctl.delete(udid).await;
        deleted
            .err()
            .map(|reason| format!("its simulator {udid} could not be deleted: {reason}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTED: &str = r#"{
      "devicetypes": [
        { "productFamily": "iPhone", "identifier": "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro", "name": "iPhone 17 Pro", "bundlePath": "/x" },
        { "productFamily": "Apple Watch", "identifier": "com.apple.CoreSimulator.SimDeviceType.Apple-Watch-Ultra-3", "name": "Apple Watch Ultra 3" },
        { "productFamily": "iPad", "identifier": "com.apple.CoreSimulator.SimDeviceType.iPad-Air-13", "name": "iPad Air 13-inch" }
      ],
      "runtimes": [
        { "platform": "iOS", "identifier": "com.apple.CoreSimulator.SimRuntime.iOS-26-2", "name": "iOS 26.2", "version": "26.2", "isAvailable": true },
        { "platform": "iOS", "identifier": "com.apple.CoreSimulator.SimRuntime.iOS-27-0", "name": "iOS 27.0", "version": "27.0", "isAvailable": true },
        { "platform": "iOS", "identifier": "com.apple.CoreSimulator.SimRuntime.iOS-25-0", "name": "iOS 25.0", "version": "25.0", "isAvailable": false },
        { "platform": "watchOS", "identifier": "com.apple.CoreSimulator.SimRuntime.watchOS-12-0", "name": "watchOS 12.0", "version": "12.0", "isAvailable": true }
      ],
      "devices": {
        "com.apple.CoreSimulator.SimRuntime.iOS-27-0": [
          { "udid": "AAAA-1", "state": "Booted", "name": "iPhone 17 Pro", "isAvailable": true },
          { "udid": "BBBB-2", "state": "Shutdown", "name": "demo/one (Swarmed)" }
        ],
        "com.apple.CoreSimulator.SimRuntime.iOS-26-2": []
      }
    }"#;

    #[test]
    fn iphones_ipads_and_whole_ios_runtimes_are_offered_newest_first() {
        let choices = choices_in(LISTED).expect("reads");
        let names = |list: &[DeviceChoice]| -> Vec<String> {
            list.iter().map(|one| one.name.clone()).collect()
        };
        assert_eq!(
            names(&choices.device_types),
            ["iPhone 17 Pro", "iPad Air 13-inch"]
        );
        assert_eq!(names(&choices.runtimes), ["iOS 27.0", "iOS 26.2"]);
        assert_eq!(
            choices.runtimes[0].id,
            "com.apple.CoreSimulator.SimRuntime.iOS-27-0"
        );
    }

    #[test]
    fn the_udid_made_is_the_last_line_simctl_printed_if_that_is_a_udid() {
        let udid = "1A2B3C4D-0000-4E5F-8A9B-0123456789AB";
        assert_eq!(udid_in(&format!("{udid}\n")), Some(udid));
        assert_eq!(
            udid_in(&format!("Creating the device...\n  {udid}  \n\n")),
            Some(udid)
        );
        assert_eq!(udid_in(&format!("{udid}\nsomething after\n")), None);
        assert_eq!(udid_in("1A2B3C4D-0000-4E5F-8A9B-0123456789AZ"), None);
        assert_eq!(udid_in("1A2B3C4D00004E5F8A9B0123456789AB"), None);
        assert_eq!(udid_in(" \n\n"), None);
    }

    #[test]
    fn simulators_are_read_by_udid_with_their_state() {
        let states = states_in(LISTED).expect("reads");
        assert_eq!(states.len(), 2);
        assert!(up(states.get("AAAA-1")));
        assert!(!up(states.get("BBBB-2")));
        assert!(!up(states.get("CCCC-3")));
        assert!(states_in("not json").is_err());
        assert_eq!(states_in("{}").expect("reads").len(), 0);
    }
}
