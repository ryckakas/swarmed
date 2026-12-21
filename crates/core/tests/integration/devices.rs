//! A task's own iOS Simulator and Android emulator, against stand-ins for `xcrun simctl`, `open`,
//! the emulator and `adb` (`fixtures/fake_*.py`): made on first use, started, found again by
//! the next Swarmed, never shared between tasks, refused past the settings' count, and stopped
//! with their task, on quitting and when unused.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use swarmed_core::{
    CHATS, Core, DeviceMark, DevicePlatform, Error, NewTaskOptions, RemoveOptions, Settings, hooks,
};

use crate::common::{self, core_with_project, fixture};

const IPHONE: &str = "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro";
const PICKED_AVD: &str = "Pixel_9";
const IOS: DevicePlatform = DevicePlatform::Ios;
const ANDROID: DevicePlatform = DevicePlatform::Android;

/// Where the stand-ins are, beside the fixture's data.
struct Kit {
    /// `xcrun` and `open`, and what they keep and write.
    tools: PathBuf,
    /// The Android SDK, with the emulator and `adb`.
    sdk: PathBuf,
    /// The user's own AVDs, `Pixel_9` among them.
    avds: PathBuf,
}

/// Ends every stand-in emulator of the fixture still running when dropped, by what each writes
/// down while it runs (`fake-state/emulator-<port>`): one is in a process group of its own, and
/// a test that fails before it stops it must leave none running. (Each also ends by itself once
/// its SDK's folder is gone.)
struct EndsEmulators(PathBuf);

impl Drop for EndsEmulators {
    fn drop(&mut self) {
        let Ok(states) = std::fs::read_dir(&self.0) else {
            return;
        };
        let pid = |entry: std::fs::DirEntry| -> Option<u32> {
            let name = entry.file_name();
            name.to_string_lossy().strip_prefix("emulator-")?;
            let written = std::fs::read_to_string(entry.path()).ok()?;
            let said: serde_json::Value = serde_json::from_str(&written).ok()?;
            u32::try_from(said["pid"].as_u64()?).ok()
        };
        for leader in states.flatten().filter_map(pid) {
            let killed = std::process::Command::new("kill")
                .args(["-KILL", "--", &format!("-{leader}")])
                .stderr(std::process::Stdio::null())
                .status();
            killed.ok();
        }
    }
}

fn kit(fx: &common::Fixture) -> Kit {
    let root = fx.paths.data_dir.parent().expect("has a parent");
    let tools = root.join("tools");
    let sdk = root.join("sdk");
    let avds = root.join("avd");
    for folder in [
        &tools,
        &sdk.join("emulator"),
        &sdk.join("platform-tools"),
        &avds.join("Pixel_9.avd"),
    ] {
        std::fs::create_dir_all(folder).expect("test setup");
    }
    common::executable(
        &tools.join("xcrun"),
        include_str!("../fixtures/fake_xcrun.py"),
    );
    common::executable(
        &tools.join("open"),
        include_str!("../fixtures/fake_open.py"),
    );
    let emulator = include_str!("../fixtures/fake_emulator.py");
    common::executable(&sdk.join("emulator/emulator"), emulator);
    let adb = include_str!("../fixtures/fake_adb.py");
    common::executable(&sdk.join("platform-tools/adb"), adb);
    let folder = avds.join("Pixel_9.avd");
    let ini = format!(
        "avd.ini.encoding=UTF-8\npath={}\npath.rel=avd/Pixel_9.avd\ntarget=android-36\n",
        folder.display()
    );
    std::fs::write(avds.join("Pixel_9.ini"), ini).expect("test setup");
    let config = "AvdId=Pixel_9\navd.ini.displayname=Pixel 9\nhw.ramSize=4096\n\
                  image.sysdir.1=system-images/android-36/google_apis/arm64-v8a/\n";
    std::fs::write(folder.join("config.ini"), config).expect("test setup");
    Kit { tools, sdk, avds }
}

/// A core whose tools are the stand-ins, with both platforms picked.
async fn core_on(fx: &common::Fixture, kit: &Kit) -> Core {
    let mut core = core_with_project(fx).await;
    point_at(&mut core, kit);
    let settings = Settings {
        ios_device_type: IPHONE.to_string(),
        android_avd: PICKED_AVD.to_string(),
        android_sdk: kit.sdk.to_string_lossy().into_owned(),
        ..Settings::default()
    };
    core.set_settings(&settings).expect("test setup");
    core
}

