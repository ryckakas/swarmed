//! What the agents have of the task's devices (#716): variables naming them, their own
//! simulator servers pointed at the simulator, a section of Swarmed's guidance, and
//! `show_browser` with `device`.
//!
//! As for the browser (`browser/agents.rs`), no device tool of Swarmed's own: agents already
//! know `xcodebuild`, `simctl`, `adb` and their simulator servers, and only need to be told
//! which device is the task's, since each of those otherwise takes whichever is booted.
//!
//! - **Variables**, once the device is made: `SWARMED_IOS_DEVICE` holds the simulator's UDID,
//!   `ANDROID_SERIAL` the emulator's serial, which `adb` follows by itself. They come after the
//!   task's environment and the repository's secrets, in place of any of their names, so that
//!   nothing else names another device.
//! - **Started again for a new device.** Each Swarmed keeps, for each session it runs, the ids
//!   of the task's devices its agent was started with (`sessions.rs`). A device made, made
//!   again or moved to another port since, by this Swarmed, another or the command line, has
//!   the session started again between turns with everything a start works out anew, its
//!   variables, its servers and the guidance (`Core::restart_with_new_environment`): a waiting
//!   message goes to the agent started again, never to one that names the old device. The
//!   Swarmed that made it does so at once; every other, at its next look at the devices
//!   (`Core::devices_look`, every 30 seconds), and at once for a session whose agent calls
//!   `show_browser` with `device`.
//! - **Servers** (`servers.rs`): the user's own `XcodeBuildMCP` is given the simulator as its
//!   default. Claude Code is handed a pointed copy of its own under the same name, which takes
//!   the place of its own, as with the browser's servers; one the browser's step handed over
//!   already is not handed over twice. Its own defaults come before that one: the guidance
//!   says how to give it the task's simulator then.
//! - **Guidance**: a section only for a platform the settings pick a device for, so that users
//!   without mobile work pay nothing for it. It says where the user sees each device (the
//!   simulator in a window of its own; the emulator there or in the Device pane, as it runs or
//!   would start), names the device, or says that `show_browser` makes it, and says never to
//!   boot, create, erase or delete another, nor to use `booted`.
//! - **`show_browser` with `device`** starts the task's device without bringing its window
//!   forward (`Core::device_for_agent`): an agent's tools never take the focus from what the
//!   user is doing. An Android emulator without a window of its own (`android_display =
//!   "pane"`) is opened in the task's Device pane instead, as the browser's pane is for
//!   `show_browser` (`pane.rs`, [`super::DeviceEvent::Show`]). It answers with the device's id
//!   and how to use it, and refuses with the core's reason (nothing picked, a chat, past
//!   `max_devices`). An id other than the one the session's agent was started with, wherever it
//!   was made, is said to reach its variables only from its next turn on, when it is started
//!   again.

use std::collections::HashMap;

use serde_json::Value;

use super::{DeviceIds, DevicePlatform, DeviceState};
use super::{records, servers};
use crate::Core;
use crate::agents::CLAUDE;
use crate::error::{Error, Result};
use crate::mcp::McpServer;
use crate::paths::ClaudeDirs;
use crate::sessions::Session;
use crate::settings::{AndroidDisplay, Settings};
use crate::store::Task;

/// The variable an agent and its processes find the task's simulator's UDID in.
pub(crate) const IOS_ENV: &str = "SWARMED_IOS_DEVICE";

/// The variable they find the task's emulator's serial in: `adb`'s own, which it follows.
pub(crate) const ANDROID_ENV: &str = "ANDROID_SERIAL";

/// What a session's agent is told of the task's devices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgentDevices {
    /// The platforms the settings pick a device for, iOS first.
    pub(crate) picked: Vec<DevicePlatform>,
    /// The ids of the task's devices already made.
    pub(crate) ids: DeviceIds,
    /// The servers pointed at the simulator, by the names the agent knows them by.
    pub(crate) pointed: Vec<String>,
    /// Whether the agent has `show_browser`, which makes and starts a device.
    pub(crate) show: bool,
    /// Whether the task's Android emulator runs, or would start, in a window of its own rather
    /// than in the Device pane.
    pub(crate) android_windowed: bool,
}

