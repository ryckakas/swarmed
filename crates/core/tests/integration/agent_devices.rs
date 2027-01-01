//! What the agents have of a task's devices (#716), against the stand-ins `devices.rs` uses
//! (`fixtures/fake_*.py`): the variables a session starts with, the user's simulator servers
//! handed over pointed or left as they are, what Swarmed's guidance says of the devices,
//! `show_browser` with `device`, which starts one without bringing its window forward, and
//! sessions started again with all of that once a device is made, here or elsewhere.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use swarmed_core::agent::{AgentEvent, Auth};
use swarmed_core::{
    AccountChoice, AgentInfo, CHATS, CLAUDE, Capabilities, Core, DevicePlatform, NewTaskOptions,
    SessionOptions, Settings, hooks,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

use crate::common::{self, core_with_project, fixture, turn};

const IPHONE: &str = "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro";
const IOS: DevicePlatform = DevicePlatform::Ios;
const ANDROID: DevicePlatform = DevicePlatform::Android;
const HEADING: &str = "# The task's devices";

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
/// down while it runs: one is in a process group of its own, and a test that fails before it
/// stops it must leave none running.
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
            let said: Value = serde_json::from_str(&written).ok()?;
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
    let (tools, sdk, avds) = (root.join("tools"), root.join("sdk"), root.join("avd"));
    let folder = avds.join("Pixel_9.avd");
    for made in [
        &tools,
        &sdk.join("emulator"),
        &sdk.join("platform-tools"),
        &folder,
    ] {
        std::fs::create_dir_all(made).expect("test setup");
    }
    let stand_ins = [
        (
            tools.join("xcrun"),
            include_str!("../fixtures/fake_xcrun.py"),
        ),
        (tools.join("open"), include_str!("../fixtures/fake_open.py")),
        (
            sdk.join("emulator/emulator"),
            include_str!("../fixtures/fake_emulator.py"),
        ),
        (
            sdk.join("platform-tools/adb"),
            include_str!("../fixtures/fake_adb.py"),
        ),
    ];
    for (path, contents) in stand_ins {
        common::executable(&path, contents);
    }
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

/// Another Swarmed on the same data, with the same stand-ins: one the command line has too.
fn another_core(fx: &common::Fixture, kit: &Kit) -> Core {
    let mut core = Core::with_backend(
        fx.paths.clone(),
        Arc::new(swarmed_core::agent::FakeBackend::default()),
    )
    .expect("opens");
    core.set_tool_dirs(vec![kit.tools.clone()]);
    core.set_android_avd_home(kit.avds.clone());
    core.set_android_discovery_dir(kit.sdk.join("fake-state/running"));
    core
}

/// A core whose tools are the stand-ins, with both platforms picked, and the task `one`.
async fn core_on(fx: &common::Fixture, kit: &Kit) -> Core {
    let mut core = core_with_project(fx).await;
    core.set_tool_dirs(vec![kit.tools.clone()]);
    core.set_android_avd_home(kit.avds.clone());
    // Where the stand-in emulators name their gRPC, as the emulator does in its own folder.
    core.set_android_discovery_dir(kit.sdk.join("fake-state/running"));
    // As the app and the command line have it: what tells an agent of `show_browser`.
    core.set_tool_server(PathBuf::from("/usr/bin/true"));
    let settings = Settings {
        ios_device_type: IPHONE.to_string(),
        android_avd: "Pixel_9".to_string(),
        android_sdk: kit.sdk.to_string_lossy().into_owned(),
        ..Settings::default()
    };
    core.set_settings(&settings).expect("test setup");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    core
}

fn task_id(core: &Core) -> i64 {
    core.task("demo", "one").expect("there").1.id
}

/// A session of `task` in `project` with its agent running.
fn started_in(core: &Core, project: &str, task: &str) -> i64 {
    let session = core
        .session_new(project, task, &SessionOptions::default())
        .expect("creates");
    core.session_start(session.id, Auth::Subscription)
        .expect("starts");
    session.id
}

fn started(core: &Core) -> i64 {
    started_in(core, "demo", "one")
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

/// What the agent said in `events`, one turn's.
fn words(events: &[AgentEvent]) -> String {
    let words = events.iter().filter_map(|event| match event {
        AgentEvent::Text { text } => Some(text.as_str()),
        _ => None,
    });
    words.collect()
}

/// The id of the task's device on `platform`, as written down.
fn id_of(core: &Core, platform: DevicePlatform) -> String {
    let state = core.device_state(task_id(core), platform).expect("reads");
    state.id.expect("made")
}

/// A tool of Swarmed's called by `session`'s agent, as its tool server calls it.
async fn tool(socket: &Path, session: i64, arguments: Value) -> (bool, String) {
    let mut stream = UnixStream::connect(socket).await.expect("connects");
    let request = json!({ "session": session, "tool": "show_browser", "arguments": arguments });
    stream
        .write_all(format!("{request}\n").as_bytes())
        .await
        .expect("writes");
    let mut answer = String::new();
    BufReader::new(stream)
        .read_line(&mut answer)
        .await
        .expect("reads");
    let answer: Value = serde_json::from_str(&answer).expect("JSON");
    let text = answer["text"].as_str().unwrap_or_default().to_string();
    (answer["ok"] == true, text)
}

async fn stop_both(core: &Core) {
    for platform in [IOS, ANDROID] {
        core.device_stop(task_id(core), platform)
            .await
            .expect("stops");
    }
}

#[tokio::test]
async fn a_session_has_the_ids_of_its_tasks_devices_made_in_place_of_any_of_their_names() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = EndsEmulators(kit.sdk.join("fake-state"));
    let core = core_on(&fx, &kit).await;
    core.set_project_secret("demo", "ANDROID_SERIAL", "emulator-9998")
        .expect("keeps");
    common::write_config(
        &fx,
        "[env]\nSWARMED_IOS_DEVICE = \"from the environment\"\n",
    );

    // Nothing made: no device of the task's is named, and the repository's own stays.
    let before = started(&core);
    assert_eq!(
        said(&core, before, "env: ANDROID_SERIAL").await,
        "emulator-9998"
    );
    let own = said(&core, before, "env: SWARMED_IOS_DEVICE").await;
    assert_eq!(own, "from the environment");

    let task = task_id(&core);
    core.device_open(task, IOS).await.expect("opens");
    {
        let _one = crate::devices::one_emulator_start().await;
        core.device_open(task, ANDROID).await.expect("opens");
    }
    let session = started(&core);
    let udid = id_of(&core, IOS);
    let serial = id_of(&core, ANDROID);
    assert!(serial.starts_with("emulator-"), "{serial}");
    assert_eq!(said(&core, session, "env: SWARMED_IOS_DEVICE").await, udid);
    assert_eq!(said(&core, session, "env: ANDROID_SERIAL").await, serial);
    stop_both(&core).await;

    // A stopped device is still the task's.
    let after = started(&core);
    assert_eq!(said(&core, after, "env: ANDROID_SERIAL").await, serial);

    // A chat has no device, whatever is picked.
    let options = NewTaskOptions {
        free_name: true,
        ..NewTaskOptions::default()
    };
    core.task_new(CHATS, "talk", options, &hooks::discard)
        .await
        .expect("makes a chat");
    let chatting = started_in(&core, CHATS, "talk");
    assert_eq!(
        said(&core, chatting, "env: SWARMED_IOS_DEVICE").await,
        "unset"
    );
}

#[tokio::test]
async fn the_guidance_speaks_of_the_devices_picked_and_only_of_those() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = core_on(&fx, &kit).await;

    let session = started(&core);
    let told = said(&core, session, "instructions").await;
    assert!(told.contains(HEADING), "{told}");
    assert!(
        told.contains(
            "- iOS: a simulator of the task's own, not made yet: `show_browser` with `device: \
             \"ios\"` makes and starts it, and gives its UDID."
        ),
        "{told}"
    );
    assert!(
        told.contains("- Android: an emulator of the task's own, not made yet"),
        "{told}"
    );
    assert!(told.contains("Never `booted` with `simctl`"), "{told}");

    core.device_open(task_id(&core), IOS).await.expect("opens");
    let udid = id_of(&core, IOS);
    let session = started(&core);
    let told = said(&core, session, "instructions").await;
    let named = format!("- iOS: the simulator `{udid}`, also in `SWARMED_IOS_DEVICE`.");
    assert!(told.contains(&named), "{told}");
    assert!(told.contains(&format!("-destination id={udid}")), "{told}");
    core.device_stop(task_id(&core), IOS).await.expect("stops");

    // Only Android picked: nothing of the simulator, made though it is.
    let android_only = Settings {
        ios_device_type: String::new(),
        ..core.settings().expect("reads")
    };
    core.set_settings(&android_only).expect("saves");
    let session = started(&core);
    let told = said(&core, session, "instructions").await;
    assert!(told.contains("- Android:"), "{told}");
    assert!(!told.contains("- iOS:"), "{told}");

    // Nothing picked: no word of devices at all.
    let nothing = Settings {
        android_avd: String::new(),
        ..android_only
    };
    core.set_settings(&nothing).expect("saves");
    let session = started(&core);
    let told = said(&core, session, "instructions").await;
    assert!(!told.contains(HEADING), "{told}");
}

