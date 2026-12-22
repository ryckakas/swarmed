//! A task's iOS Simulator against what else drives it, with the stand-in `xcrun simctl`
//! (`fixtures/fake_xcrun.py`): one still shutting down is booted once it has, one stopped while
//! it boots has its boot ended at once, one something else booted or is booting is found
//! booted and never shut down, one whose runtime was removed is made again, and a Mac without
//! Xcode is told so in words.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;
use swarmed_core::{Core, DevicePlatform, Error, NewTaskOptions, Settings, hooks};

use crate::common::{self, core_with_project, fixture};

const IPHONE: &str = "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro";
const IOS_27: &str = "com.apple.CoreSimulator.SimRuntime.iOS-27-0";
const IOS: DevicePlatform = DevicePlatform::Ios;

/// What a start and the settings say where `xcrun` finds no `simctl`.
#[cfg(target_os = "macos")]
const NO_XCODE: &str = "Xcode was not found: the iOS Simulator comes with it (if Xcode is \
                        installed, choose it with `sudo xcode-select -s /Applications/Xcode.app`)";
#[cfg(not(target_os = "macos"))]
const NO_XCODE: &str = "the iOS Simulator runs only on a Mac";

/// The stand-in `xcrun` and `open` beside the fixture's data, where they keep what they write.
fn tools(fx: &common::Fixture) -> PathBuf {
    let root = fx.paths.data_dir.parent().expect("has a parent");
    let tools = root.join("tools");
    std::fs::create_dir_all(&tools).expect("test setup");
    let xcrun = include_str!("../fixtures/fake_xcrun.py");
    common::executable(&tools.join("xcrun"), xcrun);
    let open = include_str!("../fixtures/fake_open.py");
    common::executable(&tools.join("open"), open);
    tools
}

/// A core whose tools are the stand-ins, with an iPhone picked, and no Android SDK to ask.
async fn core_on(fx: &common::Fixture, tools: &Path) -> Core {
    let mut core = core_with_project(fx).await;
    core.set_tool_dirs(vec![tools.to_path_buf()]);
    let no_sdk = fx.paths.data_dir.join("no-sdk");
    let settings = Settings {
        ios_device_type: IPHONE.to_string(),
        android_sdk: no_sdk.to_string_lossy().into_owned(),
        ..Settings::default()
    };
    core.set_settings(&settings).expect("test setup");
    core
}