/// The variables naming the task's devices already made.
pub(crate) fn env(ids: &DeviceIds) -> Vec<(String, String)> {
    let named = [(IOS_ENV, &ids.ios), (ANDROID_ENV, &ids.android)];
    named
        .into_iter()
        .filter_map(|(name, id)| Some((name.to_string(), id.clone()?)))
        .collect()
}

/// What every agent is told of the task's devices, in Swarmed's guidance; `None` when the
/// settings pick none.
pub(crate) fn instructions(devices: &AgentDevices) -> Option<String> {
    if devices.picked.is_empty() {
        return None;
    }
    let lines: Vec<String> = devices
        .picked
        .iter()
        .map(|platform| platform_line(*platform, devices))
        .collect();
    Some(format!(
        "# The task's devices

This task has a device of its own for each mobile platform the user picked{}. Build, install and \
test on it, and on no other: never boot, create, erase or delete another simulator or emulator, \
which may be another task's or the user's.

{}",
        seen(devices),
        lines.join("\n")
    ))
}

/// Where the user sees the task's devices while they run, as the guidance says it.
fn seen(devices: &AgentDevices) -> &'static str {
    let ios = devices.picked.contains(&DevicePlatform::Ios);
    let in_pane = devices.picked.contains(&DevicePlatform::Android) && !devices.android_windowed;
    match (ios, in_pane) {
        (_, false) => ", in a window of its own on the user's screen while it runs",
        (false, true) => {
            ", shown to the user in the Device pane beside the conversation while it runs, \
             without a window of its own"
        }
        (true, true) => {
            ": the simulator in a window of its own on the user's screen while it runs, the \
             emulator shown to the user in the Device pane beside the conversation, without a \
             window of its own"
        }
    }
}

/// The id of the task's device on `platform` among `ids`, if it is made.
fn id_on(ids: &DeviceIds, platform: DevicePlatform) -> Option<&str> {
    match platform {
        DevicePlatform::Ios => ids.ios.as_deref(),
        DevicePlatform::Android => ids.android.as_deref(),
    }
}

/// The guidance's line on the task's device for `platform`.
fn platform_line(platform: DevicePlatform, devices: &AgentDevices) -> String {
    let id = id_on(&devices.ids, platform);
    let asked = format!("`show_browser` with `device: \"{}\"`", platform.key());
    let (article, kind, word, unknown) = match platform {
        DevicePlatform::Ios => ("a", "simulator", "UDID", "<udid>"),
        DevicePlatform::Android => ("an", "emulator", "serial", "<serial>"),
    };
    let which = match id {
        Some(id) => format!("the {kind} `{id}`, {}.", in_variable(platform)),
        None if devices.show => format!(
            "{article} {kind} of the task's own, not made yet: {asked} makes and starts it, and \
             gives its {word}."
        ),
        None => format!(
            "{article} {kind} of the task's own, not made yet: the user makes it by starting it."
        ),
    };
    let pointed = match platform {
        DevicePlatform::Ios => servers_using(&devices.pointed),
        DevicePlatform::Android => String::new(),
    };
    let start = if id.is_some() && devices.show {
        format!(" If it is not running, {asked} starts it.")
    } else {
        String::new()
    };
    let usage = usage(platform, id.unwrap_or(unknown));
    format!("- {platform}: {which} {usage}{pointed}{start}")
}

/// Where else an agent finds the id of the task's device on `platform`.
fn in_variable(platform: DevicePlatform) -> String {
    match platform {
        DevicePlatform::Ios => format!("also in `{IOS_ENV}`"),
        DevicePlatform::Android => format!("also in `{ANDROID_ENV}`, which `adb` follows"),
    }
}

/// How to name the device `id` on `platform` to the tools that build for it and act on it.
fn usage(platform: DevicePlatform, id: &str) -> String {
    match platform {
        DevicePlatform::Ios => format!(
            "Name it wherever a simulator is chosen: `xcodebuild … -destination id={id}`, \
             `xcrun simctl <command> {id} …`, and the `udid` of a simulator tool. Never `booted` \
             with `simctl`, which takes whichever simulator is booted."
        ),
        DevicePlatform::Android => format!(
            "Name it wherever a device is chosen: `adb -s {id} …`, and the device of an emulator \
             tool."
        ),
    }
}

