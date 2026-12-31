//! A task's own iOS Simulator and Android emulator, against stand-ins for `xcrun simctl`, `open`,
//! the emulator and `adb` (`fixtures/fake_*.py`): made on first use, started, found again by
//! the next Swarmed, never shared between tasks, refused past the settings' count, and stopped
//! with their task, on quitting and when unused.

use std::fs::{File, TryLockError};
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use swarmed_core::agent::{AgentEvent, Auth};
use swarmed_core::{
    AndroidDisplay, CHATS, Core, DeviceMark, DevicePlatform, DeviceState, Error, NewTaskOptions,
    RemoveOptions, SessionEvent, SessionOptions, Settings, hooks,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

use crate::common::{self, core_with_project, fixture, turn};

#[path = "../fixtures/emulator_ports.rs"]
mod emulator_ports;

const IPHONE: &str = "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro";
const PICKED_AVD: &str = "Pixel_9_API_37.2";
/// The picked AVD's `config.ini` as `avdmanager` writes it: no absolute path, and placeholders
/// the emulator fills from the `.ini`'s name; and no hardware keyboard, as Android Studio makes
/// a phone.
const PICKED_CONFIG: &str = "PlayStore.enabled=false\nabi.type=arm64-v8a\navd.id=<build>\n\
                             avd.ini.encoding=UTF-8\navd.name=<build>\n\
                             disk.dataPartition.path=<temp>\nhw.keyboard=no\nhw.ramSize=4096\n\
                             image.sysdir.1=system-images/android-37.2/google_apis/arm64-v8a/\n\
                             target=android-37.2\n";
const IOS: DevicePlatform = DevicePlatform::Ios;
const ANDROID: DevicePlatform = DevicePlatform::Android;

/// Where the stand-ins are, beside the fixture's data.
pub(crate) struct Kit {
    /// `xcrun` and `open`, and what they keep and write.
    pub(crate) tools: PathBuf,
    /// The Android SDK, with the emulator and `adb`.
    pub(crate) sdk: PathBuf,
    /// The user's own AVDs, [`PICKED_AVD`] among them.
    pub(crate) avds: PathBuf,
}

/// Ends every stand-in emulator of the fixture still running when dropped, by what each writes
/// down while it runs (`fake-state/emulator-<port>`), their `netsimd`, and the others that beat
/// one to its ports (`fake-state/another-<port>`): a test that fails
/// before it stops them must leave none running. (Each also ends by itself once its SDK's
/// folder is gone, as one that runs unseen and writes nothing does.)
pub(crate) struct EndsEmulators(PathBuf);

impl Drop for EndsEmulators {
    fn drop(&mut self) {
        let Ok(states) = std::fs::read_dir(&self.0) else {
            return;
        };
        for one in states.flatten().filter_map(|entry| pid_in(&entry)) {
            let killed = std::process::Command::new("kill")
                .args(["-KILL", "--", &one])
                .stderr(std::process::Stdio::null())
                .status();
            killed.ok();
        }
    }
}

/// The process a stand-in's state file names: an emulator's, or their `netsimd`'s.
fn pid_in(entry: &std::fs::DirEntry) -> Option<String> {
    let name = entry.file_name();
    let written = std::fs::read_to_string(entry.path()).ok()?;
    if name == "netsimd" || name.to_string_lossy().starts_with("another-") {
        return Some(written.trim().to_string());
    }
    name.to_string_lossy().strip_prefix("emulator-")?;
    let said: serde_json::Value = serde_json::from_str(&written).ok()?;
    Some(said["pid"].as_u64()?.to_string())
}

/// One emulator start at a time on this computer, which every test that starts one takes
/// ([`open`]). Each fixture has data of its own, so nothing in the core keeps two of
/// them from picking the same free port at once, as nothing would two Swarmeds on two data
/// directories: the emulator that loses runs unseen, and is started again on another port,
/// which a test counting starts does not expect.
pub(crate) struct OneStart {
    /// The lock of [`emulator_ports`]. Let go of first, so that the next test of this run finds it
    /// free.
    _on_this_computer: File,
    _in_this_run: tokio::sync::MutexGuard<'static, ()>,
}

static EMULATOR_STARTS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Lets this test start an emulator, once no other test is starting one, in this run or another.
pub(crate) async fn one_emulator_start() -> OneStart {
    let in_this_run = EMULATOR_STARTS.lock().await;
    let file = emulator_ports::lock_file();
    while let Err(refused) = file.try_lock() {
        assert!(matches!(refused, TryLockError::WouldBlock), "{refused}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    OneStart {
        _on_this_computer: file,
        _in_this_run: in_this_run,
    }
}

/// Opens the task's device; an emulator once no other test is starting one.
async fn open(core: &Core, task: i64, platform: DevicePlatform) -> Result<DeviceState, Error> {
    let _one_at_a_time = match platform {
        DevicePlatform::Android => Some(one_emulator_start().await),
        DevicePlatform::Ios => None,
    };
    core.device_open(task, platform).await
}

pub(crate) fn kit(fx: &common::Fixture) -> Kit {
    let root = fx.paths.data_dir.parent().expect("has a parent");
    let tools = root.join("tools");
    let sdk = root.join("sdk");
    let avds = root.join("avd");
    for folder in [
        &tools,
        &sdk.join("emulator"),
        &sdk.join("platform-tools"),
        &avds.join(format!("{PICKED_AVD}.avd")),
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
    // As `avdmanager` writes it: `path` absolute, `path.rel` relative to `~/.android`.
    let folder = avds.join(format!("{PICKED_AVD}.avd"));
    let ini = format!(
        "avd.ini.encoding=UTF-8\npath={}\npath.rel=avd/{PICKED_AVD}.avd\ntarget=android-37.2\n",
        folder.display()
    );
    std::fs::write(avds.join(format!("{PICKED_AVD}.ini")), ini).expect("test setup");
    std::fs::write(folder.join("config.ini"), PICKED_CONFIG).expect("test setup");
    Kit { tools, sdk, avds }
}

/// A core whose tools are the stand-ins, with both platforms picked.
pub(crate) async fn core_on(fx: &common::Fixture, kit: &Kit) -> Core {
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
    core.set_android_discovery_dir(discovery_dir(kit));
}

/// Where the stand-in emulators write their discovery files.
pub(crate) fn discovery_dir(kit: &Kit) -> PathBuf {
    kit.sdk.join("fake-state/running")
}

/// Another Swarmed on the same data, with the same stand-ins.
fn another_core(fx: &common::Fixture, kit: &Kit) -> Core {
    let mut core = Core::with_backend(
        fx.paths.clone(),
        Arc::new(swarmed_core::agent::FakeBackend::default()),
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

pub(crate) fn ends_emulators(kit: &Kit) -> EndsEmulators {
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

/// The lock a start of the task's device on `platform` holds.
fn start_lock(fx: &common::Fixture, task: i64, platform: DevicePlatform) -> PathBuf {
    let name = match platform {
        DevicePlatform::Ios => format!("{task}-ios.lock"),
        DevicePlatform::Android => format!("{task}-android.lock"),
    };
    fx.paths.data_dir.join("run/devices").join(name)
}

/// The emulator's process, as its record names it.
fn emulator_pid(fx: &common::Fixture, task: i64) -> u32 {
    let written = std::fs::read_to_string(record(fx, task, ANDROID)).expect("written down");
    let first = written.lines().next().expect("a line");
    first.parse().expect("a number")
}

/// The port of the emulator whose serial is `serial`.
fn port_of(serial: &str) -> u16 {
    let port = serial.strip_prefix("emulator-").expect("emulator-<port>");
    port.parse().expect("a port")
}

/// What the stand-in emulators were started with, one value each.
fn started(kit: &Kit) -> Vec<serde_json::Value> {
    lines_of(&kit.sdk.join("fake-state/started"))
}

fn adb_calls(kit: &Kit) -> Vec<serde_json::Value> {
    lines_of(&kit.sdk.join("fake-state/adb-calls"))
}

fn told_to_close(serial: &str) -> serde_json::Value {
    serde_json::json!(["-s", serial, "emu", "kill"])
}

/// Whether `port` is free on both addresses where Swarmed looks: a connection to it is refused. One
/// that is left without an answer is not, since macOS gives none on a port that is only bound. On
/// `::1` it may fail in any other way too: some computers have no such address, and nothing can
/// listen there.
///
/// The port is connected to and never bound: on macOS a program that another test starts at that
/// moment could have a socket bound here too, and Swarmed would find the port taken until that
/// program ends.
fn refuses(port: u16) -> bool {
    let fails = |address: IpAddr| {
        let address = SocketAddr::new(address, port);
        let tried = TcpStream::connect_timeout(&address, Duration::from_millis(200));
        tried.err().map(|failed| failed.kind())
    };
    fails(Ipv4Addr::LOCALHOST.into()) == Some(ErrorKind::ConnectionRefused)
        && fails(Ipv6Addr::LOCALHOST.into()).is_some_and(|kind| kind != ErrorKind::TimedOut)
}

/// The process group of `pid`.
fn group_of(pid: u32) -> Option<u32> {
    let asked = std::process::Command::new("ps")
        .args(["-o", "pgid=", "-p", &pid.to_string()])
        .output()
        .expect("ps runs");
    String::from_utf8_lossy(&asked.stdout).trim().parse().ok()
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

/// Waits, for a few seconds at most, until the record at `path` names the device: written down
/// as running, not only as being made.
async fn written_down(path: &Path) {
    let named = || std::fs::read_to_string(path).is_ok_and(|written| written.trim() != "making");
    written_as(named).await;
}

/// Waits, for a few seconds at most, until the record at `path` says that its device is being
/// made.
async fn making_written_down(path: &Path) {
    let making = || std::fs::read_to_string(path).is_ok_and(|written| written.trim() == "making");
    written_as(making).await;
}

async fn written_as(done: impl Fn() -> bool) {
    let until = std::time::Instant::now() + Duration::from_secs(3);
    while !done() && std::time::Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// What `show_browser` with `device` answers the agent of a new session of the task `name`,
/// as its tool server asks it.
async fn shown_for_agent(core: &Arc<Core>, name: &str, device: &str) -> (bool, String) {
    let socket = core.serve_session_tools().expect("serves");
    let session = core
        .session_new("demo", name, &SessionOptions::default())
        .expect("creates");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    let arguments = serde_json::json!({ "device": device });
    let request = serde_json::json!({ "session": session.id, "tool": "show_browser", "arguments": arguments });
    let mut stream = UnixStream::connect(socket).await.expect("connects");
    stream
        .write_all(format!("{request}\n").as_bytes())
        .await
        .expect("writes");
    let mut answer = String::new();
    BufReader::new(stream)
        .read_line(&mut answer)
        .await
        .expect("reads");
    let answer: serde_json::Value = serde_json::from_str(&answer).expect("JSON");
    let text = answer["text"].as_str().unwrap_or_default().to_string();
    (answer["ok"] == true, text)
}

/// What the agent of `session` answers `text` with.
async fn said(core: &Core, session: i64, text: &str) -> String {
    let mut bus = core.subscribe();
    core.session_send(session, text).expect("sends");
    let events = turn(&mut bus, session).await;
    let words = events.into_iter().filter_map(|event| match event {
        AgentEvent::Text { text } => Some(text),
        _ => None,
    });
    words.collect()
}

/// Whether a change of the tree was published among what `heard` holds now.
fn tree_told(heard: &mut tokio::sync::broadcast::Receiver<SessionEvent>) -> bool {
    let mut told = false;
    while let Ok(event) = heard.try_recv() {
        told |= event.session_id == 0 && event.event == AgentEvent::TreeChanged;
    }
    told
}

/// Rewrites the record of the task's device on `platform` as a start that went before the
/// device booted leaves it: booting.
fn left_booting(fx: &common::Fixture, task: i64, platform: DevicePlatform) {
    let path = record(fx, task, platform);
    let written = std::fs::read_to_string(&path).expect("written");
    let left = written.replace("\nready\n", "\nbooting\n");
    assert_ne!(left, written);
    std::fs::write(&path, left).expect("test setup");
}

/// Has the stand-in `simctl` take `seconds` before it makes a simulator, as the real one may,
/// with nothing of the call written down meanwhile: a script in front of it, as `xcrun`.
fn slow_create(kit: &Kit, seconds: &str) {
    let fake = kit.tools.join("xcrun-fake");
    std::fs::rename(kit.tools.join("xcrun"), &fake).expect("test setup");
    let slow = format!(
        "#!/bin/sh\nif [ \"$2\" = create ]; then sleep {seconds}; fi\n\
         exec \"$(dirname \"$0\")/xcrun-fake\" \"$@\"\n"
    );
    common::executable(&kit.tools.join("xcrun"), &slow);
}

/// The sidebar's marks of the task's devices.
fn marks_of(core: &Core, task: i64) -> Vec<DeviceMark> {
    let projects = core.overview().expect("reads");
    let tasks = projects.iter().flat_map(|project| &project.tasks);
    let found = tasks.into_iter().find(|one| one.task.id == task);
    found.expect("listed").devices.clone()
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
        windowed: true,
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
async fn a_simulator_started_for_an_agent_has_its_window_opened_behind_what_the_user_does() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = Arc::new(core_on(&fx, &kit).await);
    let task = task_called(&core, "one").await;

    let (ok, answer) = shown_for_agent(&core, "one", "ios").await;
    assert!(ok, "{answer}");
    let udid = core.device_state(task, IOS).expect("reads").id;
    let udid = udid.expect("a UDID");
    let hub = serde_json::json!(["-g", format!("devices://device/open?id={udid}")]);
    assert_eq!(
        lines_of(&kit.tools.join("open-calls")),
        std::slice::from_ref(&hub),
        "booted without a window, it is given one, behind"
    );

    // Where no app takes Device Hub's addresses, in Simulator.app, behind as well.
    core.device_stop(task, IOS).await.expect("stops");
    std::fs::write(kit.tools.join("no-device-hub"), "").expect("test setup");
    let (ok, answer) = shown_for_agent(&core, "one", "ios").await;
    assert!(ok, "{answer}");
    let args = ["-g", "-a", "Simulator", "--args", "-CurrentDeviceUDID"];
    let mut simulator = serde_json::json!(args);
    simulator.as_array_mut().expect("a list").push(udid.into());
    assert_eq!(
        lines_of(&kit.tools.join("open-calls")),
        [hub.clone(), hub, simulator]
    );
    core.device_stop(task, IOS).await.expect("stops");
}

#[tokio::test]
async fn a_simulator_stopped_while_it_boots_is_shut_down_and_its_start_refused() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    // Its boot waits, still shut down, while the stop finds it written down as booting.
    std::fs::write(kit.tools.join("slow-boot"), "1.5").expect("test setup");
    let written = record(&fx, task, IOS);
    let stopping = async {
        written_down(&written).await;
        core.device_stop(task, IOS).await
    };

    let (opened, stopped) = tokio::join!(core.device_open(task, IOS), stopping);
    stopped.expect("stops");
    let refused = opened.expect_err("refused");
    assert_eq!(reason_of(refused), "it was stopped while it started");
    let state = core.device_state(task, IOS).expect("reads");
    assert!(state.made && !state.running, "{state:?}");
    let udid = state.id.expect("a UDID");
    assert_eq!(
        simulator_state(&kit, &udid).as_deref(),
        Some("Shutdown"),
        "none runs that nothing is written of"
    );
    assert!(!written.exists());
}

#[tokio::test]
async fn a_device_being_made_is_drawn_booting_counted_and_stopped_before_anything_of_it_runs() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = core_on(&fx, &kit).await;
    core.arrive().expect("arrives");
    let settings = Settings {
        max_devices: 1,
        ..core.settings().expect("reads")
    };
    core.set_settings(&settings).expect("saves");
    let (one, two) = (
        task_called(&core, "one").await,
        task_called(&core, "two").await,
    );
    slow_create(&kit, "2");
    let mut heard = core.subscribe();
    let written = record(&fx, one, IOS);
    let meanwhile = async {
        making_written_down(&written).await;
        assert_eq!(made_count(&kit), 0, "still being made");
        assert!(tree_told(&mut heard));
        let booting = DeviceMark {
            platform: IOS,
            ready: false,
            windowed: true,
        };
        assert_eq!(marks_of(&core, one), [booting]);
        let state = core.device_state(one, IOS).expect("reads");
        assert!(state.running && !state.ready && !state.made, "{state:?}");
        assert_eq!(state.id, None);
        // It takes the one place the settings allow.
        let refused = core.device_open(two, IOS).await.expect_err("one at once");
        let reason = reason_of(refused);
        assert!(reason.contains("the settings allow 1 at once"), "{reason}");
        // Neither the house's look nor another Swarmed's takes it for left over.
        core.devices_look().await.expect("looks");
        another_core(&fx, &kit).devices_look().await.expect("looks");
        assert_eq!(marks_of(&core, one), [booting]);
        core.device_stop(one, IOS).await
    };

    let (opened, stopped) = tokio::join!(core.device_open(one, IOS), meanwhile);
    stopped.expect("stops");
    let refused = opened.expect_err("refused");
    assert_eq!(reason_of(refused), "it was stopped while it was made");
    assert_eq!(made_count(&kit), 1, "made, and never booted");
    let state = core.device_state(one, IOS).expect("reads");
    assert!(state.made && !state.running, "{state:?}");
    let udid = state.id.expect("a UDID");
    assert_eq!(simulator_state(&kit, &udid).as_deref(), Some("Shutdown"));
    assert!(!written.exists());
    assert_eq!(marks_of(&core, one), []);
    core.device_open(two, IOS).await.expect("room again");
    core.device_stop(two, IOS).await.expect("stops");
}

#[tokio::test]
async fn a_device_that_could_not_be_made_is_written_down_as_nothing() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = core_on(&fx, &kit).await;
    let settings = Settings {
        ios_device_type: "com.apple.CoreSimulator.SimDeviceType.Nothing".to_string(),
        ..core.settings().expect("reads")
    };
    core.set_settings(&settings).expect("saves");
    let task = task_called(&core, "one").await;
    let mut heard = core.subscribe();

    let refused = core.device_open(task, IOS).await.expect_err("not made");
    let reason = reason_of(refused);
    assert!(reason.contains("Invalid device type"), "{reason}");
    assert!(tree_told(&mut heard), "drawn booting, then not");
    assert!(!record(&fx, task, IOS).exists());
    let state = core.device_state(task, IOS).expect("reads");
    assert!(!state.made && !state.running, "{state:?}");
    assert_eq!(marks_of(&core, task), []);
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

    let state = open(&core, task, ANDROID).await.expect("opens");
    assert!(state.made && state.running && state.ready, "{state:?}");
    let serial = state.id.clone().expect("a serial");
    let port = port_of(&serial);
    assert!((5554..=5682).contains(&port) && port.is_multiple_of(2));
    let own = fx.paths.device(task).join("android/avd");
    let id = format!("swarmed_{task}");
    let ini = std::fs::read_to_string(own.join(format!("{id}.ini"))).expect("made");
    let folder = own.join(format!("{id}.avd"));
    assert!(
        ini.contains(&format!("path={}\n", folder.display())),
        "{ini}"
    );
    assert!(ini.contains(&format!("path.rel=avd/{id}.avd\n")), "{ini}");
    let config = std::fs::read_to_string(folder.join("config.ini")).expect("copied");
    assert_eq!(
        config,
        PICKED_CONFIG.replace("hw.keyboard=no", "hw.keyboard=yes"),
        "copied as it is, but for a keyboard to type with"
    );
    assert_eq!(
        picked_config(&kit),
        PICKED_CONFIG,
        "the user's own, untouched"
    );
    let started = started(&kit);
    assert_eq!(started.len(), 1);
    assert_eq!(started[0]["avd"], id.as_str());
    assert_eq!(started[0]["avd_home"], own.to_string_lossy().as_ref());
    assert_eq!(
        started[0]["android_home"],
        kit.sdk.to_string_lossy().as_ref()
    );
    let args = serde_json::json!([
        "-avd",
        id,
        "-port",
        port.to_string(),
        "-no-metrics",
        "-no-snapshot",
        "-no-window",
        "-grpc",
        (port + 3000).to_string(),
        "-grpc-use-token"
    ]);
    assert_eq!(
        started[0]["args"], args,
        "afresh, quick boot being off unless chosen, and drawn in the pane unless a window is"
    );
    let adb = adb_calls(&kit);
    let asked = serde_json::json!(["-s", serial, "emu", "avd", "path"]);
    assert!(
        adb.contains(&asked),
        "taken as its own once it said so: {adb:?}"
    );
    let wrote = |call: &serde_json::Value| {
        call[2] == "shell"
            && call[3]
                .as_str()
                .is_some_and(|said| said.contains("/sdcard"))
    };
    assert!(
        adb.iter().any(wrote),
        "ready once its storage took a write: {adb:?}"
    );
    let booted = DeviceMark {
        platform: ANDROID,
        ready: true,
        windowed: false,
    };
    assert_eq!(
        core.overview().expect("reads")[0].tasks[0].devices,
        [booted]
    );

    let next = another_core(&fx, &kit);
    assert_eq!(next.device_state(task, ANDROID).expect("reads"), state);
    let again = open(&next, task, ANDROID).await.expect("opens");
    assert_eq!(again.id, state.id);
    assert_eq!(lines_of(&kit.sdk.join("fake-state/started")).len(), 1);

    let process = emulator_pid(&fx, task);
    next.device_stop(task, ANDROID).await.expect("stops");
    assert!(gone(process).await);
    assert!(!record(&fx, task, ANDROID).exists());
    let adb = adb_calls(&kit);
    assert!(adb.contains(&told_to_close(&serial)), "{adb:?}");
    assert!(!core.device_state(task, ANDROID).expect("reads").running);
}

/// The `config.ini` of the user's own AVD, the picked one.
fn picked_config(kit: &Kit) -> String {
    let folder = kit.avds.join(format!("{PICKED_AVD}.avd"));
    std::fs::read_to_string(folder.join("config.ini")).expect("the user's")
}

#[tokio::test]
async fn a_tasks_avd_copied_before_it_had_a_keyboard_is_given_one_at_its_next_start() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    open(&core, task, ANDROID).await.expect("opens");
    core.device_stop(task, ANDROID).await.expect("stops");
    // As a Swarmed before the keyboard copied it: the picked one's as it is.
    let config = fx
        .paths
        .device(task)
        .join(format!("android/avd/swarmed_{task}.avd/config.ini"));
    std::fs::write(&config, PICKED_CONFIG).expect("test setup");

    open(&core, task, ANDROID).await.expect("opens");
    let written = std::fs::read_to_string(&config).expect("reads");
    assert!(written.contains("\nhw.keyboard=yes\n"), "{written}");
    assert!(!written.contains("hw.keyboard=no"), "{written}");
    assert_eq!(written.matches("hw.keyboard").count(), 1, "{written}");
    assert_eq!(
        picked_config(&kit),
        PICKED_CONFIG,
        "the user's own, untouched"
    );
    core.device_stop(task, ANDROID).await.expect("stops");
    open(&core, task, ANDROID).await.expect("opens");
    let again = std::fs::read_to_string(&config).expect("reads");
    assert_eq!(again, written, "as it was");
    core.device_stop(task, ANDROID).await.expect("stops");
}

#[tokio::test]
async fn an_emulator_that_ends_by_itself_is_no_longer_running_and_every_swarmed_says_so() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    open(&core, task, ANDROID).await.expect("opens");
    let process = emulator_pid(&fx, task);
    let other = another_core(&fx, &kit);
    other.devices_look().await.expect("looks");
    let (mut heard_by_its_own, mut heard_by_another) = (core.subscribe(), other.subscribe());

    // Its window closed by the user: it ends, and is this process's child, not yet reaped.
    let killed = std::process::Command::new("kill")
        .args(["-KILL", &process.to_string()])
        .status()
        .expect("kill runs");
    assert!(killed.success());
    assert!(gone(process).await);
    let state = core.device_state(task, ANDROID).expect("reads");
    assert!(!state.running, "never taken for running: {state:?}");
    assert_eq!(core.overview().expect("reads")[0].tasks[0].devices, []);
    assert!(!record(&fx, task, ANDROID).exists());

    // Every Swarmed's next look tells its front ends: the one that started it, which reaps it,
    // and another, whose last look found it running.
    core.devices_look().await.expect("looks");
    assert!(tree_told(&mut heard_by_its_own));
    other.devices_look().await.expect("looks");
    assert!(tree_told(&mut heard_by_another));
    other.devices_look().await.expect("looks");
    assert!(!tree_told(&mut heard_by_another), "told once");
}

#[tokio::test]
async fn a_simulator_the_agents_own_tools_booted_is_written_down_counted_and_stopped() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    core.arrive().expect("arrives");
    let one_at_once = Settings {
        max_devices: 1,
        ..core.settings().expect("reads")
    };
    core.set_settings(&one_at_once).expect("saves");
    let task = task_called(&core, "one").await;
    let udid = core.device_open(task, IOS).await.expect("opens").id;
    let udid = udid.expect("a UDID");
    core.device_stop(task, IOS).await.expect("stops");

    // `xcodebuild test -destination id=<udid>` boots it itself, with a plain `simctl boot`.
    simctl(&kit, &["boot", &udid]);
    assert!(!core.device_state(task, IOS).expect("reads").running);
    core.devices_look().await.expect("looks");
    let state = core.device_state(task, IOS).expect("reads");
    assert!(state.running && state.ready, "written down: {state:?}");
    let booted = DeviceMark {
        platform: IOS,
        ready: true,
        windowed: true,
    };
    assert_eq!(
        core.overview().expect("reads")[0].tasks[0].devices,
        [booted]
    );
    let refused = open(&core, task, ANDROID).await.expect_err("counted");
    assert!(reason_of(refused).contains("the settings allow 1 at once"));

    // Booted again before any look: stopped with its task all the same, by its UDID.
    core.device_stop(task, IOS).await.expect("stops");
    simctl(&kit, &["boot", &udid]);
    core.task_done("demo", "one", false, &hooks::discard)
        .await
        .expect("puts away");
    assert_eq!(simulator_state(&kit, &udid).as_deref(), Some("Shutdown"));

    // And as the house quits.
    simctl(&kit, &["boot", &udid]);
    core.leave().await;
    assert_eq!(simulator_state(&kit, &udid).as_deref(), Some("Shutdown"));
    assert!(!record(&fx, task, IOS).exists());
}

#[tokio::test]
async fn the_house_settles_a_device_a_swarmed_that_went_left_booting() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    core.arrive().expect("arrives");
    let settings = Settings {
        max_devices: 4,
        ..core.settings().expect("reads")
    };
    core.set_settings(&settings).expect("saves");
    let task = task_called(&core, "one").await;
    core.device_open(task, IOS).await.expect("opens");
    let serial = open(&core, task, ANDROID).await.expect("opens").id;
    let serial = serial.expect("a serial");
    for platform in [IOS, ANDROID] {
        left_booting(&fx, task, platform);
        assert!(!core.device_state(task, platform).expect("reads").ready);
    }

    core.devices_look().await.expect("looks");
    for platform in [IOS, ANDROID] {
        let state = core.device_state(task, platform).expect("reads");
        assert!(state.running && state.ready, "booted: {state:?}");
    }

    // One that has not booted in the time a boot is given is stopped.
    left_booting(&fx, task, ANDROID);
    let process = emulator_pid(&fx, task);
    std::fs::remove_file(kit.sdk.join(format!("fake-state/{serial}"))).expect("never boots");
    let written = File::options().write(true).open(record(&fx, task, ANDROID));
    let long_ago = SystemTime::now() - Duration::from_mins(10);
    written
        .expect("written")
        .set_modified(long_ago)
        .expect("ages");
    core.devices_look().await.expect("looks");
    assert!(gone(process).await);
    assert!(!record(&fx, task, ANDROID).exists());
    core.device_stop(task, IOS).await.expect("stops");
}

#[tokio::test]
async fn the_house_forgets_a_device_a_swarmed_that_went_left_being_made() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = core_on(&fx, &kit).await;
    core.arrive().expect("arrives");
    let task = task_called(&core, "one").await;
    let written = record(&fx, task, IOS);
    std::fs::create_dir_all(written.parent().expect("a folder")).expect("test setup");
    std::fs::write(&written, "making\n").expect("test setup");
    let booting = DeviceMark {
        platform: IOS,
        ready: false,
        windowed: true,
    };
    assert_eq!(marks_of(&core, task), [booting]);
    let mut heard = core.subscribe();

    core.devices_look().await.expect("looks");
    assert!(!written.exists(), "no start holds it");
    assert!(tree_told(&mut heard));
    assert_eq!(marks_of(&core, task), []);
}

