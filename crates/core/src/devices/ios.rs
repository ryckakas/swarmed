//! A task's iOS Simulator, through `xcrun simctl`, and its window, through `open`.
//!
//! What `simctl` lists is read as JSON (`simctl list -j`): `devicetypes` and `runtimes` are
//! lists with an `identifier` and a `name` each, `devices` lists the simulators by runtime,
//! each with its `udid`, its `state` (`Shutdown`, `Booting`, `Booted`, `Shutting Down`) and
//! whether it `isAvailable`, with why not (`availabilityError`). Anything else in it is read
//! past. `simctl list` takes one section, or none for all of them: a word after the section is
//! a search term (`simctl list -j devicetypes runtimes` lists the device types named like
//! "runtimes", none), so the choices are read from one `simctl list -j`.
//!
//! - **A boot races whatever else drives the simulator**: an agent's `xcodebuild`, the user in
//!   Xcode, a stop. `simctl` refuses what the state does not allow (exit 149, "Unable to boot
//!   device in current state: ..."), and `shutdown` answers while the simulator is still
//!   `Shutting Down`. So one still shutting down is waited for, a few seconds at most, before
//!   it is booted again. A boot refused because something else booted the simulator at the
//!   same moment, or is booting it, finds it booted once it is, as Bazel's `rules_apple` does,
//!   and never shuts it down. And `bootstatus -b`, which asks for the boot at once and then
//!   waits, is ended as soon as the task's record no longer names the simulator (stopped, by
//!   this Swarmed or another), instead of holding the start for as long as a boot may take.
//! - **A simulator whose runtime was removed** stays listed, unavailable, and never boots. The
//!   task's is then made again, as one deleted by hand is, and the one that cannot run is
//!   deleted once another is made: Swarmed would never find it again. Where none can be made,
//!   the start is refused saying why of both.
//! - **No Xcode**: `xcrun` is on every Mac, and says it finds no `simctl` (exit 72) where only
//!   the command line tools are, or Xcode is not the one chosen (`xcode-select`). That is said
//!   as [`missing`] says it, in Settings and wherever a start is refused, never as `xcrun`'s
//!   own error.
//!
//! A start for an agent opens the window too, behind what the user is doing (`open -g`): the
//! simulator boots without one (`bootstatus -b`), and agents and the user are told it runs in
//! a window the user sees.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Deserialize;
use tokio::process::Command;

use super::records::{self, Running, Stage};
use super::run::run_within;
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

/// How long a simulator still shutting down is waited for before it is booted again, and one
/// still booting before it is shut down where `simctl` would not while it boots.
const SETTLE_LIMIT: Duration = Duration::from_secs(20);

/// How often a simulator's state, or its task's record, is looked at while it is waited for.
const LOOK_EVERY: Duration = Duration::from_millis(250);

const BOOTED: &str = "Booted";
const BOOTING: &str = "Booting";
const SHUTTING_DOWN: &str = "Shutting Down";

/// Why there is no iOS Simulator here: no `xcrun`, or one that finds no `simctl`.
pub(super) fn missing() -> &'static str {
    if cfg!(target_os = "macos") {
        "Xcode was not found: the iOS Simulator comes with it (if Xcode is installed, choose it \
         with `sudo xcode-select -s /Applications/Xcode.app`)"
    } else {
        "the iOS Simulator runs only on a Mac"
    }
}

/// Whether `xcrun` itself failed, finding no `simctl` to run (`xcrun: error: unable to find
/// utility "simctl", not a developer tool or in PATH`, exit 72), as `run_within` says it.
fn no_simctl(reason: &str) -> bool {
    reason.contains("xcrun: error:")
        || reason.ends_with("(exit status: 72)")
        || reason == "exit status: 72"
}

/// `simctl`, run through the `xcrun` found.
#[derive(Debug)]
pub(super) struct Simctl {
    xcrun: PathBuf,
}

/// How a boot of a simulator ended.
#[derive(Debug, PartialEq, Eq)]
enum Boot {
    /// It booted.
    Done,
    /// It was refused, because something else booted the simulator, which now runs.
    Elsewhere,
    /// The task's record stopped naming it first: it was stopped.
    Stopped,
    /// It would not boot, for the reason said.
    Failed(String),
}

impl Simctl {
    /// The `xcrun` among `tool_dirs`, if there is one.
    pub(super) fn find(tool_dirs: &[PathBuf]) -> Option<Self> {
        find_program("xcrun", tool_dirs).map(|xcrun| Self { xcrun })
    }