async fn task_called(core: &Core, name: &str) -> i64 {
    core.task_new("demo", name, NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup")
        .id
}

/// Opens the task's simulator: its UDID.
async fn opened(core: &Core, task: i64) -> String {
    let state = core.device_open(task, IOS).await.expect("opens");
    assert!(state.running && state.ready, "{state:?}");
    state.id.expect("a UDID")
}

fn simctl_output(tools: &Path, args: &[&str]) -> std::process::Output {
    let mut command = std::process::Command::new(tools.join("xcrun"));
    command.arg("simctl").args(args);
    command.output().expect("runs")
}

/// Runs the stand-in `simctl` as another tool would: what it printed, or what it said.
fn simctl(tools: &Path, args: &[&str]) -> Result<String, String> {
    let output = simctl_output(tools, args);
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

/// The simulator `udid` as the stand-in lists it, once what lasts a while has had its time.
fn listed(tools: &Path, udid: &str) -> Option<Value> {
    let printed = simctl(tools, &["list", "-j", "devices"]).expect("lists");
    let listed: Value = serde_json::from_str(&printed).expect("JSON");
    let devices = listed["devices"].as_object()?.values();
    let mut all = devices.filter_map(Value::as_array).flatten();
    all.find(|one| one["udid"] == udid).cloned()
}

fn state_of(tools: &Path, udid: &str) -> Option<String> {
    listed(tools, udid)?["state"].as_str().map(String::from)
}

/// Waits, for a few seconds at most, until the stand-in lists the simulator `udid` as `state`.
async fn listed_as(tools: &Path, udid: &str, state: &str) {
    let until = Instant::now() + Duration::from_secs(5);
    while state_of(tools, udid).as_deref() != Some(state) && Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(state_of(tools, udid).as_deref(), Some(state));
}

/// What the stand-in `simctl` was asked, `simctl` left out, one list of words a call.
fn calls(tools: &Path) -> Vec<Vec<String>> {
    let text = std::fs::read_to_string(tools.join("xcrun-calls")).unwrap_or_default();
    let words = |line: &str| -> Vec<String> { serde_json::from_str(line).expect("JSON") };
    let all = text.lines().map(words);
    all.map(|call| call.into_iter().skip(1).collect()).collect()
}

fn asked(tools: &Path, command: &str) -> usize {
    let calls = calls(tools);
    calls.iter().filter(|call| call[0] == command).count()
}

/// What names the task's simulator while it runs.
fn record(fx: &common::Fixture, task: i64) -> PathBuf {
    let records = fx.paths.data_dir.join("run/devices");
    records.join(format!("{task}-ios"))
}

/// The UDID the task's record names, once it names one, a few seconds at most: while the
/// simulator is being made, it says `making` alone.
async fn recorded(path: &Path) -> String {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let udid = udid_in(path);
        if udid.is_some() || Instant::now() >= until {
            return udid.expect("a UDID written down");
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// The UDID the record at `path` names, if it names one yet.
fn udid_in(path: &Path) -> Option<String> {
    let written = std::fs::read_to_string(path).ok()?;
    let first = written.lines().next()?.trim();
    (!first.is_empty() && first != "making").then(|| first.to_string())
}

/// Waits, a few seconds at most, until the stand-in has been asked `command` `times` times.
async fn asked_times(tools: &Path, command: &str, times: usize) {
    let until = Instant::now() + Duration::from_secs(5);
    while asked(tools, command) < times && Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(asked(tools, command), times, "{command}");
}

/// Whether, within a few seconds, no stand-in `bootstatus` of the fixture still runs.
async fn no_boot_waits(tools: &Path) -> bool {
    let ours = tools.join("xcrun").to_string_lossy().into_owned();
    for _ in 0..50 {
        let listed = std::process::Command::new("ps")
            .args(["-ax", "-o", "stat=,command="])
            .output()
            .expect("ps runs");
        let text = String::from_utf8_lossy(&listed.stdout).into_owned();
        let runs = |line: &&str| !line.trim_start().starts_with('Z');
        let waiting = text
            .lines()
            .filter(runs)
            .any(|line| line.contains(&ours) && line.contains("bootstatus"));
        if !waiting {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

/// Has the stand-in's `runtime` removed: gone from the runtimes, and its simulators listed as
/// `simctl` lists them then, unavailable.
fn runtime_removed(tools: &Path, runtime: &str) {
    let path = tools.join("simctl.json");
    let text = std::fs::read_to_string(&path).expect("written");
    let mut state: Value = serde_json::from_str(&text).expect("JSON");
    let runtimes = state["runtimes"].as_array_mut().expect("a list");
    runtimes.retain(|one| one["identifier"] != runtime);
    let why = "runtime profile not found using \"System\" match policy";
    let devices = state["devices"][runtime].as_array_mut().expect("a list");
    for device in devices {
        device["isAvailable"] = false.into();
        device["availabilityError"] = why.into();
    }
    std::fs::write(&path, state.to_string()).expect("test setup");
}

fn reason_of(error: Error) -> String {
    match error {
        Error::Device { reason, .. } => reason,
        other => panic!("not a device's error: {other}"),
    }
}

#[tokio::test]
async fn a_simulator_still_shutting_down_is_booted_again_once_it_has() {
    let fx = fixture();
    let tools = tools(&fx);
    let core = core_on(&fx, &tools).await;
    let task = task_called(&core, "one").await;
    let udid = opened(&core, task).await;
    // `simctl shutdown` answers while the simulator still shuts down, refusing a boot (405).
    std::fs::write(tools.join("slow-shutdown"), "1").expect("test setup");
    core.device_stop(task, IOS).await.expect("stops");
    assert_eq!(state_of(&tools, &udid).as_deref(), Some("Shutting Down"));

    assert_eq!(opened(&core, task).await, udid);
    assert_eq!(state_of(&tools, &udid).as_deref(), Some("Booted"));
    assert_eq!(asked(&tools, "bootstatus"), 2, "booted once it shut down");
}

#[tokio::test]
async fn a_simulator_stopped_while_it_boots_has_its_boot_ended_at_once() {
    let fx = fixture();
    let tools = tools(&fx);
    let core = core_on(&fx, &tools).await;
    let task = task_called(&core, "one").await;
    // It boots for longer than the test waits, and `bootstatus -b` waits for it as long, even
    // once it is shut down under it.
    std::fs::write(tools.join("boot-takes"), "30").expect("test setup");
    let written = record(&fx, task);
    let stopping = async {
        let udid = recorded(&written).await;
        listed_as(&tools, &udid, "Booting").await;
        core.device_stop(task, IOS).await
    };

    let began = Instant::now();
    let both = async { tokio::join!(core.device_open(task, IOS), stopping) };
    let ended = tokio::time::timeout(Duration::from_secs(20), both).await;
    let (opened_meanwhile, stopped) = ended.expect("the start ends long before the boot would");
    stopped.expect("stops");
    let refused = opened_meanwhile.expect_err("refused");
    assert_eq!(reason_of(refused), "it was stopped while it started");
    assert!(
        began.elapsed() < Duration::from_secs(10),
        "{:?}",
        began.elapsed()
    );
    let udid = core.device_state(task, IOS).expect("reads").id;
    let state = state_of(&tools, &udid.expect("a UDID"));
    assert_eq!(state.as_deref(), Some("Shutdown"));
    assert!(!written.exists());
    assert!(no_boot_waits(&tools).await, "its `bootstatus` was ended");

    // What the start held, it let go of: the next boots.
    std::fs::remove_file(tools.join("boot-takes")).expect("test setup");
    opened(&core, task).await;
}

#[tokio::test]
async fn a_boot_refused_because_something_else_booted_it_meanwhile_finds_it_booted() {
    let fx = fixture();
    let tools = tools(&fx);
    let core = core_on(&fx, &tools).await;
    let task = task_called(&core, "one").await;
    let udid = opened(&core, task).await;
    core.device_stop(task, IOS).await.expect("stops");
    // `bootstatus -b` found it shut down, and asks for the boot only after a while, when an
    // agent's `xcodebuild` has booted it: refused, 149, "current state: Booted".
    std::fs::write(tools.join("slow-boot"), "1.5").expect("test setup");
    let elsewhere = async {
        asked_times(&tools, "bootstatus", 2).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        simctl(&tools, &["boot", &udid]).expect("boots at once");
    };

    let (state, ()) = tokio::join!(core.device_open(task, IOS), elsewhere);
    let state = state.expect("opens");
    assert!(state.running && state.ready, "{state:?}");
    assert_eq!(state_of(&tools, &udid).as_deref(), Some("Booted"));
    assert_eq!(asked(&tools, "shutdown"), 1, "never shut down for it");
    core.device_stop(task, IOS).await.expect("stops");
}

#[tokio::test]
async fn a_simulator_another_tool_is_booting_is_found_booted_and_left_to_it() {
    let fx = fixture();
    let tools = tools(&fx);
    let core = core_on(&fx, &tools).await;
    let task = task_called(&core, "one").await;
    let udid = opened(&core, task).await;
    core.device_stop(task, IOS).await.expect("stops");
    std::fs::write(tools.join("boot-takes"), "1.5").expect("test setup");
    let mut agents = std::process::Command::new(tools.join("xcrun"))
        .args(["simctl", "bootstatus", &udid, "-b"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("runs");
    listed_as(&tools, &udid, "Booting").await;

    assert_eq!(opened(&core, task).await, udid);
    assert_eq!(state_of(&tools, &udid).as_deref(), Some("Booted"));
    assert!(agents.wait().expect("ends").success());
    // Not this Swarmed's to stop as it quits: it did not boot it.
    core.devices_stop_started().await;
    assert_eq!(state_of(&tools, &udid).as_deref(), Some("Booted"));
    core.device_stop(task, IOS).await.expect("stops");
}

#[tokio::test]
async fn a_simulator_whose_runtime_was_removed_is_made_again_and_the_old_one_deleted() {
    let fx = fixture();
    let tools = tools(&fx);
    let core = core_on(&fx, &tools).await;
    let task = task_called(&core, "one").await;
    let pinned = Settings {
        ios_runtime: IOS_27.to_string(),
        ..core.settings().expect("reads")
    };
    core.set_settings(&pinned).expect("saves");
    let first = opened(&core, task).await;
    core.device_stop(task, IOS).await.expect("stops");
    runtime_removed(&tools, IOS_27);
    assert_eq!(
        listed(&tools, &first).expect("listed")["isAvailable"],
        false
    );

    // Where none can take its place, the refusal says why of both, and it is kept.
    let refused = core.device_open(task, IOS).await.expect_err("refused");
    let reason = reason_of(refused);
    let gone = format!("its simulator {first} can no longer run (runtime profile not found");
    assert!(reason.starts_with(&gone), "{reason}");
    assert!(
        reason.contains(", and another could not be made: "),
        "{reason}"
    );
    assert!(reason.contains("Invalid runtime"), "{reason}");
    assert!(listed(&tools, &first).is_some());
    let state = core.device_state(task, IOS).expect("reads");
    assert_eq!(state.id.as_deref(), Some(first.as_str()));
    assert!(!state.running, "{state:?}");

    let newest = Settings {
        ios_runtime: String::new(),
        ..core.settings().expect("reads")
    };
    core.set_settings(&newest).expect("saves");
    let second = opened(&core, task).await;
    assert_ne!(second, first);
    assert_eq!(
        asked(&tools, "create"),
        3,
        "the first, the one refused, this one"
    );
    assert_eq!(
        listed(&tools, &first),
        None,
        "deleted once another is the task's"
    );
    assert_eq!(state_of(&tools, &second).as_deref(), Some("Booted"));
    core.device_stop(task, IOS).await.expect("stops");
}

#[tokio::test]
async fn without_xcode_the_settings_and_a_start_say_so_in_words() {
    let fx = fixture();
    let tools = tools(&fx);
    let core = core_on(&fx, &tools).await;
    let task = task_called(&core, "one").await;
    // `xcrun` is there, as on every Mac, and finds no `simctl` (exit 72).
    std::fs::write(tools.join("no-simctl"), "").expect("test setup");

    let choices = core.device_choices().await.expect("reads");
    assert_eq!(choices.ios, None);
    assert_eq!(choices.ios_missing.as_deref(), Some(NO_XCODE));
    let refused = core.device_open(task, IOS).await.expect_err("refused");
    assert_eq!(reason_of(refused), NO_XCODE);
}