#[tokio::test]
async fn a_tasks_devices_folder_and_every_folder_made_in_it_are_the_users_alone() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;

    open(&core, task, IOS).await.expect("opens");
    open(&core, task, ANDROID).await.expect("opens");
    let own = fx.paths.device(task);
    let avd = own.join(format!("android/avd/swarmed_{task}.avd"));
    let folders = [
        fx.paths.devices_root(),
        own.clone(),
        own.join("ios"),
        own.join("android"),
        own.join("android/avd"),
        avd,
    ];
    for folder in folders {
        let mode = std::fs::metadata(&folder)
            .expect("made")
            .permissions()
            .mode();
        assert_eq!(
            mode & 0o777,
            0o700,
            "{} is the user's alone: the AVD's data holds what the app under test stored",
            folder.display()
        );
    }
    for platform in [IOS, ANDROID] {
        core.device_stop(task, platform).await.expect("stops");
    }
}

#[tokio::test]
async fn an_emulator_a_start_left_booting_as_it_went_is_waited_for_by_the_next_start() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    open(&core, task, ANDROID).await.expect("opens");
    // As a Swarmed that went as it waited for the boot leaves it: written down as booting.
    let path = record(&fx, task, ANDROID);
    let written = std::fs::read_to_string(&path).expect("written");
    let left = written.replace("\nready\n", "\nbooting\n");
    assert_ne!(left, written);
    std::fs::write(&path, left).expect("test setup");
    let next = another_core(&fx, &kit);
    let before = next.device_state(task, ANDROID).expect("reads");
    assert!(before.running && !before.ready, "{before:?}");
    // The first start may have needed more than one: a pair of ports can be lost to another program.
    let starts = started(&kit).len();

    let state = open(&next, task, ANDROID).await.expect("opens");
    assert!(state.ready, "never left booting: {state:?}");
    assert_eq!(state.id, before.id, "the same emulator");
    assert_eq!(started(&kit).len(), starts, "none started again");
    assert_eq!(core.device_state(task, ANDROID).expect("reads"), state);
    next.device_stop(task, ANDROID).await.expect("stops");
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
        let state = open(&core, task, platform).await.expect("opens");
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

    let refused = open(&core, task, ANDROID).await.expect_err("one at once");
    let reason = reason_of(refused);
    assert!(reason.contains("the settings allow 1 at once"), "{reason}");
    assert!(!record(&fx, task, ANDROID).exists());
    assert!(
        !kit.sdk.join("fake-state/started").exists(),
        "no emulator was started"
    );

    core.device_stop(task, IOS).await.expect("stops");
    open(&core, task, ANDROID).await.expect("room again");
    core.device_stop(task, ANDROID).await.expect("stops");
}