    /// Every simulator by its UDID, with its state.
    pub(super) async fn devices(&self) -> std::result::Result<HashMap<String, String>, String> {
        let simulators = self.simulators().await?;
        let states = simulators.into_iter().map(|(udid, one)| (udid, one.state));
        Ok(states.collect())
    }

    /// Every simulator by its UDID.
    async fn simulators(&self) -> std::result::Result<HashMap<String, Simulator>, String> {
        let listed = self.run(&["list", "-j", "devices"], COMMAND_LIMIT).await?;
        simulators_in(&listed)
    }

    /// The state of the simulator `udid` once it is no longer `passing` (`Booting`, or
    /// `Shutting Down`), looked at every [`LOOK_EVERY`] for `limit` at most: as it is then,
    /// `None` where it is not listed.
    async fn settled(
        &self,
        udid: &str,
        passing: &str,
        limit: Duration,
    ) -> std::result::Result<Option<String>, String> {
        let until = Instant::now() + limit;
        let mut state = self.state_of(udid).await?;
        while state.as_deref() == Some(passing) && Instant::now() < until {
            tokio::time::sleep(LOOK_EVERY).await;
            state = self.state_of(udid).await?;
        }
        Ok(state)
    }

    /// The state of the simulator `udid`, `None` where it is not listed.
    async fn state_of(&self, udid: &str) -> std::result::Result<Option<String>, String> {
        let mut simulators = self.simulators().await?;
        Ok(simulators.remove(udid).map(|one| one.state))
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

    /// Boots the simulator, and waits until it has, for `limit` at most. A boot refused because
    /// something else booted it at the same moment, or is booting it, finds it booted once it
    /// is.
    async fn boot(&self, udid: &str, limit: Duration) -> Boot {
        let began = Instant::now();
        let Err(reason) = self.run(&["bootstatus", udid, "-b"], limit).await else {
            return Boot::Done;
        };
        let left = limit.saturating_sub(began.elapsed());
        match self.settled(udid, BOOTING, left).await {
            Ok(Some(state)) if state == BOOTED => Boot::Elsewhere,
            _ => Boot::Failed(reason),
        }
    }

    async fn shutdown(&self, udid: &str) -> std::result::Result<(), String> {
        self.run(&["shutdown", udid], COMMAND_LIMIT).await.map(drop)
    }

    /// Shuts the simulator down; one still booting, where `simctl` will not shut that down,
    /// once it has booted, a few seconds at most.
    async fn stop(&self, udid: &str) -> std::result::Result<(), String> {
        let Err(reason) = self.shutdown(udid).await else {
            return Ok(());
        };
        match self.settled(udid, BOOTING, SETTLE_LIMIT).await {
            Ok(Some(state)) if state == BOOTED => self.shutdown(udid).await,
            _ => Err(reason),
        }
    }

    async fn delete(&self, udid: &str) -> std::result::Result<(), String> {
        self.run(&["delete", udid], COMMAND_LIMIT).await.map(drop)
    }

    /// Runs `simctl` with `args`, for at most `limit`: what it printed, or why not. Where
    /// `xcrun` finds no `simctl`, why is [`missing`].
    async fn run(&self, args: &[&str], limit: Duration) -> std::result::Result<String, String> {
        let what = args.first().copied().unwrap_or_default();
        let mut command = Command::new(&self.xcrun);
        command.arg("simctl").args(args);
        let printed = run_within(command, limit).await;
        let Err(reason) = printed else {
            return printed;
        };
        Err(if no_simctl(&reason) {
            missing().to_string()
        } else {
            format!("`simctl {what}` failed: {reason}")
        })
    }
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
    state.is_some_and(|state| state == BOOTED || state == BOOTING)
}

/// Whether a simulator in `state` has booted.
pub(super) fn booted(state: Option<&String>) -> bool {
    state.is_some_and(|state| state == BOOTED)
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
    if run_within(hub, OPEN_LIMIT).await.is_ok() {
        return Ok(());
    }
    let mut simulator = Command::new(&open);
    simulator
        .args(behind)
        .args(["-a", "Simulator", "--args", "-CurrentDeviceUDID", udid]);
    let opened = run_within(simulator, OPEN_LIMIT).await;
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
#[serde(rename_all = "camelCase")]
struct Simulator {
    udid: String,
    state: String,
    /// Whether it can run: one whose runtime was removed cannot, and is listed all the same.
    #[serde(default = "yes")]
    is_available: bool,
    /// Why not, in `simctl`'s words.
    #[serde(default)]
    availability_error: String,
}

impl Simulator {
    /// Why it can no longer run, in `simctl`'s words where it has some.
    fn cannot_run(&self) -> String {
        let why = match self.availability_error.trim() {
            "" => "its runtime is not installed",
            why => why,
        };
        format!("its simulator {} can no longer run ({why})", self.udid)
    }
}

fn listed(json: &str) -> std::result::Result<Listed, String> {
    serde_json::from_str(json)
        .map_err(|error| format!("simctl said what was not understood: {error}"))
}

/// Every simulator `simctl list -j devices` lists, by UDID.
fn simulators_in(json: &str) -> std::result::Result<HashMap<String, Simulator>, String> {
    let devices = listed(json)?.devices.into_values().flatten();
    Ok(devices
        .map(|device| (device.udid.clone(), device))
        .collect())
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
    /// Starts the task's simulator, making it first if it has none or the one it had is gone
    /// or can no longer run, and opens its window: brought forward if `raise`, else behind what
    /// the user is doing.
    pub(super) async fn simulator_up(&self, task: &Task, raise: bool) -> Result<()> {
        let refuse = |reason: String| refused(task, DevicePlatform::Ios, reason);
        let settings = self.settings()?;
        if settings.ios_device_type.is_empty() {
            return Err(refuse(NOT_PICKED.to_string()));
        }
        let simctl = Simctl::find(&self.tool_dirs).ok_or_else(|| refuse(missing().to_string()))?;
        let (udid, mut state) = self.simulator_kept(task, &settings, &simctl).await?;
        if state == SHUTTING_DOWN {
            // Refused while it shuts down (405), it is booted once it has.
            let settled = simctl.settled(&udid, SHUTTING_DOWN, SETTLE_LIMIT).await;
            state = settled.map_err(refuse)?.unwrap_or_default();
        }
        let record = records::record(&self.paths.data_dir, task.id, DevicePlatform::Ios);
        if state == BOOTED {
            self.simulator_found_booted(task, &udid, &record);
        } else {
            self.simulator_boot(task, &simctl, &udid, &record).await?;
        }
        open_window(&self.tool_dirs, &udid, raise)
            .await
            .map_err(refuse)
    }

    /// The task's simulator and its state: the one it has, while that is listed and can run,
    /// else one made for it.
    async fn simulator_kept(
        &self,
        task: &Task,
        settings: &Settings,
        simctl: &Simctl,
    ) -> Result<(String, String)> {
        let listed = simctl.simulators().await;
        let mut simulators = listed.map_err(|reason| refused(task, DevicePlatform::Ios, reason))?;
        let kept = records::read_id(&records::udid_file(&self.paths, task.id));
        match kept.and_then(|udid| simulators.remove(&udid)) {
            Some(one) if one.is_available => Ok((one.udid, one.state)),
            unusable => {
                let udid = self
                    .simulator_made(task, settings, simctl, unusable)
                    .await?;
                // As `simctl create` makes it.
                Ok((udid, "Shutdown".to_string()))
            }
        }
    }

    /// Makes the task's simulator, of the device type and runtime the settings pick, and
    /// restarts its sessions, which name the one it had, if any. The one it had that can no
    /// longer run, `unusable`, is deleted once the new one is made, and named in the refusal if
    /// none can be. Says its UDID.
    async fn simulator_made(
        &self,
        task: &Task,
        settings: &Settings,
        simctl: &Simctl,
        unusable: Option<Simulator>,
    ) -> Result<String> {
        let name = self.device_name(task);
        let runtime = Some(settings.ios_runtime.as_str()).filter(|r| !r.is_empty());
        let made = simctl
            .create(&name, &settings.ios_device_type, runtime)
            .await;
        let udid = made.map_err(|reason| {
            let reason = match &unusable {
                Some(one) => format!(
                    "{}, and another could not be made: {reason}",
                    one.cannot_run()
                ),
                None => reason,
            };
            refused(task, DevicePlatform::Ios, reason)
        })?;
        records::write_id(&records::udid_file(&self.paths, task.id), &udid)?;
        if let Some(one) = unusable {
            // Nothing names it once another is the task's: what it holds would stay for good.
            simctl.delete(&one.udid).await.ok();
        }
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
    /// booted (its record forgotten, by this Swarmed or another) has its boot ended at once,
    /// and is shut down again in case it booted all the same, and the start refused: none runs
    /// that nothing is written of. One something else booted meanwhile is found booted, and not
    /// counted as this process's to stop as it quits.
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
        let booted = tokio::select! {
            booted = simctl.boot(udid, BOOT_LIMIT) => booted,
            () = self.simulator_forgotten(task.id, udid) => Boot::Stopped,
        };
        let still = records::running(&self.paths.data_dir, task.id, platform);
        let forgotten = still.is_none_or(|one| one.id != udid);
        let booted = match booted {
            Boot::Done | Boot::Elsewhere if forgotten => Boot::Stopped,
            booted => booted,
        };
        if let Boot::Failed(reason) = &booted {
            // One given up on may boot all the same: none runs that nobody knows of.
            simctl.stop(udid).await.ok();
            records::forget_simulator(record, udid);
            self.devices_changed();
            let reason = format!("it would not boot: {reason}");
            return Err(refused(task, platform, reason));
        }
        if booted == Boot::Stopped {
            simctl.stop(udid).await.ok();
            let reason = "it was stopped while it started".to_string();
            return Err(refused(task, platform, reason));
        }
        records::mark_ready(record, udid);
        if booted == Boot::Done {
            self.devices
                .started(&self.paths.data_dir, task.id, platform, None);
        }
        self.devices_changed();
        Ok(())
    }

    /// Waits until the task's record no longer names the simulator `udid`: it was stopped, by
    /// this Swarmed or another.
    async fn simulator_forgotten(&self, task: i64, udid: &str) {
        let named = || {
            let running = records::running(&self.paths.data_dir, task, DevicePlatform::Ios);
            running.is_some_and(|one| one.id == udid)
        };
        while named() {
            tokio::time::sleep(LOOK_EVERY).await;
        }
    }

    /// Shuts the simulator down. Says why not if it would not; one that was not running is
    /// stopped as well as any.
    pub(super) async fn simulator_stop(&self, one: &Running) -> Option<String> {
        let record = records::record(&self.paths.data_dir, one.task, DevicePlatform::Ios);
        if let Some(simctl) = Simctl::find(&self.tool_dirs)
            && let Err(reason) = simctl.stop(&one.id).await
            && up(simctl.devices().await.unwrap_or_default().get(&one.id))
        {
            return Some(format!(
                "its simulator would not shut down, and is left running: {reason}"
            ));
        }
        records::forget_simulator(&record, &one.id);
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
        "com.apple.CoreSimulator.SimRuntime.iOS-26-2": [],
        "com.apple.CoreSimulator.SimRuntime.iOS-25-0": [
          { "udid": "DDDD-4", "state": "Shutdown", "isAvailable": false, "availabilityError": "runtime profile not found" }
        ]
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
    fn simulators_are_read_by_udid_with_their_state_and_whether_they_can_run() {
        let simulators = simulators_in(LISTED).expect("reads");
        assert_eq!(simulators.len(), 3);
        let state = |udid: &str| simulators.get(udid).map(|one| one.state.clone());
        assert!(up(state("AAAA-1").as_ref()));
        assert!(booted(state("AAAA-1").as_ref()));
        assert!(!up(state("BBBB-2").as_ref()));
        assert!(!booted(state("BBBB-2").as_ref()));
        assert!(!up(state("CCCC-3").as_ref()));
        assert!(!booted(state("CCCC-3").as_ref()));
        let booting = Some("Booting".to_string());
        assert!(up(booting.as_ref()) && !booted(booting.as_ref()));
        assert!(simulators["BBBB-2"].is_available, "unless it says not");
        let gone = &simulators["DDDD-4"];
        assert!(!gone.is_available);
        assert_eq!(
            gone.cannot_run(),
            "its simulator DDDD-4 can no longer run (runtime profile not found)"
        );
        let unsaid = Simulator {
            availability_error: String::new(),
            ..serde_json::from_str(r#"{"udid": "E", "state": "Shutdown"}"#).expect("reads")
        };
        assert_eq!(
            unsaid.cannot_run(),
            "its simulator E can no longer run (its runtime is not installed)"
        );
        assert!(simulators_in("not json").is_err());
        assert_eq!(simulators_in("{}").expect("reads").len(), 0);
    }

    #[test]
    fn xcrun_finding_no_simctl_is_told_apart_from_simctl_failing() {
        let unfound = "xcrun: error: unable to find utility \"simctl\", not a developer tool or \
                       in PATH (exit status: 72)";
        assert!(no_simctl(unfound));
        assert!(no_simctl("exit status: 72"));
        assert!(no_simctl("something (exit status: 72)"));
        let refused = "Unable to boot device in current state: Booted (exit status: 149)";
        assert!(!no_simctl(refused));
        assert!(!no_simctl("exit status: 172"));
    }
}