fn point_at(core: &mut Core, kit: &Kit) {
    core.set_tool_dirs(vec![kit.tools.clone()]);
    core.set_android_avd_home(kit.avds.clone());
}

/// Another Swarmed on the same data, with the same stand-ins.
fn another_core(fx: &common::Fixture, kit: &Kit) -> Core {
    let mut core = Core::with_backend(
        fx.paths.clone(),
        std::sync::Arc::new(swarmed_core::agent::FakeBackend::default()),
    )
    .expect("opens");
    point_at(&mut core, kit);
    core
}

async fn task_called(core: &Core, name: &str) -> i64 {
    core.task_new("demo", name, NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup")
        .id
}

fn ends_emulators(kit: &Kit) -> EndsEmulators {
    EndsEmulators(kit.sdk.join("fake-state"))
}

/// What a stand-in wrote down, one JSON value a line.
fn lines_of(path: &Path) -> Vec<serde_json::Value> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let line = |line: &str| serde_json::from_str(line).expect("JSON");
    text.lines().map(line).collect()
}

/// The state the stand-in `simctl` gives the simulator `udid`, if it has one by that UDID.
fn simulator_state(kit: &Kit, udid: &str) -> Option<String> {
    let text = std::fs::read_to_string(kit.tools.join("simctl.json")).ok()?;
    let state: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let devices = state["devices"].as_object()?.values();
    let mut all = devices.filter_map(serde_json::Value::as_array).flatten();
    let found = all.find(|device| device["udid"] == udid)?;
    found["state"].as_str().map(String::from)
}

fn simctl(kit: &Kit, args: &[&str]) {
    let status = std::process::Command::new(kit.tools.join("xcrun"))
        .arg("simctl")
        .args(args)
        .status()
        .expect("runs");
    assert!(status.success(), "simctl {args:?}");
}

/// How many simulators the stand-in was asked to make.
fn made_count(kit: &Kit) -> usize {
    let calls = lines_of(&kit.tools.join("xcrun-calls"));
    calls.iter().filter(|call| call[1] == "create").count()
}

fn record(fx: &common::Fixture, task: i64, platform: DevicePlatform) -> PathBuf {
    let name = match platform {
        DevicePlatform::Ios => format!("{task}-ios"),
        DevicePlatform::Android => format!("{task}-android.pid"),
    };
    fx.paths.data_dir.join("run/devices").join(name)
}

/// The emulator's process, as its record names it.
fn emulator_pid(fx: &common::Fixture, task: i64) -> u32 {
    let written = std::fs::read_to_string(record(fx, task, ANDROID)).expect("written down");
    let first = written.lines().next().expect("a line");
    first.parse().expect("a number")
}

fn alive(pid: u32) -> bool {
    let asked = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .expect("ps runs");
    let state = String::from_utf8_lossy(&asked.stdout);
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}

