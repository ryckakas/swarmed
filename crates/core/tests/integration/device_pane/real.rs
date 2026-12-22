//! The Device pane against a real emulator, which CI has not got: `SWARMED_REAL_AVD=<avd> cargo
//! test -p swarmed-core --test integration device_pane::real -- --ignored --nocapture`, with the
//! SDK `ANDROID_HOME` names, else Android Studio's, and the AVD from `ANDROID_AVD_HOME`, else the
//! user's. It boots a task's copy of that AVD in a data directory of its own, and says on stderr
//! what it measured: the pictures' size, how many come a second while the screen scrolls, how
//! long a key and a finger take to show, the CPU the emulator and this process take with the
//! pane shown, scrolling and hidden, what each hardware button, key and the wheel did, and that
//! it all stops. With `SWARMED_REAL_FRAMES` naming a folder, it writes the first picture there.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use swarmed_core::{
    AndroidDisplay, Core, DeviceEvent, DeviceKey, DeviceTouch, DeviceWheel, NewTaskOptions,
    Settings, Viewport, hooks,
};

use super::ANDROID;
use crate::common;

/// The pane as a window beside a conversation gives it, on a screen of two pixels a point.
const PANE: Viewport = Viewport {
    width: 360,
    height: 800,
    scale: 2.0,
};

/// How long each measure of the CPU lasts.
const WINDOW: Duration = Duration::from_secs(5);

/// One turn of the wheel, as fractions of the pane's picture, 800 points tall: 2, 10, 40 and
/// 100 points, from a trackpad's smallest to a mouse's notch.
const NOTCHES: [f64; 4] = [0.0025, 0.0125, 0.05, 0.125];

/// When each picture of the task came, and the latest one.
#[derive(Default)]
struct Seen {
    at: Vec<Instant>,
    last: Option<(u32, u32, String)>,
}

/// The emulator being checked.
struct Real {
    core: Core,
    task: i64,
    serial: String,
    adb: PathBuf,
    /// The emulator's processes.
    pids: Vec<u32>,
    seen: Arc<Mutex<Seen>>,
}

/// Ends the emulator if the check fails before it stops it: its console told to, then its
/// processes alone sent SIGTERM, never their group, where the first emulator keeps `netsimd`,
/// and SIGKILL only as a last resort, after which the discovery file it leaves is removed.
/// First, with `SWARMED_REAL_FRAMES` naming a folder, its log is kept there.
struct Ends(PathBuf, String, Vec<u32>, PathBuf);

impl Drop for Ends {
    fn drop(&mut self) {
        if let Some(folder) = std::env::var_os("SWARMED_REAL_FRAMES") {
            std::fs::copy(&self.3, Path::new(&folder).join("emulator.log")).ok();
        }
        if ended_within(&self.2, Duration::ZERO) {
            return;
        }
        run(&self.0, &["-s", &self.1, "emu", "kill"]);
        if ended_within(&self.2, Duration::from_secs(10)) {
            return;
        }
        signalled(&self.2, "-TERM");
        if ended_within(&self.2, Duration::from_secs(10)) {
            return;
        }
        signalled(&self.2, "-KILL");
        ended_within(&self.2, Duration::from_secs(5));
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let running = home.join("Library/Caches/TemporaryItems/avd/running");
        for pid in &self.2 {
            std::fs::remove_file(running.join(format!("pid_{pid}.ini"))).ok();
        }
    }
}