#[tokio::test]
async fn a_port_something_else_took_is_moved_to_a_free_one_which_is_kept() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    // No other test may be about to start on the port taken here, which it found free, nor
    // take the one this task's emulator moves to while that is free.
    let one_at_a_time = one_emulator_start().await;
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
    drop(one_at_a_time);
    assert_eq!(again.id, Some(serial), "a free port it has stays its own");
    core.device_stop(task, ANDROID).await.expect("stops");
    drop(taken);
}

#[tokio::test]
async fn a_task_given_another_tasks_pair_starts_that_tasks_sessions_again_at_once() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let (one, two) = (
        task_called(&core, "one").await,
        task_called(&core, "two").await,
    );
    // No other test's emulator takes the pair between the two starts.
    let _one_at_a_time = one_emulator_start().await;
    let serial = core.device_open(one, ANDROID).await.expect("opens").id;
    let serial = serial.expect("a serial");
    core.device_stop(one, ANDROID).await.expect("stops");
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates")
        .id;
    core.session_start(session, Auth::Subscription)
        .expect("starts");
    assert_eq!(said(&core, session, "env: ANDROID_SERIAL").await, serial);

    // Every other pair up to 5584 is given to a task whose emulator ran since this one's.
    let printed = File::options()
        .write(true)
        .open(fx.paths.device(one).join("android/emulator.log"));
    let long_ago = SystemTime::now() - Duration::from_mins(10);
    printed
        .expect("written")
        .set_modified(long_ago)
        .expect("ages");
    let own = port_of(&serial);
    let others = (5554..=5584).step_by(2).filter(|port| *port != own);
    for (task, port) in (1000..).zip(others) {
        let folder = fx.paths.device(task).join("android");
        std::fs::create_dir_all(&folder).expect("test setup");
        std::fs::write(folder.join("port"), format!("{port}\n")).expect("test setup");
        std::fs::write(folder.join("emulator.log"), "").expect("test setup");
    }

    let taken = core.device_open(two, ANDROID).await.expect("opens").id;
    assert_eq!(
        taken,
        Some(serial),
        "the pair whose emulator ran longest ago"
    );
    assert_eq!(core.device_state(one, ANDROID).expect("reads").id, None);
    assert!(
        !core.running_sessions().contains(&session),
        "ended between turns, to start again with what holds now"
    );
    core.session_start(session, Auth::Subscription)
        .expect("starts");
    assert_eq!(
        said(&core, session, "env: ANDROID_SERIAL").await,
        "unset",
        "no longer the serial that is another task's"
    );
    core.device_stop(two, ANDROID).await.expect("stops");
}