/// Waits a moment for `pid` to be gone: a process ended by another core is reaped by the test's.
async fn gone(pid: u32) -> bool {
    for _ in 0..50 {
        if !alive(pid) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

fn reason_of(error: Error) -> String {
    match error {
        Error::Device { reason, .. } => reason,
        other => panic!("not a device's error: {other}"),
    }
}

#[tokio::test]
async fn a_simulator_is_made_on_first_use_shown_and_found_again_by_the_next_swarmed() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    let before = core.device_state(task, IOS).expect("reads");
    assert!(!before.made && !before.running && before.id.is_none());

    let state = core.device_open(task, IOS).await.expect("opens");
    assert!(state.made && state.running && state.ready, "{state:?}");
    let udid = state.id.clone().expect("a UDID");
    assert_eq!(state.name.as_deref(), Some("demo/one (Swarmed)"));
    let kept = std::fs::read_to_string(fx.paths.device(task).join("ios/udid")).expect("kept");
    assert_eq!(kept.trim(), udid);
    let calls = lines_of(&kit.tools.join("xcrun-calls"));
    let create = serde_json::json!(["simctl", "create", "demo/one (Swarmed)", IPHONE]);
    assert!(calls.contains(&create), "{calls:?}");
    assert_eq!(simulator_state(&kit, &udid).as_deref(), Some("Booted"));
    let shown = serde_json::json!([format!("devices://device/open?id={udid}")]);
    assert_eq!(lines_of(&kit.tools.join("open-calls")), [shown]);
    let marks = &core.overview().expect("reads")[0].tasks[0].devices;
    let booted = DeviceMark {
        platform: IOS,
        ready: true,
    };
    assert_eq!(marks, &[booted]);

    // The next Swarmed reads it from what is written, and brings it forward without making
    // another.
    let next = another_core(&fx, &kit);
    assert_eq!(next.device_state(task, IOS).expect("reads"), state);
    let again = next.device_open(task, IOS).await.expect("opens");
    assert_eq!(again.id.as_deref(), Some(udid.as_str()));
    assert_eq!(made_count(&kit), 1);
    assert_eq!(lines_of(&kit.tools.join("open-calls")).len(), 2);

    next.device_stop(task, IOS).await.expect("stops");
    assert_eq!(simulator_state(&kit, &udid).as_deref(), Some("Shutdown"));
    let stopped = core.device_state(task, IOS).expect("reads");
    assert!(stopped.made && !stopped.running);
    assert!(!record(&fx, task, IOS).exists());
    let marks = core.overview().expect("reads")[0].tasks[0].devices.clone();
    assert_eq!(marks, Vec::<DeviceMark>::new());
}

#[tokio::test]
async fn without_device_hub_the_simulator_is_shown_in_the_simulator_app() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    std::fs::write(kit.tools.join("no-device-hub"), "").expect("test setup");

    let udid = core.device_open(task, IOS).await.expect("opens").id;
    let udid = udid.expect("a UDID");
    let calls = lines_of(&kit.tools.join("open-calls"));
    let simulator = serde_json::json!(["-a", "Simulator", "--args", "-CurrentDeviceUDID", udid]);
    assert_eq!(calls.last(), Some(&simulator), "{calls:?}");
    core.device_stop(task, IOS).await.expect("stops");
}

#[tokio::test]
async fn a_simulator_deleted_by_hand_is_made_again() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    let first = core.device_open(task, IOS).await.expect("opens").id;
    let first = first.expect("a UDID");
    core.device_stop(task, IOS).await.expect("stops");
    simctl(&kit, &["delete", &first]);

    let again = core.device_open(task, IOS).await.expect("opens");
    let second = again.id.expect("a UDID");
    assert_ne!(first, second);
    assert_eq!(made_count(&kit), 2);
    assert_eq!(
        core.device_state(task, IOS).expect("reads").id.as_deref(),
        Some(second.as_str())
    );
    core.device_stop(task, IOS).await.expect("stops");
}

#[tokio::test]
async fn an_emulator_runs_an_avd_of_the_tasks_own_on_a_port_of_its_own() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;

    let state = core.device_open(task, ANDROID).await.expect("opens");
    assert!(state.made && state.running && state.ready, "{state:?}");
    let serial = state.id.clone().expect("a serial");
    let port: u16 = serial
        .strip_prefix("emulator-")
        .and_then(|port| port.parse().ok())
        .expect("emulator-<port>");
    assert!((5554..=5682).contains(&port) && port.is_multiple_of(2));
    let own = fx.paths.device(task).join("android/avd");
    let id = format!("swarmed_{task}");
    let ini = std::fs::read_to_string(own.join(format!("{id}.ini"))).expect("made");
    let folder = own.join(format!("{id}.avd"));
    assert!(ini.contains(&format!("path={}", folder.display())), "{ini}");
    let config = std::fs::read_to_string(folder.join("config.ini")).expect("copied");
    assert!(config.contains(&format!("AvdId={id}\n")), "{config}");
    assert!(config.contains("hw.ramSize=4096"), "{config}");
    let started = lines_of(&kit.sdk.join("fake-state/started"));
    assert_eq!(started.len(), 1);
    assert_eq!(started[0]["avd"], id.as_str());
    assert_eq!(started[0]["avd_home"], own.to_string_lossy().as_ref());
    assert_eq!(
        started[0]["android_home"],
        kit.sdk.to_string_lossy().as_ref()
    );
    let booted = DeviceMark {
        platform: ANDROID,
        ready: true,
    };
    assert_eq!(
        core.overview().expect("reads")[0].tasks[0].devices,
        [booted]
    );

    let next = another_core(&fx, &kit);
    assert_eq!(next.device_state(task, ANDROID).expect("reads"), state);
    let again = next.device_open(task, ANDROID).await.expect("opens");
    assert_eq!(again.id, state.id);
    assert_eq!(lines_of(&kit.sdk.join("fake-state/started")).len(), 1);

    let process = emulator_pid(&fx, task);
    next.device_stop(task, ANDROID).await.expect("stops");
    assert!(gone(process).await);
    assert!(!record(&fx, task, ANDROID).exists());
    let adb = lines_of(&kit.sdk.join("fake-state/adb-calls"));
    assert!(
        adb.contains(&serde_json::json!(["-s", serial, "emu", "kill"])),
        "{adb:?}"
    );
    assert!(!core.device_state(task, ANDROID).expect("reads").running);
}