/// The guidance's words on the servers given the simulator as their default; nothing for none.
/// Their own defaults come before it (`servers.rs`): a simulator chosen with
/// `session_set_defaults`, or in the repository's file, which Swarmed does not read.
fn servers_using(pointed: &[String]) -> String {
    if pointed.is_empty() {
        return String::new();
    }
    let names: Vec<String> = pointed.iter().map(|name| format!("`{name}`")).collect();
    let one = names.len() == 1;
    format!(
        " Your {} server{} already use{} it where a call names no simulator, unless a call of \
         `session_set_defaults` or the repository's `.xcodebuildmcp/config.yaml` \
         (`.mobilebuildmcp/config.yaml` since its rename) chose another, which comes first: \
         then set this one with `session_set_defaults` and `simulatorId`, without `persist`, \
         which would write it into the repository.",
        names.join(" and "),
        if one { "" } else { "s" },
        if one { "s" } else { "" }
    )
}

/// The platforms the settings pick a device for, iOS first.
fn picked(settings: &Settings) -> Vec<DevicePlatform> {
    let ios = !settings.ios_device_type.trim().is_empty();
    let android = !settings.android_avd.trim().is_empty();
    [
        (DevicePlatform::Ios, ios),
        (DevicePlatform::Android, android),
    ]
    .into_iter()
    .filter_map(|(platform, on)| on.then_some(platform))
    .collect()
}

/// Whether a `show_browser` call asks for one of the task's devices rather than its browser.
pub(crate) fn asked(arguments: &Value) -> bool {
    match arguments.get("device") {
        None | Some(Value::Null) => false,
        Some(Value::String(device)) => !device.trim().is_empty(),
        Some(_) => true,
    }
}

/// The platform a `show_browser` call asks for, or why none.
fn platform_asked(arguments: &Value) -> Result<DevicePlatform> {
    let device = arguments.get("device").and_then(Value::as_str);
    let device = device.map_or_default(str::trim);
    DevicePlatform::ALL
        .into_iter()
        .find(|platform| device.eq_ignore_ascii_case(platform.key()))
        .ok_or_else(|| {
            Error::Peers(
                "`device` is \"ios\" for the task's iOS Simulator or \"android\" for its Android \
                 emulator, so nothing was started"
                    .to_string(),
            )
        })
}

impl Core {
    /// What the agent of `session`, in `task`, is told of the task's devices, with the
    /// simulator servers among `servers` pointed at its simulator once it is made. For Claude
    /// Code, its own such servers, read from its files in `claude`, are added to `servers`,
    /// pointed, to take the place of its own. `None` for a chat, which has no device.
    pub(crate) fn devices_for_agent(
        &self,
        (session, claude): (&Session, &ClaudeDirs),
        (task, settings): (&Task, &Settings),
        servers: &mut Vec<McpServer>,
    ) -> Option<AgentDevices> {
        if self.is_chat(task) {
            return None;
        }
        let ids = self.device_ids(task.id);
        let udid = ids.ios.as_deref();
        if let Some(udid) = udid.filter(|_| session.agent == CLAUDE) {
            self.claude_code_simulator_servers(claude, task, udid, servers);
        }
        let pointed = udid.map_or_else(Vec::new, |udid| servers::point_all(servers, udid));
        Some(AgentDevices {
            picked: picked(settings),
            ids,
            pointed,
            show: self.tool_server.is_some(),
            android_windowed: self.android_windowed(task.id, settings),
        })
    }

    /// Whether the task's emulator has a window of its own: as it was started while it runs,
    /// else as `settings` would start it, as [`DeviceState::windowed`] says.
    fn android_windowed(&self, task: i64, settings: &Settings) -> bool {
        let runs = records::running(&self.paths.data_dir, task, DevicePlatform::Android).is_some();
        let display = if runs {
            records::running_display(&self.paths, task)
        } else {
            settings.android_display
        };
        display == AndroidDisplay::Window
    }

    /// Adds to `servers` Claude Code's own servers for a session in `task` that would be given
    /// the simulator `udid`, read from its files in `claude`: those it starts without asking
    /// and its plugins'. One of a name `servers` has already, the browser's step's among them,
    /// is left.
    fn claude_code_simulator_servers(
        &self,
        claude: &ClaudeDirs,
        task: &Task,
        udid: &str,
        servers: &mut Vec<McpServer>,
    ) {
        let own = self.claude_code_own_servers(claude, task);
        let taken = |server: &McpServer| servers.iter().any(|known| known.name == server.name);
        let own: Vec<McpServer> = own
            .into_iter()
            .filter(|server| servers::pointed(server, udid).is_some() && !taken(server))
            .collect();
        servers.extend(own);
    }