/// Whether none of `pids` is alive any more, waited for up to `limit`.
fn ended_within(pids: &[u32], limit: Duration) -> bool {
    let until = Instant::now() + limit;
    loop {
        if !pids.iter().any(|pid| alive(*pid)) {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Sends `signal` to each of `pids` still alive, and to it alone.
fn signalled(pids: &[u32], signal: &str) {
    for pid in pids.iter().filter(|pid| alive(**pid)) {
        Command::new("kill")
            .args([signal, &pid.to_string()])
            .status()
            .ok();
    }
}

#[tokio::test]
#[ignore = "starts a real Android emulator, which takes 6 to 7 GB: SWARMED_REAL_AVD names it"]
async fn a_real_emulator_is_drawn_in_the_pane_and_driven_from_it() {
    let Ok(avd) = std::env::var("SWARMED_REAL_AVD") else {
        return;
    };
    let fx = common::fixture();
    let sdk = sdk();
    let core = common::core_with_project(&fx).await;
    let settings = Settings {
        android_avd: avd,
        android_sdk: sdk.to_string_lossy().into_owned(),
        android_display: AndroidDisplay::Pane,
        ..Settings::default()
    };
    core.set_settings(&settings).expect("test setup");
    let task = core
        .task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup")
        .id;
    let booting = Instant::now();
    core.device_open(task, ANDROID).await.expect("boots");
    let mut state = core.device_state(task, ANDROID).expect("reads");
    while !state.ready && booting.elapsed() < Duration::from_secs(300) {
        tokio::time::sleep(Duration::from_secs(1)).await;
        state = core.device_state(task, ANDROID).expect("reads");
    }
    let serial = state.id.expect("a serial");
    let adb = sdk.join("platform-tools/adb");
    let pids = listening(&serial);
    let log = fx.paths.device(task).join("android").join("emulator.log");
    let _ends = Ends(adb.clone(), serial.clone(), pids.clone(), log);
    let booted = booting.elapsed().as_secs_f64();
    eprintln!("booted in {booted:.1} s, {serial}, processes {pids:?}");
    let real = Real {
        core,
        task,
        serial,
        adb,
        pids,
        seen: Arc::default(),
    };
    real.drawn().await;
    real.heard().await;
    real.measured().await;
    real.buttons().await;
    real.more_buttons().await;
    real.typing().await;
    real.notch().await;
    real.wheel().await;
    real.stopped().await;
}

impl Real {
    /// Shows the pane, and says the first picture's size and how long it took.
    async fn drawn(&self) {
        let frames = self.core.subscribe_devices();
        let seen = Arc::clone(&self.seen);
        let task = self.task;
        tokio::spawn(noting(frames, seen, task));
        let asked = Instant::now();
        self.core.device_show(self.task, PANE).await.expect("shown");
        let first = self.next_after(asked).await.expect("a first picture");
        let (width, height, data) = self.last();
        eprintln!(
            "first picture {width}x{height} in {} ms, asked to fit {}x{}",
            first.as_millis(),
            PANE.width * 2,
            PANE.height * 2
        );
        assert!(width <= PANE.width * 2 && height <= PANE.height * 2);
        assert!(
            width == PANE.width * 2 || height == PANE.height * 2,
            "fitted"
        );
        if let Some(folder) = std::env::var_os("SWARMED_REAL_FRAMES") {
            let jpeg = base64::engine::general_purpose::STANDARD
                .decode(data)
                .expect("base64");
            std::fs::write(Path::new(&folder).join("first.jpg"), jpeg).expect("writes");
        }
    }

    /// What the guest's input devices saw of a hardware button, a letter and text, sent from the
    /// pane.
    async fn heard(&self) {
        for key in ["GoHome", "GoBack", "a"] {
            let saw = self.guest_saw(|| self.press(key)).await;
            eprintln!("{key}: the guest saw {saw}");
        }
        let typed = || async {
            self.core.device_text(self.task, "ab").expect("types");
        };
        eprintln!("text ab: the guest saw {}", self.guest_saw(typed).await);
        let tapped = || self.tap(0.5, 0.5);
        eprintln!("a tap: the guest saw {}", self.guest_saw(tapped).await);
    }

    /// The key events the guest's input devices told of while `doing`.
    async fn guest_saw<F: Future<Output = ()>>(&self, doing: impl FnOnce() -> F) -> String {
        let said = self.guest_said(doing).await;
        let keys: Vec<&str> = said
            .lines()
            .filter(|line| line.contains("EV_KEY"))
            .map(str::trim)
            .collect();
        let moves = said.lines().filter(|line| line.contains("EV_ABS")).count();
        format!("{moves} finger events, keys: {}", keys.join("; "))
    }

    /// The CPU while shown and still, pictures a second and CPU while scrolling, and how long
    /// a key and a finger take to show.
    async fn measured(&self) {
        self.still().await;
        let (emulator, own) = self
            .cpu_over(async { tokio::time::sleep(WINDOW).await })
            .await;
        eprintln!("shown, still: emulator {emulator:.0}% CPU, this process {own:.0}%");
        // The apps' list, then scrolled up and down.
        self.swipe((0.5, 0.85), (0.5, 0.3)).await;
        self.still().await;
        let from = Instant::now();
        let (emulator, own) = self.cpu_over(self.scrolled_for(from)).await;
        let pictures = f64::from(u32::try_from(self.count_since(from)).expect("a count"));
        let rate = pictures / from.elapsed().as_secs_f64();
        eprintln!(
            "scrolling: {rate:.1} pictures a second, emulator {emulator:.0}% CPU, this process \
             {own:.0}%"
        );
        let mut keys = Vec::new();
        let mut fingers = Vec::new();
        for _ in 0..5 {
            self.still().await;
            keys.push(self.key_shown("GoHome").await);
            self.still().await;
            fingers.push(self.finger_shown().await);
        }
        eprintln!("a key to its picture: {keys:?} ms; a finger to its picture: {fingers:?} ms");
    }

    /// Swipes up and down until [`WINDOW`] after `from`.
    async fn scrolled_for(&self, from: Instant) {
        while from.elapsed() < WINDOW {
            self.swipe((0.5, 0.75), (0.5, 0.35)).await;
            self.swipe((0.5, 0.35), (0.5, 0.75)).await;
        }
    }

    /// Back and Home, sent from the pane, do what they say.
    async fn buttons(&self) {
        self.settings().await;
        assert!(self.focus().contains("settings"), "{}", self.focus());
        self.press("GoBack").await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert!(!self.focus().contains("settings"), "{}", self.focus());
        self.settings().await;
        self.press("GoHome").await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert!(self.focus().contains("launcher"), "{}", self.focus());
        eprintln!("GoBack and GoHome: worked");
    }

    /// Recent apps, Power and the volume, sent from the pane: what each did.
    async fn more_buttons(&self) {
        self.settings().await;
        self.press("AppSwitch").await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        eprintln!(
            "AppSwitch: the focus went from settings to {}",
            self.focus()
        );
        self.press("GoHome").await;
        let volume = self.volumes();
        self.press("AudioVolumeDown").await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        let down = self.volumes();
        self.press("AudioVolumeUp").await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        let up = self.volumes();
        eprintln!(
            "AudioVolumeDown: {}; AudioVolumeUp: {}",
            said_if(down != volume, "changed a volume", "changed none"),
            said_if(up != down, "changed a volume", "changed none"),
        );
        self.press("Power").await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        let off = self.wakefulness();
        self.press("Power").await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        let on = self.wakefulness();
        eprintln!("Power: the screen went {off}, then {on}");
        self.adb(&["shell", "wm", "dismiss-keyguard"]);
        tokio::time::sleep(Duration::from_secs(1)).await;
        self.press("GoHome").await;
    }

    /// The wheel over the settings' list: a short scroll opens nothing, a long one scrolls,
    /// one from an edge is not taken by gesture navigation, and one that slows to a stop, as a
    /// trackpad's momentum does, ends without a fling.
    async fn wheel(&self) {
        self.settings().await;
        let before = (self.focus(), self.ui());
        let short = DeviceWheel {
            x: 0.5,
            y: 0.4,
            dx: 0.0,
            dy: 0.005,
        };
        self.core.device_wheel(self.task, &short).expect("scrolls");
        tokio::time::sleep(Duration::from_secs(2)).await;
        let tapped = self.focus() != before.0;
        eprintln!(
            "a scroll shorter than a tap's slop: {}",
            said_if(tapped, "opened what was under it", "opened nothing")
        );
        self.turns(&DeviceWheel { dy: 0.03, ..short }, 10).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        let scrolled = self.ui() != before.1;
        eprintln!(
            "the wheel over the settings' list: {}, the focus {}",
            said_if(scrolled, "scrolled it", "did not scroll it"),
            self.focus()
        );
        self.edges().await;
        self.momentum().await;
        self.press("GoHome").await;
    }

    /// Scrolls from each edge inward, where gesture navigation (back on the sides, home at the
    /// bottom) and the notification shade (at the top) would take a finger pressed there.
    async fn edges(&self) {
        let edges = [
            ("right", (0.995, 0.5), (0.04, 0.0)),
            ("left", (0.005, 0.5), (-0.04, 0.0)),
            ("bottom", (0.5, 0.995), (0.0, 0.04)),
            ("top", (0.5, 0.005), (0.0, -0.04)),
        ];
        for (edge, (x, y), (dx, dy)) in edges {
            self.settings().await;
            self.turns(&DeviceWheel { x, y, dx, dy }, 8).await;
            tokio::time::sleep(Duration::from_secs(2)).await;
            let focus = self.focus();
            let taken = ["launcher", "notificationshade", "statusbar"]
                .iter()
                .any(|system| focus.contains(system));
            eprintln!(
                "a scroll from the {edge} edge: {} ({})",
                said_if(taken, "taken by the system", "left to the app"),
                focus.trim()
            );
            self.adb(&["shell", "cmd", "statusbar", "collapse"]);
        }
    }

    /// A scroll that slows to a stop, as a trackpad's momentum does, over a long list: how
    /// long the screen kept moving after the wheel's finger lifted, with the finger kept down
    /// all the way and with it lifted and pressed again on the way.
    async fn momentum(&self) {
        self.adb(&[
            "shell",
            "settings",
            "put",
            "global",
            "development_settings_enabled",
            "1",
        ]);
        self.slowing("kept down", 0.85, 0.02).await;
        self.slowing("pressed again", 0.5, 0.05).await;
    }

    /// One scroll slowing to a stop from `first` a turn, the pointer at `y`, said as `case`.
    async fn slowing(&self, case: &str, y: f64, first: f64) {
        self.adb(&[
            "shell",
            "am",
            "start",
            "-S",
            "-W",
            "-a",
            "android.settings.APPLICATION_DEVELOPMENT_SETTINGS",
        ]);
        tokio::time::sleep(Duration::from_secs(2)).await;
        self.still().await;
        let mut dy = first;
        while dy > 0.0005 {
            let turn = DeviceWheel {
                x: 0.5,
                y,
                dx: 0.0,
                dy,
            };
            self.turns(&turn, 1).await;
            dy *= 0.92;
        }
        let lifted = Instant::now() + Duration::from_millis(150);
        let named = case.replace(' ', "-");
        tokio::time::sleep(Duration::from_millis(450)).await;
        self.kept(&format!("momentum-{named}-early.jpg"));
        tokio::time::sleep(Duration::from_millis(2550)).await;
        self.kept(&format!("momentum-{named}-late.jpg"));
        let moving = self
            .moving_until()
            .filter(|last| *last > lifted)
            .map_or(0, |last| (last - lifted).as_millis());
        eprintln!(
            "a scroll slowing to a stop, the finger {case}: pictures kept coming {moving} ms \
             after the finger lifted"
        );
    }

    /// One turn of the wheel over an app on the home screen, of each of [`NOTCHES`] either way,
    /// opens nothing; one over the settings' list scrolls it once it goes past a tap's slop.
    async fn notch(&self) {
        self.press("GoHome").await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        let home = self.ui();
        kept_text("home-ui.xml", &home);
        let Some((name, x, y)) = self.app_icon(&home) else {
            eprintln!("a turn over an app: none found on the home screen; not checked");
            return;
        };
        for dy in NOTCHES.iter().flat_map(|dy| [*dy, -dy]) {
            self.press("GoHome").await;
            tokio::time::sleep(Duration::from_secs(1)).await;
            let turn = DeviceWheel { x, y, dx: 0.0, dy };
            let moved = self.one_turn(&turn, &format!("turn-{dy}-home")).await;
            let focus = self.focus();
            let opened = !["launcher", "notificationshade", "statusbar"]
                .iter()
                .any(|system| focus.contains(system));
            eprintln!(
                "one turn of {dy} over {name} at ({x:.2}, {y:.2}): {}, {moved} pictures ({})",
                said_if(opened, "OPENED IT", "opened nothing"),
                focus.trim()
            );
            self.adb(&["shell", "cmd", "statusbar", "collapse"]);
        }
        for dy in NOTCHES {
            self.settings().await;
            let turn = DeviceWheel {
                x: 0.5,
                y: 0.6,
                dx: 0.0,
                dy,
            };
            let moved = self.one_turn(&turn, &format!("turn-{dy}-list")).await;
            eprintln!(
                "one turn of {dy} over the settings' list: {moved} pictures ({})",
                self.focus().trim()
            );
        }
        self.press("GoHome").await;
    }

    /// What the guest's input devices told of while `doing`, as `getevent -lt` says it.
    async fn guest_said<F: Future<Output = ()>>(&self, doing: impl FnOnce() -> F) -> String {
        let watching = Command::new(&self.adb)
            .args(["-s", &self.serial, "shell", "getevent", "-lt"])
            .stdout(std::process::Stdio::piped())
            .spawn();
        let Ok(mut watching) = watching else {
            return "nothing: getevent did not start".to_string();
        };
        tokio::time::sleep(Duration::from_secs(1)).await;
        doing().await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        watching.kill().ok();
        let said = watching.wait_with_output().map(|said| said.stdout);
        String::from_utf8_lossy(&said.unwrap_or_default()).into_owned()
    }

    /// One turn of the wheel by itself, at rest before and after: how many pictures it moved
    /// the screen by, and what the guest saw, kept with a picture after it as `name`.
    async fn one_turn(&self, turn: &DeviceWheel, name: &str) -> usize {
        self.still().await;
        let since = Instant::now();
        let turned = || async {
            self.core.device_wheel(self.task, turn).expect("scrolls");
        };
        let said = self.guest_said(turned).await;
        kept_text(&format!("{name}-getevent.txt"), &said);
        self.kept(&format!("{name}.jpg"));
        self.count_since(since)
    }

    /// `count` turns of the wheel, a frame apart.
    async fn turns(&self, turn: &DeviceWheel, count: u8) {
        for _ in 0..count {
            self.core.device_wheel(self.task, turn).expect("scrolls");
            tokio::time::sleep(Duration::from_millis(16)).await;
        }
    }

    /// Text typed from the pane into the search field of the launcher's list of apps, tapped
    /// first.
    async fn typing(&self) {
        self.press("GoHome").await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        self.swipe((0.5, 0.85), (0.5, 0.3)).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        let Some((x, y)) = self.field() else {
            eprintln!("typing: the apps' search field was not found; not checked");
            return;
        };
        let (width, height) = self.panel();
        let (x, y) = (
            f64::from(x) / f64::from(width),
            f64::from(y) / f64::from(height),
        );
        self.tap(x, y).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        self.core.device_text(self.task, "wifi").expect("types");
        tokio::time::sleep(Duration::from_secs(2)).await;
        let ui = self.ui();
        let typed = ui.contains("text=\"wifi\"");
        self.kept("typed.jpg");
        kept_text("typed-ui.xml", &ui);
        eprintln!(
            "typing text: {}",
            said_if(typed, "worked", "did not reach the field")
        );
        self.keys().await;
        self.press("GoHome").await;
    }

    /// Keys pressed one by one into the field that has the focus: printable ones, Backspace,
    /// and Shift and Control held as keys of their own.
    async fn keys(&self) {
        for _ in 0..4 {
            self.press("Backspace").await;
        }
        for key in ["a", "A", "1"] {
            self.press(key).await;
        }
        self.held("Shift", "b").await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        let ui = self.ui();
        let typed = ui.contains("text=\"aA1B\"");
        if !typed {
            kept_text("keys-ui.xml", &ui);
        }
        let said = if ui.is_empty() {
            "the screen could not be read"
        } else {
            said_if(typed, "typed aA1B", "did not type aA1B")
        };
        eprintln!("Backspace, a, A, 1 and Shift with b: {said}");
        self.held("Control", "a").await;
        self.press("z").await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        let replaced = self.ui().contains("text=\"z\"");
        eprintln!(
            "Control with a, then z: {}",
            said_if(replaced, "selected all and replaced it", "did not")
        );
        self.held("Alt", "c").await;
        eprintln!("Alt with c: sent, its effect not checked");
    }

    /// Hidden, the CPU again; then stopped, nothing of it is left.
    async fn stopped(&self) {
        self.core.device_hide(self.task);
        tokio::time::sleep(Duration::from_secs(1)).await;
        let after = Instant::now();
        let (emulator, own) = self
            .cpu_over(async { tokio::time::sleep(WINDOW).await })
            .await;
        assert_eq!(self.count_since(after), 0, "no pictures while hidden");
        eprintln!("hidden: emulator {emulator:.0}% CPU, this process {own:.0}%");
        let stopping = Instant::now();
        self.core
            .device_stop(self.task, ANDROID)
            .await
            .expect("stops");
        let gone = self.pids.iter().all(|pid| !alive(*pid));
        eprintln!(
            "stopped in {:.1} s, its processes {}",
            stopping.elapsed().as_secs_f64(),
            if gone { "gone" } else { "still running" }
        );
        assert!(gone);
    }

    /// The settings, opened and given a moment.
    async fn settings(&self) {
        self.adb(&[
            "shell",
            "am",
            "start",
            "-S",
            "-W",
            "-a",
            "android.settings.SETTINGS",
        ]);
        tokio::time::sleep(Duration::from_secs(2)).await;
    }

    async fn swipe(&self, from: (f64, f64), to: (f64, f64)) {
        for step in 0..=10u8 {
            let along = f64::from(step) / 10.0;
            let (x, y) = (
                from.0 + (to.0 - from.0) * along,
                from.1 + (to.1 - from.1) * along,
            );
            self.touch(x, y, true);
            tokio::time::sleep(Duration::from_millis(16)).await;
        }
        self.touch(to.0, to.1, false);
    }

    async fn tap(&self, x: f64, y: f64) {
        self.touch(x, y, true);
        tokio::time::sleep(Duration::from_millis(60)).await;
        self.touch(x, y, false);
    }

    fn touch(&self, x: f64, y: f64, down: bool) {
        let finger = DeviceTouch { id: 0, x, y, down };
        self.core.device_touch(self.task, &finger).expect("touches");
    }

    async fn press(&self, key: &str) {
        let pressed = |down| DeviceKey {
            key: key.to_string(),
            down,
        };
        self.core
            .device_key(self.task, &pressed(true))
            .expect("presses");
        tokio::time::sleep(Duration::from_millis(60)).await;
        self.core
            .device_key(self.task, &pressed(false))
            .expect("lets go");
    }

    /// `key` pressed while `modifier` is held.
    async fn held(&self, modifier: &str, key: &str) {
        let held = |down| DeviceKey {
            key: modifier.to_string(),
            down,
        };
        self.core.device_key(self.task, &held(true)).expect("holds");
        self.press(key).await;
        self.core
            .device_key(self.task, &held(false))
            .expect("lets go");
    }

    /// Milliseconds from a key pressed to its first picture.
    async fn key_shown(&self, key: &str) -> u128 {
        let pressed = Instant::now();
        self.press(key).await;
        self.next_after(pressed)
            .await
            .map_or(u128::MAX, |took| took.as_millis())
    }

    /// Milliseconds from a finger opening the apps' list to its first picture.
    async fn finger_shown(&self) -> u128 {
        let touched = Instant::now();
        self.swipe((0.5, 0.85), (0.5, 0.3)).await;
        self.next_after(touched)
            .await
            .map_or(u128::MAX, |took| took.as_millis())
    }

    /// Waits until no picture has come for half a second.
    async fn still(&self) {
        let quiet = Duration::from_millis(500);
        while self.latest().is_some_and(|at| at.elapsed() < quiet) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// How long after `since` the next picture came, within two seconds.
    async fn next_after(&self, since: Instant) -> Option<Duration> {
        let mut came = self.latest().filter(|at| *at > since);
        while came.is_none() && since.elapsed() < Duration::from_secs(2) {
            tokio::time::sleep(Duration::from_millis(2)).await;
            came = self.latest().filter(|at| *at > since);
        }
        came.map(|at| at - since)
    }

    /// With `SWARMED_REAL_FRAMES` naming a folder, writes the latest picture there as `name`.
    fn kept(&self, name: &str) {
        let Some(folder) = std::env::var_os("SWARMED_REAL_FRAMES") else {
            return;
        };
        let (_, _, data) = self.last();
        let jpeg = base64::engine::general_purpose::STANDARD.decode(data);
        std::fs::write(Path::new(&folder).join(name), jpeg.expect("base64")).ok();
    }

    fn latest(&self) -> Option<Instant> {
        common_lock(&self.seen).at.last().copied()
    }

    /// When the last picture came that followed another within 150 ms: the screen moving, not
    /// the last one sent again sharp once still.
    fn moving_until(&self) -> Option<Instant> {
        let seen = common_lock(&self.seen);
        let close = seen
            .at
            .windows(2)
            .filter(|pair| pair[1] - pair[0] < Duration::from_millis(150));
        close.map(|pair| pair[1]).next_back()
    }

    fn count_since(&self, since: Instant) -> usize {
        common_lock(&self.seen)
            .at
            .iter()
            .filter(|at| **at > since)
            .count()
    }

    fn last(&self) -> (u32, u32, String) {
        common_lock(&self.seen).last.clone().expect("a picture")
    }

    /// The CPU, in percent of one core, that the emulator and this process take while `doing`.
    async fn cpu_over(&self, doing: impl Future<Output = ()>) -> (f64, f64) {
        let own = std::process::id();
        let before: f64 = self.pids.iter().map(|pid| cpu_seconds(*pid)).sum();
        let own_before = cpu_seconds(own);
        let from = Instant::now();
        doing.await;
        let took = from.elapsed().as_secs_f64();
        let after: f64 = self.pids.iter().map(|pid| cpu_seconds(*pid)).sum();
        let own_after = cpu_seconds(own);
        (
            (after - before) / took * 100.0,
            (own_after - own_before) / took * 100.0,
        )
    }

    fn adb(&self, args: &[&str]) -> String {
        let mut all = vec!["-s", self.serial.as_str()];
        all.extend_from_slice(args);
        run(&self.adb, &all)
    }

    /// The window that has the focus, as the window manager says.
    fn focus(&self) -> String {
        let windows = self.adb(&["shell", "dumpsys", "window"]);
        let focus = windows.lines().find(|line| line.contains("mCurrentFocus"));
        focus.unwrap_or_default().to_lowercase()
    }

    /// Every stream's volume, as the audio service says.
    fn volumes(&self) -> String {
        let audio = self.adb(&["shell", "dumpsys", "audio"]);
        let current = audio.lines().filter(|line| line.contains("Current:"));
        current.collect::<Vec<_>>().join("\n")
    }

    /// Whether the screen is awake, asleep or dozing, as the power service says.
    fn wakefulness(&self) -> String {
        let power = self.adb(&["shell", "dumpsys", "power"]);
        let line = power.lines().find(|line| line.contains("mWakefulness="));
        line.unwrap_or("mWakefulness=unknown").trim().to_string()
    }

    /// What the screen shows, as `uiautomator` dumps it, tried three times: it gives up on a
    /// screen that keeps moving.
    fn ui(&self) -> String {
        (0..3).find_map(|_| self.dumped()).unwrap_or_default()
    }

    /// What the screen shows, if `uiautomator` dumps it this time; a second later if not.
    fn dumped(&self) -> Option<String> {
        let file = "/data/local/tmp/swarmed-ui.xml";
        self.adb(&["shell", "rm", "-f", file]);
        self.adb(&["shell", "uiautomator", "dump", file]);
        let dumped = self.adb(&["shell", "cat", file]);
        let whole = dumped.contains("<hierarchy");
        if !whole {
            std::thread::sleep(Duration::from_secs(1));
        }
        whole.then_some(dumped)
    }

    /// The middle of the first text field on the screen, else of what says it searches, in the
    /// panel's pixels.
    fn field(&self) -> Option<(u32, u32)> {
        let ui = self.ui();
        let nodes = || ui.split('<');
        let field = nodes().find(|node| node.contains("EditText"));
        let node = field.or_else(|| nodes().find(|node| node.to_lowercase().contains("search")));
        let Some(node) = node else {
            kept_text("fieldless-ui.xml", &ui);
            return None;
        };
        middle(node)
    }

    /// The name of the first app the launcher shows on the home screen `ui`, and its middle as
    /// fractions of the panel.
    fn app_icon(&self, ui: &str) -> Option<(String, f64, f64)> {
        let icon = ui.split('<').find(|node| {
            // An app's icon is the launcher's text, with no id of its own: the date has one.
            node.contains("launcher")
                && node.contains("class=\"android.widget.TextView\"")
                && node.contains("clickable=\"true\"")
                && attribute(node, "resource-id") == Some("")
                && attribute(node, "content-desc").is_some_and(|name| !name.is_empty())
        })?;
        let name = attribute(icon, "content-desc")?.to_string();
        let (x, y) = middle(icon)?;
        let (width, height) = self.panel();
        Some((
            name,
            f64::from(x) / f64::from(width),
            f64::from(y) / f64::from(height),
        ))
    }

    /// The panel's size, as `wm size` says it.
    fn panel(&self) -> (u32, u32) {
        let said = self.adb(&["shell", "wm", "size"]);
        let size = said
            .rsplit(' ')
            .next()
            .unwrap_or_default()
            .trim()
            .to_string();
        let (width, height) = size.split_once('x').expect("a size");
        (
            width.parse().expect("a width"),
            height.parse().expect("a height"),
        )
    }
}

/// The value of `name` in a node `uiautomator` dumped.
fn attribute<'a>(node: &'a str, name: &str) -> Option<&'a str> {
    node.split(&format!(" {name}=\"")).nth(1)?.split('"').next()
}

/// The middle of a node `uiautomator` dumped, in the panel's pixels.
fn middle(node: &str) -> Option<(u32, u32)> {
    let numbers: Vec<u32> = attribute(node, "bounds")?
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse().ok())
        .collect();
    match numbers[..] {
        [left, top, right, bottom] => Some((left.midpoint(right), top.midpoint(bottom))),
        _ => None,
    }
}

/// Notes each picture of the task as it comes.
async fn noting(
    mut frames: tokio::sync::broadcast::Receiver<DeviceEvent>,
    seen: Arc<Mutex<Seen>>,
    task: i64,
) {
    while let Ok(event) = frames.recv().await {
        noted(&seen, event, task);
    }
}

fn noted(seen: &Mutex<Seen>, event: DeviceEvent, task: i64) {
    if let DeviceEvent::Frame {
        task_id,
        data,
        width,
        height,
    } = event
        && task_id == task
    {
        let mut seen = common_lock(seen);
        seen.at.push(Instant::now());
        seen.last = Some((width, height, data));
    }
}

/// With `SWARMED_REAL_FRAMES` naming a folder, writes `text` there as `name`.
fn kept_text(name: &str, text: &str) {
    if let Some(folder) = std::env::var_os("SWARMED_REAL_FRAMES") {
        std::fs::write(Path::new(&folder).join(name), text).ok();
    }
}

fn said_if<'a>(yes: bool, then: &'a str, otherwise: &'a str) -> &'a str {
    if yes { then } else { otherwise }
}

fn common_lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The SDK: `ANDROID_HOME`'s, else Android Studio's.
fn sdk() -> PathBuf {
    let named = std::env::var_os("ANDROID_HOME").map(PathBuf::from);
    let studio = || {
        let home = std::env::home_dir().expect("a home");
        home.join("Library/Android/sdk")
    };
    named.unwrap_or_else(studio)
}

/// The processes listening on the emulator's console port.
fn listening(serial: &str) -> Vec<u32> {
    let port = serial.trim_start_matches("emulator-");
    let found = Command::new("lsof")
        .args(["-nP", "-t", &format!("-iTCP:{port}"), "-sTCP:LISTEN"])
        .output()
        .expect("lsof runs");
    let said = String::from_utf8_lossy(&found.stdout);
    said.lines()
        .filter_map(|pid| pid.trim().parse().ok())
        .collect()
}

/// The CPU time `pid` has taken, in seconds; 0 once it is gone.
fn cpu_seconds(pid: u32) -> f64 {
    let said = Command::new("ps")
        .args(["-o", "time=", "-p", &pid.to_string()])
        .output()
        .expect("ps runs");
    let time = String::from_utf8_lossy(&said.stdout).trim().to_string();
    time.split(':')
        .filter_map(|part| part.parse::<f64>().ok())
        .fold(0.0, |total, part| total * 60.0 + part)
}

fn alive(pid: u32) -> bool {
    let said = Command::new("ps").args(["-p", &pid.to_string()]).output();
    said.is_ok_and(|said| said.status.success())
}

fn run(program: &Path, args: &[&str]) -> String {
    let said = Command::new(program).args(args).output().expect("runs");
    String::from_utf8_lossy(&said.stdout).into_owned()
}