#[tokio::test]
async fn two_tasks_never_share_a_simulator_or_an_emulator() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let settings = Settings {
        max_devices: 4,
        ..core.settings().expect("reads")
    };
    core.set_settings(&settings).expect("saves");
    let (one, two) = (
        task_called(&core, "one").await,
        task_called(&core, "two").await,
    );

    let mut ids = Vec::new();
    for (task, platform) in [(one, IOS), (two, IOS), (one, ANDROID), (two, ANDROID)] {
        let state = core.device_open(task, platform).await.expect("opens");
        ids.push(state.id.expect("an id"));
    }
    assert_ne!(ids[0], ids[1], "two simulators");
    assert_ne!(ids[2], ids[3], "two serials");
    for (task, platform) in [(one, IOS), (two, IOS), (one, ANDROID), (two, ANDROID)] {
        core.device_stop(task, platform).await.expect("stops");
    }
}

#[tokio::test]
async fn past_the_devices_the_settings_allow_a_start_is_refused_with_why() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let settings = Settings {
        max_devices: 1,
        ..core.settings().expect("reads")
    };
    core.set_settings(&settings).expect("saves");
    let task = task_called(&core, "one").await;
    core.device_open(task, IOS).await.expect("opens");

    let refused = core
        .device_open(task, ANDROID)
        .await
        .expect_err("one at once");
    let reason = reason_of(refused);
    assert!(reason.contains("the settings allow 1 at once"), "{reason}");
    assert!(!record(&fx, task, ANDROID).exists());
    assert!(
        !kit.sdk.join("fake-state/started").exists(),
        "no emulator was started"
    );

    core.device_stop(task, IOS).await.expect("stops");
    core.device_open(task, ANDROID).await.expect("room again");
    core.device_stop(task, ANDROID).await.expect("stops");
}

#[tokio::test]
async fn a_port_something_else_took_is_moved_to_a_free_one_which_is_kept() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    // The port the task's emulator had, taken since by another program.
    let (port, taken) = (5554..=5682)
        .step_by(2)
        .find_map(|port| Some((port, std::net::TcpListener::bind(("127.0.0.1", port)).ok()?)))
        .expect("a port to take");
    let file = fx.paths.device(task).join("android/port");
    std::fs::create_dir_all(file.parent().expect("has a parent")).expect("test setup");
    std::fs::write(&file, format!("{port}\n")).expect("test setup");

    let moved = core.device_open(task, ANDROID).await.expect("opens");
    let serial = moved.id.expect("a serial");
    assert_ne!(serial, format!("emulator-{port}"));
    let kept = std::fs::read_to_string(&file).expect("kept");
    assert_eq!(format!("emulator-{}", kept.trim()), serial);
    core.device_stop(task, ANDROID).await.expect("stops");

    let again = core.device_open(task, ANDROID).await.expect("opens");
    assert_eq!(again.id, Some(serial), "a free port it has stays its own");
    core.device_stop(task, ANDROID).await.expect("stops");
    drop(taken);
}