#[tokio::test]
async fn claude_codes_own_simulator_servers_are_handed_back_given_the_simulator_once_it_is_made() {
    let fx = fixture();
    let kit = kit(&fx);
    let config = json!({ "mcpServers": {
        "xcode": { "command": "npx", "args": ["-y", "xcodebuildmcp@latest", "mcp"] },
        "named": { "command": "mobilebuildmcp", "args": ["mcp"],
            "env": { "MOBILEBUILDMCP_SIMULATOR_NAME": "iPhone 17" } },
        "ios-sim": { "command": "npx", "args": ["-y", "ios-simulator-mcp"] },
        "playwright": { "command": "npx", "args": ["@playwright/mcp@latest"] },
    }});
    std::fs::write(&fx.paths.claude_config, config.to_string()).expect("writes");
    let core = core_on(&fx, &kit).await;

    // No simulator yet: nothing to point at, so none is handed over.
    let session = started(&core);
    assert_eq!(said(&core, session, "mcp: xcode").await, "none");
    let told = said(&core, session, "instructions").await;
    assert!(!told.contains("already uses it"), "{told}");

    // Made, the one that takes a default simulator is handed over under its name, and named in
    // the guidance; the rest are left as they are. No browser address is needed for it.
    core.device_open(task_id(&core), IOS).await.expect("opens");
    let session = started(&core);
    assert_eq!(
        said(&core, session, "mcp: xcode").await,
        "npx -y xcodebuildmcp@latest mcp"
    );
    for left in ["named", "ios-sim", "playwright"] {
        let given = said(&core, session, &format!("mcp: {left}")).await;
        assert_eq!(given, "none", "{left}");
    }
    let told = said(&core, session, "instructions").await;
    assert!(
        told.contains(
            "Your `xcode` server already uses it where a call names no simulator, unless a call \
             of `session_set_defaults` or the repository's `.xcodebuildmcp/config.yaml`"
        ),
        "{told}"
    );
    core.device_stop(task_id(&core), IOS).await.expect("stops");

    // With the browser's address as well, each step hands over its own.
    let core = Arc::new(core);
    core.serve_session_tools().expect("serves");
    let session = started(&core);
    let address = said(&core, session, "env: SWARMED_BROWSER").await;
    assert_eq!(
        said(&core, session, "mcp: playwright").await,
        format!("npx @playwright/mcp@latest --cdp-endpoint {address}")
    );
    assert_eq!(
        said(&core, session, "mcp: xcode").await,
        "npx -y xcodebuildmcp@latest mcp"
    );
}