    /// `show_browser` with `device`, called by session `from`'s agent: starts the task's device
    /// on that platform, making it first if it is not, without bringing its window forward, and
    /// says which it is and how to use it. An id other than the one the agent was started with
    /// is new to it, however long ago and wherever it was made: the session is started again
    /// with it once this turn is over, as the answer says.
    pub(crate) async fn device_show_for(&self, from: i64, arguments: &Value) -> Result<String> {
        let platform = platform_asked(arguments)?;
        let session = self.session(from)?;
        let task = self.task_of(&session)?;
        // Read before the start, which may start the session again between turns.
        let started = self.devices_started_with(from);
        let state = self.device_for_agent(task.id, platform).await?;
        if platform == DevicePlatform::Android && !state.windowed {
            // Without a window of its own, it is seen in the Device pane: opened for the user.
            self.pane_asked(task.id, from);
        }
        let new_to_it = started.is_some_and(|ids| id_on(&ids, platform) != state.id.as_deref());
        if new_to_it {
            self.restart_task_on_new_devices(task.id);
        }
        Ok(told(&state, new_to_it))
    }

    /// Starts the task's sessions that run here again, between turns, where their agents name
    /// other ids of its devices than it has now ([`Core::restart_with_new_environment`]).
    pub(crate) fn restart_task_on_new_devices(&self, task: i64) {
        self.restart_on_new_devices(|of| of == task);
    }

    /// Starts every session that runs here again, between turns, whose agent names other ids
    /// of its task's devices than the task has now: made, made again or moved since by another
    /// Swarmed or the command line, which start only their own sessions again.
    pub(crate) fn restart_all_on_new_devices(&self) {
        self.restart_on_new_devices(|_| true);
    }

    /// Starts each session that runs here in a task `of` takes again, between turns, whose
    /// agent names other ids of the task's devices than it has now. One already to be started
    /// again with them is left, as is a chat's.
    fn restart_on_new_devices(&self, of: impl Fn(i64) -> bool) {
        // Each task's devices read once, however many of its sessions run.
        let mut now: HashMap<i64, DeviceIds> = HashMap::new();
        let mut differ = |task: i64, known: &DeviceIds| {
            let ids = now.entry(task).or_insert_with(|| self.device_ids(task));
            known != ids
        };
        let stale: Vec<i64> = self
            .running_sessions()
            .into_iter()
            .filter_map(|id| Some((id, self.session(id).ok()?.task_id, self.devices_known(id)?)))
            .filter(|(_, task, known)| of(*task) && differ(*task, known))
            .map(|(id, _, _)| id)
            .collect();
        for id in stale {
            self.restart_with_new_environment(id);
        }
    }
}