#[tokio::test]
async fn a_device_that_would_not_start_says_why_and_leaves_nothing_running() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    std::fs::write(kit.tools.join("boot-fails"), "").expect("test setup");
    std::fs::write(kit.sdk.join("fake-emulator-fails"), "").expect("test setup");

    let ios = reason_of(core.device_open(task, IOS).await.expect_err("fails"));
    assert!(ios.contains("would not boot"), "{ios}");
    assert!(
        ios.contains("Unable to boot"),
        "the tool's own words: {ios}"
    );
    let android = reason_of(core.device_open(task, ANDROID).await.expect_err("fails"));
    assert!(android.contains("ended before it booted"), "{android}");
    assert!(
        android.contains("Not enough space"),
        "what it printed: {android}"
    );
    for platform in [IOS, ANDROID] {
        let state = core.device_state(task, platform).expect("reads");
        assert!(state.made && !state.running, "{state:?}");
        assert!(!record(&fx, task, platform).exists());
    }
    assert_eq!(core.overview().expect("reads")[0].tasks[0].devices, []);
}

#[tokio::test]
async fn putting_the_task_away_stops_its_devices_and_keeps_them() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    let udid = core.device_open(task, IOS).await.expect("opens").id;
    let udid = udid.expect("a UDID");
    core.device_open(task, ANDROID).await.expect("opens");
    let process = emulator_pid(&fx, task);

    core.task_done("demo", "one", false, &hooks::discard)
        .await
        .expect("puts away");
    assert_eq!(simulator_state(&kit, &udid).as_deref(), Some("Shutdown"));
    assert!(gone(process).await);
    assert!(core.device_state(task, IOS).expect("reads").made);
    assert!(core.device_state(task, ANDROID).expect("reads").made);
}

#[tokio::test]
async fn removing_the_task_stops_its_devices_and_deletes_them() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    let udid = core.device_open(task, IOS).await.expect("opens").id;
    let udid = udid.expect("a UDID");
    core.device_open(task, ANDROID).await.expect("opens");
    let process = emulator_pid(&fx, task);

    let options = RemoveOptions {
        force: true,
        delete_branch: false,
    };
    let notes = core
        .task_remove("demo", "one", options, &hooks::discard)
        .await
        .expect("removes");
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(simulator_state(&kit, &udid), None, "deleted");
    assert!(gone(process).await);
    assert!(!fx.paths.device(task).exists());
    assert!(!record(&fx, task, IOS).exists());
    assert!(!record(&fx, task, ANDROID).exists());
}

#[tokio::test]
async fn quitting_the_first_swarmed_stops_every_device_and_another_only_its_own() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let house = core_on(&fx, &kit).await;
    house.arrive().expect("arrives");
    let task = task_called(&house, "one").await;
    let other = another_core(&fx, &kit);
    let udid = other.device_open(task, IOS).await.expect("opens").id;
    let udid = udid.expect("a UDID");
    house.device_open(task, ANDROID).await.expect("opens");
    let process = emulator_pid(&fx, task);

    other.leave().await;
    assert_eq!(simulator_state(&kit, &udid).as_deref(), Some("Shutdown"));
    assert!(
        alive(process),
        "the house's emulator is not the other's to stop"
    );

    // The house stops every one, those it did not start too.
    other.device_open(task, IOS).await.expect("opens");
    house.leave().await;
    assert_eq!(simulator_state(&kit, &udid).as_deref(), Some("Shutdown"));
    assert!(gone(process).await);
    assert!(!record(&fx, task, IOS).exists());
    assert!(!record(&fx, task, ANDROID).exists());
}

#[tokio::test]
async fn the_house_stops_a_device_left_unused_for_the_minutes_the_settings_give() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = core_on(&fx, &kit).await;
    core.arrive().expect("arrives");
    let task = task_called(&core, "one").await;
    let udid = core.device_open(task, IOS).await.expect("opens").id;
    let udid = udid.expect("a UDID");

    core.devices_look().await.expect("looks");
    assert!(
        core.device_state(task, IOS).expect("reads").running,
        "just used"
    );

    // Nothing in the task for two hours, nor started or brought forward.
    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    let aged = "UPDATE tasks SET created_at = datetime('now', '-2 hours')";
    db.execute(aged, []).expect("ages");
    let two_hours_ago = SystemTime::now() - Duration::from_hours(2);
    let written = File::options().write(true).open(record(&fx, task, IOS));
    let written = written.expect("written down");
    written.set_modified(two_hours_ago).expect("ages");

    let never = Settings {
        device_idle_minutes: 0,
        ..core.settings().expect("reads")
    };
    core.set_settings(&never).expect("saves");
    core.devices_look().await.expect("looks");
    assert!(
        core.device_state(task, IOS).expect("reads").running,
        "0 is never"
    );

    let hour = Settings {
        device_idle_minutes: 60,
        ..never
    };
    core.set_settings(&hour).expect("saves");
    core.devices_look().await.expect("looks");
    assert!(!core.device_state(task, IOS).expect("reads").running);
    assert_eq!(simulator_state(&kit, &udid).as_deref(), Some("Shutdown"));
}