#[tokio::test]
async fn an_emulator_whose_ports_are_taken_as_it_starts_runs_unseen_so_it_is_ended_and_others_tried()
 {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    // The task's port is free as Swarmed looks, and taken as the emulator starts: it binds
    // neither of its ports then, says nothing, and adb never sees it. It is picked once no other
    // test is starting an emulator, which could take it before this one starts.
    let one_at_a_time = one_emulator_start().await;
    let port = (5554..=5682)
        .rev()
        .step_by(2)
        .find(|port| [*port, port + 1].into_iter().all(refuses))
        .expect("a free pair");
    let file = fx.paths.device(task).join("android/port");
    std::fs::create_dir_all(file.parent().expect("has a parent")).expect("test setup");
    std::fs::write(&file, format!("{port}\n")).expect("test setup");
    std::fs::create_dir_all(kit.sdk.join("fake-state")).expect("test setup");
    std::fs::write(kit.sdk.join("fake-state/taken-ports"), format!("{port}\n"))
        .expect("test setup");

    let state = core.device_open(task, ANDROID).await.expect("opens");
    drop(one_at_a_time);
    assert!(state.ready, "{state:?}");
    let serial = state.id.expect("a serial");
    assert_ne!(port_of(&serial), port);
    let kept = std::fs::read_to_string(&file).expect("kept");
    assert_eq!(kept.trim().parse::<u16>().ok(), Some(port_of(&serial)));
    let started = started(&kit);
    assert_eq!(started.len(), 2, "{started:?}");
    assert_eq!(started[0]["port"], port);
    let unseen = started[0]["pid"].as_u64().expect("a pid");
    let unseen = u32::try_from(unseen).expect("a pid");
    assert!(gone(unseen).await, "ended by its process");
    let adb = adb_calls(&kit);
    let unseen_serial = format!("emulator-{port}");
    assert!(!adb.contains(&told_to_close(&unseen_serial)), "{adb:?}");
    core.device_stop(task, ANDROID).await.expect("stops");
}