#[tokio::test]
async fn claude_code_is_handed_back_only_the_approved_simulator_servers_of_a_repository() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = core_on(&fx, &kit).await;
    let worktree = core.task("demo", "one").expect("there").1.worktree_path;
    let simulator = || json!({ "command": "xcodebuildmcp", "args": ["mcp"] });
    let branch = json!({ "team": simulator(), "stranger": simulator() });
    common::branch_servers(&worktree, &branch, &["team"]);
    core.device_open(task_id(&core), IOS).await.expect("opens");

    let session = started(&core);
    let given = said(&core, session, "mcp: team").await;
    assert_eq!(given, "xcodebuildmcp mcp");
    // Handed back, it would start without Claude Code's question.
    assert_eq!(said(&core, session, "mcp: stranger").await, "none");
    core.device_stop(task_id(&core), IOS).await.expect("stops");
}

#[tokio::test]
async fn another_agent_is_handed_back_no_simulator_server_of_its_own() {
    let fx = fixture();
    let kit = kit(&fx);
    let codex = "[mcp_servers.xcode]\ncommand = \"xcodebuildmcp\"\n";
    std::fs::write(&fx.paths.codex_config, codex).expect("writes");
    let mut core = core_on(&fx, &kit).await;
    common::another_agent(&mut core, "codex");
    core.device_open(task_id(&core), IOS).await.expect("opens");

    // The simulator is made and told of, and still Codex goes on with its own as it is set up.
    let session = common::started_on(&core, "codex");
    let udid = id_of(&core, IOS);
    assert_eq!(said(&core, session, "env: SWARMED_IOS_DEVICE").await, udid);
    assert_eq!(said(&core, session, "mcp: xcode").await, "none");
    // It is read, and one to give the simulator: Claude Code, which has none, is handed it.
    let session = common::started_on(&core, CLAUDE);
    let given = said(&core, session, "mcp: xcode").await;
    assert_eq!(given, "xcodebuildmcp");
    let told = said(&core, session, "instructions").await;
    assert!(
        told.contains("Your `xcode` server already uses it"),
        "{told}"
    );
    core.device_stop(task_id(&core), IOS).await.expect("stops");
}