#[tokio::test]
async fn the_house_forgets_a_simulator_shut_by_hand_and_stops_one_whose_task_is_gone() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    core.arrive().expect("arrives");
    let task = task_called(&core, "one").await;
    let udid = core.device_open(task, IOS).await.expect("opens").id;
    simctl(&kit, &["shutdown", &udid.expect("a UDID")]);
    core.device_open(task, ANDROID).await.expect("opens");
    let process = emulator_pid(&fx, task);

    core.devices_look().await.expect("looks");
    assert!(
        !record(&fx, task, IOS).exists(),
        "what was written is forgotten"
    );
    assert!(alive(process), "its task is there, and it was just used");

    let db = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    let archived = "UPDATE tasks SET archived_at = CURRENT_TIMESTAMP";
    db.execute(archived, []).expect("archives");
    core.devices_look().await.expect("looks");
    assert!(gone(process).await);
    assert!(!record(&fx, task, ANDROID).exists());
}

#[tokio::test]
async fn a_platform_with_nothing_picked_and_a_chat_have_no_device() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    let nothing = Settings {
        ios_device_type: String::new(),
        android_avd: String::new(),
        ..core.settings().expect("reads")
    };
    core.set_settings(&nothing).expect("saves");
    for platform in [IOS, ANDROID] {
        let refused = core.device_open(task, platform).await.expect_err("refused");
        let reason = reason_of(refused);
        assert!(reason.contains("pick one in Settings"), "{reason}");
    }

    let options = NewTaskOptions {
        free_name: true,
        ..NewTaskOptions::default()
    };
    let chat = core.task_new(CHATS, "talk", options, &hooks::discard).await;
    let chat = chat.expect("makes a chat").id;
    core.set_settings(&Settings {
        ios_device_type: IPHONE.to_string(),
        ..nothing
    })
    .expect("saves");
    let refused = core.device_open(chat, IOS).await.expect_err("refused");
    assert_eq!(reason_of(refused), "a chat has no device");
    assert!(
        !kit.tools.join("xcrun-calls").exists(),
        "simctl was never asked"
    );
}

#[tokio::test]
async fn the_choices_are_what_simctl_and_the_emulator_list_or_why_there_are_none() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = core_on(&fx, &kit).await;

    let choices = core.device_choices().await.expect("reads");
    let ios = choices.ios.expect("simctl answers");
    let names = |list: &[swarmed_core::DeviceChoice]| -> Vec<String> {
        list.iter().map(|one| one.name.clone()).collect()
    };
    assert_eq!(
        names(&ios.device_types),
        ["iPhone 17 Pro", "iPad Air 13-inch"]
    );
    assert_eq!(names(&ios.runtimes), ["iOS 27.0", "iOS 26.2"]);
    let android = choices.android.expect("the emulator answers");
    assert_eq!(android.avds, [PICKED_AVD]);
    assert_eq!(android.sdk, kit.sdk);
    assert_eq!((choices.ios_missing, choices.android_missing), (None, None));

    std::fs::write(kit.tools.join("no-simctl"), "").expect("test setup");
    let elsewhere = Settings {
        android_sdk: fx
            .paths
            .data_dir
            .join("no-sdk")
            .to_string_lossy()
            .into_owned(),
        ..core.settings().expect("reads")
    };
    core.set_settings(&elsewhere).expect("saves");
    let choices = core.device_choices().await.expect("reads");
    assert!(choices.ios.is_none() && choices.android.is_none());
    let ios_missing = choices.ios_missing.expect("says why");
    assert!(ios_missing.contains("simctl"), "{ios_missing}");
    let android_missing = choices.android_missing.expect("says why");
    assert!(
        android_missing.contains("no Android emulator"),
        "{android_missing}"
    );
}