#[tokio::test]
async fn an_emulator_goes_on_through_free_ports_while_other_emulators_take_them_as_it_starts() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    // Five starts in a row lose their ports to another emulator starting at the same moment,
    // which answers there as another AVD's: more than the pairs where nothing answers may be.
    std::fs::create_dir_all(kit.sdk.join("fake-state")).expect("test setup");
    std::fs::write(kit.sdk.join("fake-state/beaten-starts"), "5").expect("test setup");

    let state = open(&core, task, ANDROID).await.expect("opens");
    assert!(state.ready, "{state:?}");
    let serial = state.id.expect("a serial");
    let started = started(&kit);
    assert_eq!(started.len(), 6, "{started:?}");
    let ports: std::collections::BTreeSet<u64> = started
        .iter()
        .map(|one| one["port"].as_u64().expect("a port"))
        .collect();
    assert_eq!(ports.len(), 6, "a pair of its own each time: {started:?}");
    assert_eq!(started[5]["port"], port_of(&serial));
    let adb = adb_calls(&kit);
    for lost in &started[..5] {
        let pid = u32::try_from(lost["pid"].as_u64().expect("a pid")).expect("a pid");
        assert!(gone(pid).await, "ended by its process");
        let theirs = format!("emulator-{}", lost["port"]);
        assert!(
            !adb.contains(&told_to_close(&theirs)),
            "the other is not ours to close"
        );
    }
    core.device_stop(task, ANDROID).await.expect("stops");
}