#[tokio::test]
async fn a_sessions_simulator_servers_are_those_of_the_claude_code_it_starts() {
    let fx = fixture();
    let kit = kit(&fx);
    let mut core = core_on(&fx, &kit).await;
    let other = AgentInfo {
        id: "other".into(),
        name: "Other".into(),
        models: vec![],
        model_default: None,
        account_models: std::collections::BTreeMap::new(),
        default_model: None,
        capabilities: Capabilities::default(),
        usage: None,
    };
    core.add_agent(other, Arc::new(swarmed_core::agent::FakeBackend::default()));
    let account = kit.tools.join("claude-work");
    core.account_add("work", CLAUDE, &account).expect("adds");
    std::fs::create_dir_all(&account).expect("test setup");
    for (file, name) in [
        (fx.paths.claude_config.clone(), "mains"),
        (account.join(".claude.json"), "works"),
    ] {
        let config = json!({ "mcpServers": { name: { "command": "xcodebuildmcp" } } });
        std::fs::write(file, config.to_string()).expect("writes");
    }
    let on_the_account = NewTaskOptions {
        account: AccountChoice::Named("work".into()),
        ..NewTaskOptions::default()
    };
    let task = core
        .task_new("demo", "two", on_the_account, &hooks::discard)
        .await
        .expect("test setup");
    core.device_open(task.id, IOS).await.expect("opens");

    let (given, left) = ("xcodebuildmcp", "none");
    for (agent, auth, mains, works) in [
        (None, Auth::Subscription, left, given),
        // With an API key the account's directory is not set: that Claude Code reads the main
        // account's files.
        (None, Auth::ApiKey("made-up".into()), given, left),
        // Another agent's sessions are on no account of Claude Code's, whatever their task is on.
        (Some("other"), Auth::Subscription, given, left),
    ] {
        let options = SessionOptions {
            agent: agent.map(String::from),
            ..SessionOptions::default()
        };
        let session = core.session_new("demo", "two", &options).expect("creates");
        core.session_start(session.id, auth).expect("starts");
        let has = (
            said(&core, session.id, "mcp: mains").await,
            said(&core, session.id, "mcp: works").await,
        );
        assert_eq!(has, (mains.to_string(), works.to_string()), "{agent:?}");
    }
    core.device_stop(task.id, IOS).await.expect("stops");
}