/// What `show_browser` with `device` answers: which device runs, that its window is not brought
/// forward for the agent (it may open behind what the user is doing), its id and where else it
/// is, and how to build for it and act on it. `new_to_it` says the id is not the one the
/// session's agent was started with, whose variables then have it only once it starts again.
fn told(state: &DeviceState, new_to_it: bool) -> String {
    let id = state.id.as_deref().unwrap_or_default();
    let (kind, word, variable) = match state.platform {
        DevicePlatform::Ios => ("iOS Simulator", "UDID", IOS_ENV),
        DevicePlatform::Android => ("Android emulator", "serial", ANDROID_ENV),
    };
    let name = state
        .name
        .as_deref()
        .map_or_default(|name| format!(", {name},"));
    let booting = if state.ready {
        ""
    } else {
        " It is still booting."
    };
    let also = if new_to_it {
        format!(
            "in ${variable} from your next turn on: your session is started again with it once \
             this turn is over"
        )
    } else {
        format!("also in ${variable}")
    };
    let how = match state.platform {
        DevicePlatform::Ios => format!(
            "Build, install and test on it, and on no other: `xcodebuild … -destination \
             id={id}`, `xcrun simctl <command> {id} …` (install, launch, openurl, `io {id} \
             screenshot`), and the `udid` of a simulator tool. Never `booted` with `simctl`, \
             which takes whichever simulator is booted, and never boot, create, erase or delete \
             another simulator."
        ),
        DevicePlatform::Android => format!(
            "Build, install and test on it, and on no other: `adb -s {id} …` (install, shell, \
             logcat, `exec-out screencap -p`), and the device of an emulator tool; `adb` follows \
             ${ANDROID_ENV} by itself. Never start, create, wipe or delete another emulator."
        ),
    };
    let shown = if state.windowed {
        "runs in a window of its own on the user's screen; it is not brought forward for you"
    } else {
        "runs without a window, shown to the user in the Device pane beside the conversation"
    };
    format!("The task's {kind}{name} {shown}.{booting}\n\nIts {word}: {id}, {also}.\n\n{how}")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const UDID: &str = "6D1A0C4E-2B9F-4E36-9C7D-0A1B2C3D4E5F";

    fn devices(
        picked: Vec<DevicePlatform>,
        ios: Option<&str>,
        android: Option<&str>,
    ) -> AgentDevices {
        AgentDevices {
            picked,
            ids: DeviceIds {
                ios: ios.map(String::from),
                android: android.map(String::from),
            },
            pointed: vec![],
            show: true,
            android_windowed: false,
        }
    }

    #[test]
    fn the_variables_name_only_the_devices_made() {
        let ids = DeviceIds {
            ios: Some(UDID.into()),
            android: None,
        };
        assert_eq!(env(&ids), [(IOS_ENV.to_string(), UDID.to_string())]);
        let both = DeviceIds {
            android: Some("emulator-5554".into()),
            ..ids
        };
        let names: Vec<String> = env(&both).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, [IOS_ENV, ANDROID_ENV]);
        assert_eq!(env(&DeviceIds::default()), Vec::<(String, String)>::new());
    }

    #[test]
    fn nothing_is_said_of_devices_where_none_is_picked() {
        let made = devices(vec![], Some(UDID), Some("emulator-5554"));
        assert_eq!(instructions(&made), None);
    }

    #[test]
    fn the_guidance_names_each_device_picked_and_how_to_name_it_to_the_tools() {
        let mut both = devices(
            vec![DevicePlatform::Ios, DevicePlatform::Android],
            Some(UDID),
            Some("emulator-5556"),
        );
        both.pointed = vec!["xcode".into()];
        let said = instructions(&both).expect("said");
        assert!(said.starts_with("# The task's devices"), "{said}");
        assert!(
            said.contains("never boot, create, erase or delete another"),
            "{said}"
        );
        assert!(
            said.contains(&format!(
                "- iOS: the simulator `{UDID}`, also in `SWARMED_IOS_DEVICE`."
            )),
            "{said}"
        );
        assert!(said.contains(&format!("-destination id={UDID}")), "{said}");
        assert!(
            said.contains(&format!("`xcrun simctl <command> {UDID} …`")),
            "{said}"
        );
        assert!(said.contains("Never `booted` with `simctl`"), "{said}");
        assert!(
            said.contains(
                "Your `xcode` server already uses it where a call names no simulator, unless a \
                 call of `session_set_defaults` or the repository's `.xcodebuildmcp/config.yaml` \
                 (`.mobilebuildmcp/config.yaml` since its rename) chose another, which comes \
                 first: then set this one with `session_set_defaults` and `simulatorId`, without \
                 `persist`"
            ),
            "{said}"
        );
        both.pointed = vec!["xcode".into(), "mobile".into()];
        let said = instructions(&both).expect("said");
        assert!(
            said.contains("Your `xcode` and `mobile` servers already use it where"),
            "{said}"
        );
        assert!(
            said.contains(
                "- Android: the emulator `emulator-5556`, also in `ANDROID_SERIAL`, which `adb` \
                 follows."
            ),
            "{said}"
        );
        assert!(said.contains("`adb -s emulator-5556 …`"), "{said}");
        assert!(
            said.contains(
                "If it is not running, `show_browser` with `device: \"android\"` starts it."
            ),
            "{said}"
        );
    }

    #[test]
    fn the_guidance_says_where_the_user_sees_each_device() {
        let mut both = devices(
            vec![DevicePlatform::Ios, DevicePlatform::Android],
            None,
            None,
        );
        let said = instructions(&both).expect("said");
        assert!(
            said.contains(
                "picked: the simulator in a window of its own on the user's screen while it \
                 runs, the emulator shown to the user in the Device pane beside the \
                 conversation, without a window of its own."
            ),
            "{said}"
        );
        let android = devices(vec![DevicePlatform::Android], None, None);
        let said = instructions(&android).expect("said");
        assert!(
            said.contains(
                "picked, shown to the user in the Device pane beside the conversation while it \
                 runs, without a window of its own."
            ),
            "{said}"
        );
        both.android_windowed = true;
        let said = instructions(&both).expect("said");
        assert!(
            said.contains("picked, in a window of its own on the user's screen while it runs."),
            "{said}"
        );
        assert!(!said.contains("Device pane"), "{said}");
    }

    #[test]
    fn a_device_not_made_yet_is_made_by_show_browser_or_by_the_user() {
        let mut ios = devices(vec![DevicePlatform::Ios], None, Some("emulator-5554"));
        let said = instructions(&ios).expect("said");
        assert!(
            said.contains(
                "- iOS: a simulator of the task's own, not made yet: `show_browser` with `device: \
                 \"ios\"` makes and starts it, and gives its UDID."
            ),
            "{said}"
        );
        assert!(said.contains("-destination id=<udid>"), "{said}");
        // Android is not picked: its emulator, made before, is not spoken of.
        assert!(!said.contains("Android"), "{said}");
        ios.show = false;
        let said = instructions(&ios).expect("said");
        assert!(!said.contains("show_browser"), "{said}");
        assert!(said.contains("the user makes it by starting it"), "{said}");
    }

    #[test]
    fn show_browser_asks_for_a_device_only_by_naming_one() {
        assert!(!asked(&json!({ "url": "http://localhost:3000" })));
        assert!(!asked(&json!({ "device": null })));
        assert!(!asked(&json!({ "device": " " })));
        assert!(asked(&json!({ "device": "ios" })));
        assert!(asked(&json!({ "device": 1 })));
        let platform = |device: Value| platform_asked(&json!({ "device": device }));
        assert_eq!(platform(json!("ios")).ok(), Some(DevicePlatform::Ios));
        assert_eq!(
            platform(json!(" Android ")).ok(),
            Some(DevicePlatform::Android)
        );
        for wrong in [json!("watchos"), json!(1)] {
            let refused = platform(wrong).expect_err("refused").to_string();
            assert!(refused.contains("\"ios\""), "{refused}");
        }
    }

    #[test]
    fn the_answer_names_the_device_says_it_is_not_brought_forward_and_how_to_use_it() {
        let state = DeviceState {
            task_id: 1,
            platform: DevicePlatform::Ios,
            made: true,
            running: true,
            ready: true,
            id: Some(UDID.into()),
            name: Some("demo/one (Swarmed)".into()),
            windowed: true,
        };
        let said = told(&state, false);
        assert!(
            said.starts_with(
                "The task's iOS Simulator, demo/one (Swarmed), runs in a window of its own on \
                 the user's screen; it is not brought forward for you.\n\n"
            ),
            "{said}"
        );
        assert!(said.contains(&format!("Its UDID: {UDID}, also in $SWARMED_IOS_DEVICE.")));
        assert!(said.contains(&format!("-destination id={UDID}")), "{said}");
        assert!(said.contains("Never `booted`"), "{said}");
        let said = told(&state, true);
        assert!(
            said.contains("in $SWARMED_IOS_DEVICE from your next turn on"),
            "{said}"
        );

        let emulator = DeviceState {
            platform: DevicePlatform::Android,
            ready: false,
            id: Some("emulator-5554".into()),
            ..state
        };
        let said = told(&emulator, false);
        assert!(said.contains("The task's Android emulator, demo/one (Swarmed), runs"));
        assert!(said.contains("It is still booting."), "{said}");
        assert!(said.contains("Its serial: emulator-5554, also in $ANDROID_SERIAL."));
        assert!(said.contains("`adb -s emulator-5554 …`"), "{said}");
        let in_the_pane = DeviceState {
            windowed: false,
            ..emulator
        };
        let said = told(&in_the_pane, false);
        assert!(
            said.contains("runs without a window, shown to the user in the Device pane"),
            "{said}"
        );
    }
}