#[tokio::test]
async fn stopping_an_emulator_ends_its_process_alone_and_tells_only_the_tasks_own_to_close() {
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
    open(&core, one, ANDROID).await.expect("opens");
    let second = open(&core, two, ANDROID).await.expect("opens").id;
    let second = second.expect("a serial");
    let (first_pid, second_pid) = (emulator_pid(&fx, one), emulator_pid(&fx, two));
    let netsimd = std::fs::read_to_string(kit.sdk.join("fake-state/netsimd")).expect("started");
    let netsimd: u32 = netsimd.trim().parse().expect("a pid");
    assert_eq!(
        group_of(netsimd),
        Some(first_pid),
        "the first emulator's group holds the netsimd every one shares"
    );

    // The first's record names the second's port, as if the second had taken it over: what
    // answers there is not the first task's to close.
    let path = record(&fx, one, ANDROID);
    let written = std::fs::read_to_string(&path).expect("written down");
    let lines: Vec<&str> = written.lines().collect();
    let moved = format!(
        "{}\n{}\n{}\n{}\n",
        lines[0],
        lines[1],
        port_of(&second),
        lines[3]
    );
    std::fs::write(&path, moved).expect("test setup");
    core.device_stop(one, ANDROID).await.expect("stops");
    assert!(gone(first_pid).await, "ended by its process");
    assert!(alive(second_pid), "the second was not told to close");
    assert!(!adb_calls(&kit).contains(&told_to_close(&second)));
    assert!(
        alive(netsimd),
        "nor was the first's group ended, with everyone's Wi-Fi"
    );

    core.device_stop(two, ANDROID).await.expect("stops");
    assert!(gone(second_pid).await);
    assert!(adb_calls(&kit).contains(&told_to_close(&second)));
}

#[tokio::test]
async fn quick_boot_is_the_settings_choice_and_a_cold_start_leaves_no_snapshot_to_load() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    let quick = Settings {
        android_quick_boot: true,
        ..core.settings().expect("reads")
    };
    core.set_settings(&quick).expect("saves");
    let snapshot = fx.paths.device(task).join(format!(
        "android/avd/swarmed_{task}.avd/snapshots/default_boot"
    ));
    for _ in 0..2 {
        open(&core, task, ANDROID).await.expect("opens");
        core.device_stop(task, ANDROID).await.expect("stops");
        assert!(snapshot.exists(), "saved as it closed");
    }

    let cold = Settings {
        android_quick_boot: false,
        ..quick
    };
    core.set_settings(&cold).expect("saves");
    open(&core, task, ANDROID).await.expect("opens");
    assert!(
        !snapshot.exists(),
        "deleted before a cold start, never to be loaded over what it writes since"
    );
    core.device_stop(task, ANDROID).await.expect("stops");
    assert!(!snapshot.exists(), "and none saved");

    let started = started(&kit);
    let loaded: Vec<bool> = started
        .iter()
        .map(|one| one["snapshot_loaded"] == true)
        .collect();
    assert_eq!(loaded, [false, true, false]);
    let has = |one: &serde_json::Value, arg: &str| {
        let args = one["args"].as_array().expect("its arguments");
        args.iter().any(|given| given == arg)
    };
    let afresh: Vec<bool> = started.iter().map(|one| has(one, "-no-snapshot")).collect();
    assert_eq!(afresh, [false, false, true]);
    for one in &started {
        assert!(
            has(one, "-no-metrics") && !has(one, "-no-snapshot-save"),
            "{one}"
        );
    }
}

/// What the stand-in emulator started `nth` was started with.
fn args_of(kit: &Kit, nth: usize) -> Vec<String> {
    let started = started(kit);
    let args = started[nth]["args"].as_array().expect("its arguments");
    args.iter()
        .map(|arg| arg.as_str().expect("a word").to_string())
        .collect()
}