#[tokio::test]
async fn show_browser_with_a_device_starts_it_without_a_window_and_says_how_to_use_it() {
    let fx = fixture();
    let kit = kit(&fx);
    let _ends = EndsEmulators(kit.sdk.join("fake-state"));
    let core = Arc::new(core_on(&fx, &kit).await);
    let socket = core.serve_session_tools().expect("serves");
    let session = started(&core);

    let asked = json!({ "device": "ios", "url": "http://localhost:3000" });
    let (ok, answer) = tool(&socket, session, asked).await;
    assert!(ok, "{answer}");
    let udid = id_of(&core, IOS);
    assert!(
        answer.starts_with(
            "The task's iOS Simulator, demo/one (Swarmed), runs in a window of its own on the \
             user's screen; it is not brought forward for you."
        ),
        "{answer}"
    );
    assert!(
        answer.contains(&format!(
            "Its UDID: {udid}, in $SWARMED_IOS_DEVICE from your next turn on"
        )),
        "{answer}"
    );
    assert!(
        answer.contains(&format!("-destination id={udid}")),
        "{answer}"
    );
    assert!(answer.contains("Never `booted`"), "{answer}");
    // A window opened for an agent stays behind what the user is doing (`open -g`), and `url`
    // started no browser.
    let opened = std::fs::read_to_string(kit.tools.join("open-calls")).unwrap_or_default();
    for call in opened.lines() {
        let args: Vec<String> = serde_json::from_str(call).expect("JSON");
        assert!(
            args.contains(&"-g".to_string()),
            "brought forward: {args:?}"
        );
    }
    assert!(!core.browser_state(task_id(&core)).expect("reads").running);

    // Asked again, the same simulator, which the session's variables have by then.
    let (ok, answer) = tool(&socket, session, json!({ "device": "ios" })).await;
    assert!(ok, "{answer}");
    let also = format!("Its UDID: {udid}, also in $SWARMED_IOS_DEVICE.");
    assert!(answer.contains(&also), "{answer}");

    let (ok, answer) = {
        let _one = crate::devices::one_emulator_start().await;
        tool(&socket, session, json!({ "device": "android" })).await
    };
    assert!(ok, "{answer}");
    let serial = id_of(&core, ANDROID);
    assert!(
        answer.contains(&format!("Its serial: {serial}")),
        "{answer}"
    );
    assert!(answer.contains(&format!("`adb -s {serial} …`")), "{answer}");
    stop_both(&core).await;
}

#[tokio::test]
async fn show_browser_refuses_a_device_it_cannot_start_with_why() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = Arc::new(core_on(&fx, &kit).await);
    let socket = core.serve_session_tools().expect("serves");
    let session = started(&core);

    let (ok, answer) = tool(&socket, session, json!({ "device": "watchos" })).await;
    assert!(!ok, "{answer}");
    assert!(answer.contains("\"ios\""), "{answer}");

    let nothing = Settings {
        ios_device_type: String::new(),
        ..core.settings().expect("reads")
    };
    core.set_settings(&nothing).expect("saves");
    let (ok, answer) = tool(&socket, session, json!({ "device": "ios" })).await;
    assert!(!ok, "{answer}");
    assert!(answer.contains("pick one in Settings"), "{answer}");

    let options = NewTaskOptions {
        free_name: true,
        ..NewTaskOptions::default()
    };
    core.task_new(CHATS, "talk", options, &hooks::discard)
        .await
        .expect("makes a chat");
    let chatting = started_in(&core, CHATS, "talk");
    let (ok, answer) = tool(&socket, chatting, json!({ "device": "android" })).await;
    assert!(!ok, "{answer}");
    assert!(answer.contains("a chat has no device"), "{answer}");
    assert!(
        !kit.tools.join("xcrun-calls").exists(),
        "simctl was never asked"
    );
}