#[tokio::test]
async fn an_emulator_is_drawn_in_the_pane_with_a_guarded_grpc_unless_a_window_is_chosen_which_has_none()
 {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    let before = core.device_state(task, ANDROID).expect("reads");
    assert!(!before.windowed, "the pane, as the settings say by default");
    assert!(core.device_state(task, IOS).expect("reads").windowed);

    let pane = open(&core, task, ANDROID).await.expect("opens");
    assert!(pane.running && !pane.windowed, "{pane:?}");
    let port = port_of(&pane.id.clone().expect("a serial"));
    let args = args_of(&kit, 0);
    let grpc = (port + 3000).to_string();
    assert!(
        args.windows(2).any(|two| two == ["-grpc", grpc.as_str()]),
        "{args:?}"
    );
    assert!(args.contains(&"-grpc-use-token".to_string()), "{args:?}");
    assert!(args.contains(&"-no-window".to_string()), "{args:?}");
    let pid = emulator_pid(&fx, task);
    let discovery = discovery_dir(&kit).join(format!("pid_{pid}.ini"));
    assert!(discovery.exists(), "it named its gRPC");
    // The settings change while it runs: it is drawn as it was started until it starts again.
    let window = Settings {
        android_display: AndroidDisplay::Window,
        ..core.settings().expect("reads")
    };
    core.set_settings(&window).expect("saves");
    let running = core.device_state(task, ANDROID).expect("reads");
    assert!(!running.windowed, "as it was started: {running:?}");
    let mark = marks_of(&core, task);
    assert!(
        mark.len() == 1 && !mark[0].windowed,
        "the sidebar's mark too, which the header's menu follows: {mark:?}"
    );
    let next = another_core(&fx, &kit);
    assert_eq!(next.device_state(task, ANDROID).expect("reads"), running);
    core.device_stop(task, ANDROID).await.expect("stops");
    assert!(!discovery.exists(), "removed as it closed");
    assert!(
        core.device_state(task, ANDROID).expect("reads").windowed,
        "as it would start"
    );

    // A start in a window is stage one's: no gRPC, so no discovery file is waited for. One
    // would never come: a start with a gRPC would take this count off and write none.
    let failed = kit.sdk.join("fake-state/grpc-failed");
    std::fs::create_dir_all(kit.sdk.join("fake-state")).expect("test setup");
    std::fs::write(&failed, "1").expect("test setup");
    let windowed = open(&core, task, ANDROID).await.expect("opens");
    assert!(windowed.windowed && windowed.ready, "{windowed:?}");
    let mark = marks_of(&core, task);
    assert!(mark.len() == 1 && mark[0].windowed, "{mark:?}");
    assert_eq!(started(&kit).len(), 2, "started once, and kept");
    let args = args_of(&kit, 1);
    for pane_only in ["-no-window", "-grpc", "-grpc-use-token"] {
        assert!(!args.contains(&pane_only.to_string()), "{args:?}");
    }
    assert_eq!(std::fs::read_to_string(&failed).expect("reads").trim(), "1");
    let pid = emulator_pid(&fx, task);
    assert!(!discovery_dir(&kit).join(format!("pid_{pid}.ini")).exists());
    core.set_settings(&Settings {
        android_display: AndroidDisplay::Pane,
        ..window
    })
    .expect("saves");
    assert!(core.device_state(task, ANDROID).expect("reads").windowed);
    assert!(marks_of(&core, task)[0].windowed, "as it was started");
    assert!(
        core.device_state(task, IOS).expect("reads").windowed,
        "always"
    );
    core.device_stop(task, ANDROID).await.expect("stops");
    assert!(!core.device_state(task, ANDROID).expect("reads").windowed);
}

#[tokio::test]
async fn an_emulator_whose_grpc_is_out_of_reach_as_it_starts_is_ended_and_others_tried() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    // The first start's gRPC port is held on both loopback addresses as it starts: it names no
    // gRPC. The next one's is held on 127.0.0.1: it listens on [::1], where the token would go
    // to whatever holds 127.0.0.1. A machine without IPv6 has nothing to listen there.
    let ipv6 = std::net::TcpListener::bind(("::1", 0)).is_ok();
    std::fs::create_dir_all(kit.sdk.join("fake-state")).expect("test setup");
    std::fs::write(kit.sdk.join("fake-state/grpc-failed"), "1").expect("test setup");
    if ipv6 {
        std::fs::write(kit.sdk.join("fake-state/grpc-on-ipv6"), "1").expect("test setup");
    }

    let state = open(&core, task, ANDROID).await.expect("opens");
    assert!(state.ready && !state.windowed, "{state:?}");
    let started = started(&kit);
    let lost = if ipv6 { 2 } else { 1 };
    assert_eq!(started.len(), lost + 1, "{started:?}");
    let ports: std::collections::BTreeSet<u64> = started
        .iter()
        .map(|one| one["port"].as_u64().expect("a port"))
        .collect();
    assert_eq!(
        ports.len(),
        lost + 1,
        "a pair of its own each time: {started:?}"
    );
    assert_eq!(started[lost]["port"], port_of(&state.id.expect("a serial")));
    for one in &started[..lost] {
        let pid = u32::try_from(one["pid"].as_u64().expect("a pid")).expect("a pid");
        assert!(gone(pid).await, "ended by its process");
        let file = discovery_dir(&kit).join(format!("pid_{pid}.ini"));
        assert!(!file.exists(), "{}", file.display());
    }
    core.device_stop(task, ANDROID).await.expect("stops");
}

#[tokio::test]
async fn a_pair_whose_grpc_port_something_else_took_is_kept_in_a_window_and_left_for_the_pane() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    let in_a_window = Settings {
        android_display: AndroidDisplay::Window,
        ..core.settings().expect("reads")
    };
    core.set_settings(&in_a_window).expect("saves");
    let one_at_a_time = one_emulator_start().await;
    // The pair the task had is free but for its gRPC port, taken since by another program.
    let (port, taken) = (5554..=5682)
        .step_by(2)
        .filter(|port| [*port, port + 1].into_iter().all(refuses))
        .find_map(|port| {
            let held = std::net::TcpListener::bind(("127.0.0.1", port + 3000)).ok()?;
            Some((port, held))
        })
        .expect("a pair to take the gRPC port of");
    let file = fx.paths.device(task).join("android/port");
    std::fs::create_dir_all(file.parent().expect("has a parent")).expect("test setup");
    std::fs::write(&file, format!("{port}\n")).expect("test setup");

    // In a window it asks for no gRPC: the pair is the task's as before the pane.
    let kept = core.device_open(task, ANDROID).await.expect("opens");
    assert_eq!(port_of(&kept.id.expect("a serial")), port);
    core.device_stop(task, ANDROID).await.expect("stops");
    core.set_settings(&Settings {
        android_display: AndroidDisplay::Pane,
        ..in_a_window
    })
    .expect("saves");
    let moved = core.device_open(task, ANDROID).await.expect("opens");
    drop(one_at_a_time);
    assert_ne!(port_of(&moved.id.expect("a serial")), port);
    assert_eq!(
        started(&kit).len(),
        2,
        "never started in the pane on the taken one"
    );
    core.device_stop(task, ANDROID).await.expect("stops");
    drop(taken);
}

#[tokio::test]
async fn a_start_shown_otherwise_than_the_last_boots_afresh_even_with_quick_boot_on() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    let quick = Settings {
        android_quick_boot: true,
        ..core.settings().expect("reads")
    };
    core.set_settings(&quick).expect("saves");
    let snapshot = fx.paths.device(task).join(format!(
        "android/avd/swarmed_{task}.avd/snapshots/default_boot"
    ));
    for display in [
        AndroidDisplay::Pane,
        AndroidDisplay::Pane,
        AndroidDisplay::Window,
        AndroidDisplay::Window,
        AndroidDisplay::Pane,
    ] {
        let shown = Settings {
            android_display: display,
            ..core.settings().expect("reads")
        };
        core.set_settings(&shown).expect("saves");
        open(&core, task, ANDROID).await.expect("opens");
        core.device_stop(task, ANDROID).await.expect("stops");
        assert!(snapshot.exists(), "saved as it closed");
    }
    let loaded: Vec<bool> = started(&kit)
        .iter()
        .map(|one| one["snapshot_loaded"] == true)
        .collect();
    assert_eq!(loaded, [false, true, false, true, false]);
}

/// Where how the task's emulator was last started is kept, beside its AVD.
fn display_file(fx: &common::Fixture, task: i64) -> PathBuf {
    fx.paths.device(task).join("android/display")
}