#[tokio::test]
async fn a_message_waiting_as_a_device_is_made_goes_to_an_agent_started_with_its_servers_and_guidance()
 {
    let fx = fixture();
    let kit = kit(&fx);
    let config = json!({ "mcpServers": {
        "xcode": { "command": "npx", "args": ["-y", "xcodebuildmcp@latest", "mcp"] },
    }});
    std::fs::write(&fx.paths.claude_config, config.to_string()).expect("writes");
    let core = core_on(&fx, &kit).await;
    let session = started(&core);
    assert_eq!(said(&core, session, "mcp: xcode").await, "none");
    let mut bus = core.subscribe();
    core.session_send(session, "slow").expect("sends");
    core.session_enqueue(session, "instructions")
        .expect("queues");

    // Made in the middle of the turn: the agent is not stopped before the turn is over.
    core.device_open(task_id(&core), IOS).await.expect("opens");
    let udid = id_of(&core, IOS);
    assert_eq!(core.running_sessions(), [session]);
    core.session_interrupt(session).expect("interrupts");
    turn(&mut bus, session).await;

    // The message that waited goes to an agent started again with everything a start works out
    // now: guidance that names the simulator and the server pointed at it, never what the
    // agent before was started with.
    let told = words(&turn(&mut bus, session).await);
    let named = format!("- iOS: the simulator `{udid}`, also in `SWARMED_IOS_DEVICE`.");
    assert!(told.contains(&named), "{told}");
    assert!(
        told.contains("Your `xcode` server already uses it"),
        "{told}"
    );
    assert_eq!(
        said(&core, session, "mcp: xcode").await,
        "npx -y xcodebuildmcp@latest mcp"
    );
    assert_eq!(said(&core, session, "env: SWARMED_IOS_DEVICE").await, udid);
    core.device_stop(task_id(&core), IOS).await.expect("stops");
}

#[tokio::test]
async fn a_device_made_by_another_swarmed_starts_the_sessions_here_again_at_the_next_look() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = core_on(&fx, &kit).await;
    let idle = started(&core);
    let busy = started(&core);
    let mut bus = core.subscribe();
    core.session_send(busy, "slow").expect("sends");
    core.session_enqueue(busy, "env: SWARMED_IOS_DEVICE")
        .expect("queues");

    // Another Swarmed, or the command line, makes the simulator: it starts only its own
    // sessions again.
    let elsewhere = another_core(&fx, &kit);
    elsewhere
        .device_open(task_id(&core), IOS)
        .await
        .expect("opens");
    let udid = id_of(&core, IOS);
    assert_eq!(core.running_sessions(), [idle, busy]);

    // This one hears of it at its next look: a session between turns is started again at
    // once, one in the middle of a turn once it is over, with the message that waited.
    core.devices_look().await.expect("looks");
    assert_eq!(core.running_sessions(), [busy]);
    core.session_interrupt(busy).expect("interrupts");
    turn(&mut bus, busy).await;
    assert_eq!(words(&turn(&mut bus, busy).await), udid);

    // Started with it, a session is left as it is.
    core.devices_look().await.expect("looks");
    assert_eq!(core.running_sessions(), [busy]);
    elsewhere
        .device_stop(task_id(&core), IOS)
        .await
        .expect("stops");
}

#[tokio::test]
async fn show_browser_says_a_device_made_elsewhere_is_new_to_a_session_started_before_it() {
    let fx = fixture();
    let kit = kit(&fx);
    let core = Arc::new(core_on(&fx, &kit).await);
    let socket = core.serve_session_tools().expect("serves");
    let session = started(&core);
    let elsewhere = another_core(&fx, &kit);
    elsewhere
        .device_open(task_id(&core), IOS)
        .await
        .expect("opens");
    let udid = id_of(&core, IOS);

    // Made before this call, but after the session started: not in its variables yet, and
    // the session is started again for it, here between turns at once.
    let (ok, answer) = tool(&socket, session, json!({ "device": "ios" })).await;
    assert!(ok, "{answer}");
    let later = format!("Its UDID: {udid}, in $SWARMED_IOS_DEVICE from your next turn on");
    assert!(answer.contains(&later), "{answer}");
    assert_eq!(core.running_sessions(), Vec::<i64>::new());

    core.session_start(session, Auth::Subscription)
        .expect("starts");
    assert_eq!(said(&core, session, "env: SWARMED_IOS_DEVICE").await, udid);
    let (ok, answer) = tool(&socket, session, json!({ "device": "ios" })).await;
    assert!(ok, "{answer}");
    let also = format!("Its UDID: {udid}, also in $SWARMED_IOS_DEVICE.");
    assert!(answer.contains(&also), "{answer}");
    assert_eq!(core.running_sessions(), [session]);
    core.device_stop(task_id(&core), IOS).await.expect("stops");
}