/// The word `android/display` says: how the task's emulator was last started.
fn display_kept(fx: &common::Fixture, task: i64) -> Option<String> {
    let kept = std::fs::read_to_string(display_file(fx, task)).ok()?;
    kept.lines().nth(2).map(str::to_string)
}

#[tokio::test]
async fn once_an_emulator_stops_how_it_is_shown_is_the_settings_whatever_it_last_was() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    open(&core, task, ANDROID).await.expect("opens");
    core.device_stop(task, ANDROID).await.expect("stops");
    assert!(!record(&fx, task, ANDROID).exists());
    assert_eq!(
        display_kept(&fx, task).as_deref(),
        Some("pane"),
        "kept past its record, for the snapshot"
    );

    let in_a_window = Settings {
        android_display: AndroidDisplay::Window,
        ..core.settings().expect("reads")
    };
    core.set_settings(&in_a_window).expect("saves");
    let state = core.device_state(task, ANDROID).expect("reads");
    assert!(
        state.windowed,
        "the settings', not the last start's: {state:?}"
    );
    let next = another_core(&fx, &kit);
    assert!(next.device_state(task, ANDROID).expect("reads").windowed);
    assert_eq!(
        display_kept(&fx, task).as_deref(),
        Some("pane"),
        "only read"
    );
}

#[tokio::test]
async fn the_discovery_file_an_ended_emulator_leaves_is_removed_and_no_other() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    open(&core, task, ANDROID).await.expect("opens");
    let pid = emulator_pid(&fx, task);
    let file = discovery_dir(&kit).join(format!("pid_{pid}.ini"));
    assert!(file.exists(), "it named its gRPC");
    let another = discovery_dir(&kit).join("pid_1.ini");
    std::fs::write(&another, "grpc.port=8554\n").expect("test setup");

    // It closes as one ended by a SIGKILL does: its file left behind, with its token.
    std::fs::write(kit.sdk.join("fake-state/discovery-left"), "").expect("test setup");
    core.device_stop(task, ANDROID).await.expect("stops");
    assert!(gone(pid).await);
    assert!(!file.exists(), "removed once its process was gone");
    assert!(another.exists(), "another process's is left as it is");
}

#[tokio::test]
async fn a_display_written_for_another_process_than_the_records_says_nothing_of_what_runs() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    let running = open(&core, task, ANDROID).await.expect("opens");
    assert!(!running.windowed, "{running:?}");
    let pid = emulator_pid(&fx, task);
    let kept = std::fs::read_to_string(display_file(&fx, task)).expect("written");
    assert!(kept.starts_with(&format!("{pid}\n")), "{kept}");

    // As if an older Swarmed, which writes none, had started it since: in a window, as far as
    // anyone knows, and so not drawn in the pane.
    let another = kept.replacen(&format!("{pid}\n"), "1\n", 1);
    std::fs::write(display_file(&fx, task), another).expect("test setup");
    let state = core.device_state(task, ANDROID).expect("reads");
    assert!(state.running && state.windowed, "{state:?}");
    std::fs::write(display_file(&fx, task), &kept).expect("test setup");
    assert!(!core.device_state(task, ANDROID).expect("reads").windowed);
    core.device_stop(task, ANDROID).await.expect("stops");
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
    let android = reason_of(open(&core, task, ANDROID).await.expect_err("fails"));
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
    open(&core, task, ANDROID).await.expect("opens");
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
    open(&core, task, ANDROID).await.expect("opens");
    let process = emulator_pid(&fx, task);
    assert!(display_file(&fx, task).exists(), "how it was started");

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
    assert!(!display_file(&fx, task).exists(), "gone with its folder");
    assert!(!record(&fx, task, IOS).exists());
    assert!(!record(&fx, task, ANDROID).exists());
    for platform in [IOS, ANDROID] {
        assert!(!start_lock(&fx, task, platform).exists(), "{platform}");
    }
}

#[tokio::test]
async fn a_simulator_simctl_cannot_list_as_its_task_goes_keeps_the_folder_naming_it() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    let udid = core.device_open(task, IOS).await.expect("opens").id;
    let udid = udid.expect("a UDID");
    core.device_stop(task, IOS).await.expect("stops");
    std::fs::write(kit.tools.join("list-fails"), "").expect("test setup");

    let options = RemoveOptions {
        force: true,
        delete_branch: false,
    };
    let notes = core
        .task_remove("demo", "one", options, &hooks::discard)
        .await
        .expect("removes");
    let said = format!("its simulator {udid} could not be deleted: ");
    assert!(notes.iter().any(|note| note.contains(&said)), "{notes:?}");
    assert_eq!(simulator_state(&kit, &udid).as_deref(), Some("Shutdown"));
    let kept = std::fs::read_to_string(fx.paths.device(task).join("ios/udid"));
    assert_eq!(kept.expect("kept").trim(), udid, "for the clean-up to list");
}

#[tokio::test]
async fn removing_a_task_keeps_the_lock_a_start_of_its_device_holds_at_that_moment() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = core_on(&fx, &kit).await;
    let task = task_called(&core, "one").await;
    core.device_open(task, IOS).await.expect("opens");
    assert!(start_lock(&fx, task, IOS).exists());
    // Another Swarmed starting the task's emulator at that moment.
    let path = start_lock(&fx, task, ANDROID);
    let starting = File::create(&path).expect("test setup");
    starting.lock().expect("takes it");

    let options = RemoveOptions {
        force: true,
        delete_branch: false,
    };
    core.task_remove("demo", "one", options, &hooks::discard)
        .await
        .expect("removes");
    assert!(!start_lock(&fx, task, IOS).exists());
    assert!(path.exists(), "left to the start that holds it");
    starting.unlock().expect("lets go");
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
    open(&house, task, ANDROID).await.expect("opens");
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
async fn a_swarmed_that_quits_leaves_the_devices_another_started_again_since() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let house = core_on(&fx, &kit).await;
    house.arrive().expect("arrives");
    let task = task_called(&house, "one").await;
    let other = another_core(&fx, &kit);
    let udid = other.device_open(task, IOS).await.expect("opens").id;
    let udid = udid.expect("a UDID");
    open(&other, task, ANDROID).await.expect("opens");

    // Stopped and started again by the house: the house's now, not the other's.
    for platform in [IOS, ANDROID] {
        house.device_stop(task, platform).await.expect("stops");
        open(&house, task, platform).await.expect("opens");
    }
    let process = emulator_pid(&fx, task);
    other.leave().await;
    assert_eq!(simulator_state(&kit, &udid).as_deref(), Some("Booted"));
    assert!(alive(process), "the house's emulator");
    assert!(record(&fx, task, IOS).exists() && record(&fx, task, ANDROID).exists());
    for platform in [IOS, ANDROID] {
        house.device_stop(task, platform).await.expect("stops");
    }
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
    open(&core, task, ANDROID).await.expect("opens");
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
    assert!(ios_missing.contains("iOS Simulator"), "{ios_missing}");
    let android_missing = choices.android_missing.expect("says why");
    assert!(
        android_missing.contains("no Android emulator"),
        "{android_missing}"
    );
}
