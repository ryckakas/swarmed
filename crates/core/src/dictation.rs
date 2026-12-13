//! Dictation: what the user says into a message box, recognised on the Mac.
//!
//! The window asks for a run ([`Core::dictate_start`]) and the core starts the recogniser's
//! program, [`DICTATION_PROGRAM`], as a child. The child opens the microphone (with `cpal`),
//! recognises what it hears with Apple's Speech framework (the `speech` crate) and prints one
//! [`DictationEvent`] a line, as JSON: `listening`, then the whole transcript so far each time it
//! changes (its side of that, and the rules it hears by, are in `child.rs`). The parent reads
//! those lines on a thread of its own and hands each to the sink the run was started with; the
//! app sends them to the window that asked, and to no other. A line that cannot be read is passed
//! over. A child whose output ends without its own `ended`, neither stopped nor replaced, has
//! failed: its sink hears `failed`, with how it exited and nothing it printed, before `ended`.
//!
//! The listening runs in a process of its own so that what the framework does (a prompt it
//! waits on, a crash, a hang) costs that process alone, and the microphone goes off with it.
//! No window ever captures audio: the app refuses every webview the microphone, the camera and
//! the screen, so that an agent's view or an MCP app cannot reach a microphone the app may use.
//!
//! **A program of its own, for macOS 13.** The Speech framework's Swift bridge needs macOS 13 or
//! later; Swarmed does not. So the recogniser is a program apart (`crates/dictation`), the only
//! one built for macOS 13 and the only one that links Swift, which the app carries beside its
//! own executable: in `Contents/MacOS` in the bundle, in `target/<profile>` from the sources.
//! The core links no Swift. A front end names the program beside its executable
//! ([`Core::set_dictation_beside`]), and only on macOS 13 or later; elsewhere, or with the
//! program missing, dictation is not available, and the window offers none.
//!
//! **On the device only.** A language with no model on this Mac is refused (`no_local_model`),
//! never sent to Apple's servers: the child asks the recogniser whether it recognises on the
//! device before it listens, and every request it makes requires that.
//!
//! **Its own capture.** The child captures the microphone itself, input only, from the input
//! System Settings › Sound names as it opens it, and feeds the recogniser through an audio-buffer
//! task: the `speech` crate's live recognition captured with an engine spanning input and output,
//! which went deaf when a Bluetooth headset switched to its call profile as its microphone
//! opened. A microphone that fails, as a headset's does in that switch, or that stops giving
//! sound, is opened again within the same run, on the input named then
//! (`crates/dictation/src/heard/ear.rs`); a change of input while the old one still works is
//! followed by the next run.
//!
//! **What is heard stays here.** Audio goes from the microphone to the recogniser inside the
//! child and nowhere else: it is never written, logged, stored or passed on. The transcript goes
//! through a pipe to the sink of the run that asked, and only there; the child's stderr is
//! discarded, so nothing it or the framework prints is kept, and nothing here logs a line of
//! it. A `failed` event carries an error message, never words heard. What reaches an agent is
//! only what the user sends from the box, as typed text.
//!
//! **Asked on first use.** The permission for speech recognition is asked the first time a run
//! starts, never as Swarmed starts; macOS asks for the microphone when the child first opens
//! it. macOS asks on behalf of the app that started the child, Swarmed, with the reasons in the
//! app's `Info.plist`. Whether the microphone was refused cannot be read without `unsafe` code
//! (every way to ask is an Objective-C call the bindings mark `unsafe`), and macOS gives a
//! refused app silence, not an error: so the child tells it by what it captured. A run that
//! listened for a few seconds and got only silence says `silent`, which points at the
//! microphone's permission and the input in use; one that heard sound but recognised nothing
//! says the framework's error (that no speech was detected); one stopped sooner, as by a click
//! taken back, just ends. Only a refused speech recognition is said as `refused`. Apple's
//! recogniser also refuses whenever Dictation is off in System Settings, whatever was allowed:
//! told by the error's domain and code, never its words, that is `dictation_off`.
//!
//! **A run ends with the recogniser's session.** The recognition task says when it has finished,
//! successfully or not, and nothing after that. A pause in speech does not finish it: the
//! recogniser starts on a new utterance, and the child keeps what was said before the pause in
//! the transcript (`child/transcript.rs`). So a run goes on, listening, until it is stopped or
//! that session has ended, and ends then.
//!
//! **The microphone never outlives the run.** Stopping closes the child's stdin: it turns the
//! microphone off, ends the audio, waits [`child::LAST_WORDS`] at most for the last words,
//! prints them and goes. One
//! that has not gone within [`STOP_GRACE`] is killed. A Swarmed that goes closes that stdin too,
//! however it goes, so a child that listens goes with it. The child watches its stdin from the
//! start: one stopped while the system's permission prompt waits goes once the prompt is answered
//! or the 30 seconds the crate waits for it are up, without opening the microphone. The
//! app stops a run when the window it listens for goes or is put away
//! ([`Core::dictate_stop_for`]). One run at a time in a process: a new one ends the one before,
//! whose sink hears `ended` at once and nothing after, so a window never takes the end of an old
//! run for the end of its new one. Every run's sink hears `ended` exactly once, last.
//!
//! **No command.** There is no `swarmed dictate`: what dictation makes is draft text in a
//! message box, which only a window has. The `swarmed` command, and `cargo install swarmed`,
//! builds no Swift.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::{Core, lock};

pub mod child;

use child::{LANGUAGE_ARG, LANGUAGES_ARG};

/// The recogniser's program, which a front end carries beside its own executable.
pub const DICTATION_PROGRAM: &str = "swarmed-dictation";

/// The oldest macOS the recogniser's program runs on, as its `build.rs` builds it.
#[cfg(target_os = "macos")]
const OLDEST_MACOS: isize = 13;

/// How long a stopped child has to go by itself before it is killed.
const STOP_GRACE: Duration = Duration::from_secs(3);

// A stopped child gives up on the last words before the parent gives up on it.
const _: () = assert!(child::LAST_WORDS.as_millis() < STOP_GRACE.as_millis());

/// How often a stopped child is looked at until it has gone.
const LOOK_EVERY: Duration = Duration::from_millis(25);

/// How long the child may take to list the languages before it is killed and none are listed.
const LISTING_WAIT: Duration = Duration::from_secs(5);

/// What a child that went without saying it had ended failed with, before how it exited.
const CHILD_WENT: &str = "Dictation stopped unexpectedly";

/// What a dictation run says, in order: to its sink, and from the child as one JSON line each.
///
/// Stored nowhere: variants and fields may change with the window that reads them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DictationEvent {
    /// The microphone is on and the recogniser listens.
    Listening,
    /// The whole transcript of this run so far, pauses included: each replaces the one before.
    Text {
        /// What was heard, as the recogniser writes it.
        text: String,
    },
    /// The user refused what dictation needs; System Settings can allow it.
    Refused {
        /// What was refused.
        what: DictationPermission,
    },
    /// The language has no model on this Mac: it is refused, never sent to a server.
    NoLocalModel {
        /// The language asked for, as a BCP-47 id; empty for the system's, when even that is
        /// not known.
        language: String,
    },
    /// Dictation is not offered here: not on macOS 13 or later, without the recogniser's
    /// program, turned off in the settings, or the system's recogniser is unavailable.
    Unavailable,
    /// The recogniser refused because Dictation is off in System Settings › Keyboard: Apple's
    /// recogniser listens only with it on, whatever was allowed.
    DictationOff,
    /// The run listened for a few seconds and the microphone gave only silence, as macOS gives
    /// an app it refused the microphone.
    Silent,
    /// The run failed.
    Failed {
        /// An error message, never words heard.
        reason: String,
    },
    /// The run is over: always its last event, and said once.
    Ended,
}

/// What dictation needs the user's permission for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationPermission {
    /// The microphone.
    Microphone,
    /// Speech recognition.
    SpeechRecognition,
}

/// Where a run's events go, one at a time, on a thread of the run's own.
pub type DictationSink = Box<dyn FnMut(DictationEvent) + Send>;

/// Dictation as this process runs it: the program that listens, and the run going, if any.
#[derive(Debug)]
pub(crate) struct Dictation {
    /// The recogniser's program, which listens when started.
    program: Option<PathBuf>,
    /// The run going, until it has ended or was stopped.
    run: Arc<Mutex<Option<Running>>>,
    /// How long a stopped child has to go by itself: [`STOP_GRACE`], shorter in tests.
    grace: Duration,
    /// How long the child may take to list the languages: [`LISTING_WAIT`], shorter in tests.
    listing: Duration,
}

impl Default for Dictation {
    fn default() -> Self {
        Self {
            program: None,
            run: Arc::default(),
            grace: STOP_GRACE,
            listing: LISTING_WAIT,
        }
    }
}

/// A run's sink, which hears `ended` as it goes, however it goes.
struct Hearer(DictationSink);

impl Drop for Hearer {
    fn drop(&mut self) {
        (self.0)(DictationEvent::Ended);
    }
}

impl std::fmt::Debug for Hearer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Hearer")
    }
}

/// A run's sink, shared by the thread that reads the run and whoever ends it.
type Told = Arc<Mutex<Option<Hearer>>>;

/// Hands `event` to the sink, unless the run was ended meanwhile.
fn tell(told: &Told, event: DictationEvent) {
    if let Some(hearer) = lock(told).as_mut() {
        (hearer.0)(event);
    }
}

/// Tells the sink `ended`, which it hears nothing after.
fn end(told: &Told) {
    // Taken out first, so that the sink hears it with no lock held.
    let hearer = lock(told).take();
    drop(hearer);
}

/// A run going.
#[derive(Debug)]
struct Running {
    /// Who started it: for the app, the label of the window it types into.
    owner: String,
    /// The child's stdin, closed to stop it.
    stdin: Option<ChildStdin>,
    child: Arc<Mutex<Child>>,
    told: Told,
}

impl Running {
    /// Closes the child's stdin, which ends its audio, and kills it if it has not gone within
    /// `grace`, on a thread of its own so that whoever stops it never waits.
    fn stop(self, grace: Duration) {
        let Self { stdin, child, .. } = self;
        drop(stdin);
        let settling = move || {
            settle(&child, grace);
        };
        let thread = std::thread::Builder::new().name("dictation stop".to_string());
        // Without the thread, the child still goes by itself once its stdin has closed.
        thread.spawn(settling).ok();
    }
}

/// Whether `child` has gone, or goes within `limit`.
fn gone_within(child: &Mutex<Child>, limit: Duration) -> bool {
    let until = Instant::now() + limit;
    loop {
        if !matches!(lock(child).try_wait(), Ok(None)) {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

/// Waits up to `grace` for `child` to go, then kills it, and reaps it either way: how it exited,
/// where that can be known.
fn settle(child: &Mutex<Child>, grace: Duration) -> Option<ExitStatus> {
    let gone = gone_within(child, grace);
    let mut child = lock(child);
    if !gone {
        child.kill().ok();
    }
    child.wait().ok()
}

/// Hands what the child prints to the run's sink until it says it has ended or stops printing,
/// then takes the run off `slot` if it is still there, reaps the child, and tells the sink
/// `ended`: after `failed`, for a run nobody stopped or replaced that went without its `ended`.
fn follow(
    stdout: ChildStdout,
    told: &Told,
    child: &Arc<Mutex<Child>>,
    slot: &Mutex<Option<Running>>,
    grace: Duration,
) {
    let said_ended = hand_on(stdout, told);
    let finished = lock(slot).take_if(|running| Arc::ptr_eq(&running.child, child));
    if finished.is_none() || said_ended {
        end(told);
        settle(child, grace);
        return;
    }
    drop(finished);
    // How it exited, and never what it printed: that may be words heard.
    let how = settle(child, grace).map_or_else(String::new, |status| format!(" ({status})"));
    let reason = format!("{CHILD_WENT}{how}.");
    tell(told, DictationEvent::Failed { reason });
    end(told);
}

/// Hands each event the child prints to the sink, up to its `ended`; says whether that came.
fn hand_on(stdout: ChildStdout, told: &Told) -> bool {
    for line in BufReader::new(stdout).split(b'\n') {
        let Ok(line) = line else { break };
        // A line that is not an event this version knows, or not an event at all, is passed
        // over.
        let Ok(event) = serde_json::from_slice::<DictationEvent>(&line) else {
            continue;
        };
        if event == DictationEvent::Ended {
            return true;
        }
        tell(told, event);
    }
    false
}

/// Whether this Mac runs the recogniser's program: macOS 13 or later.
#[cfg(target_os = "macos")]
fn recognises_here() -> bool {
    use objc2_foundation::{NSOperatingSystemVersion, NSProcessInfo};
    let oldest = NSOperatingSystemVersion {
        majorVersion: OLDEST_MACOS,
        minorVersion: 0,
        patchVersion: 0,
    };
    NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(oldest)
}

/// Nothing but a Mac runs the recogniser.
#[cfg(not(target_os = "macos"))]
fn recognises_here() -> bool {
    false
}

impl Core {
    /// Lets the window dictate through the recogniser's program beside `executable`, the front
    /// end's own, on macOS 13 or later; elsewhere dictation stays unavailable. The command line
    /// never does: dictation makes draft text, which only a window has.
    pub fn set_dictation_beside(&mut self, executable: &Path) {
        if !recognises_here() {
            return;
        }
        if let Some(folder) = executable.parent() {
            self.dictation.program = Some(folder.join(DICTATION_PROGRAM));
        }
    }

    /// Lets the window dictate through `program`, which speaks as the recogniser's program does
    /// (`child.rs`), whatever the system: whether it can run here is the caller's to know.
    pub fn set_dictation_program(&mut self, program: PathBuf) {
        self.dictation.program = Some(program);
    }

    /// Whether this front end can dictate: it named a program to listen through, which is
    /// there. Starts nothing; the settings may still turn it off.
    #[must_use]
    pub fn dictation_available(&self) -> bool {
        self.listener().is_some()
    }

    /// The program to listen through, if one was named and is there.
    fn listener(&self) -> Option<&Path> {
        self.dictation.program.as_deref().filter(|at| at.is_file())
    }

    /// The languages dictation can listen for on this Mac, as BCP-47 ids: those with a model on
    /// the device. None where dictation is not available, or the list cannot be read within a
    /// few seconds, after which the child is killed.
    pub fn dictation_languages(&self) -> crate::Result<Vec<String>> {
        let Some(program) = self.listener() else {
            return Ok(Vec::new());
        };
        let mut child = Command::new(program)
            .arg(LANGUAGES_ARG)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        // Read once it has gone: the list is far smaller than what a pipe holds.
        let stdout = child.stdout.take();
        let child = Mutex::new(child);
        let gone = gone_within(&child, self.dictation.listing);
        // Killed if it has not gone, and reaped either way.
        settle(&child, Duration::ZERO);
        if !gone {
            return Ok(Vec::new());
        }
        let mut listed = Vec::new();
        if let Some(mut stdout) = stdout {
            stdout.read_to_end(&mut listed)?;
        }
        Ok(serde_json::from_slice(&listed).unwrap_or_default())
    }

    /// Starts listening for what the user says, in the language the settings name, for `owner`
    /// (the window that asked), ending any run going first, whose sink hears `ended` at once.
    /// Each event of the run goes to `sink`, on a thread of the run's own, and `ended` last,
    /// once; a run that cannot start says why, and ends. Never waits on the child, and spawns
    /// nothing with Tokio: the window calls it from its main thread.
    pub fn dictate_start(&self, owner: &str, sink: DictationSink) {
        let told: Told = Arc::new(Mutex::new(Some(Hearer(sink))));
        // Held until the new run is in place: two windows starting at once each end the other's.
        let mut slot = lock(&self.dictation.run);
        if let Some(before) = slot.take() {
            end(&before.told);
            before.stop(self.dictation.grace);
        }
        match self.dictation_child() {
            Ok((child, stdout)) => *slot = self.dictation_follow(owner, (child, stdout), told),
            Err(event) => tell(&told, event),
        }
    }

    /// Stops the run going, if one is: the child ends its audio, the last words reach the sink,
    /// then `ended`. Returns at once.
    pub fn dictate_stop(&self) {
        let running = lock(&self.dictation.run).take();
        if let Some(running) = running {
            running.stop(self.dictation.grace);
        }
    }

    /// Stops the run going if `owner` started it, as [`Core::dictate_stop`] does: the window
    /// that asked for it went, or was put away, and the microphone goes off with it.
    pub fn dictate_stop_for(&self, owner: &str) {
        let running = lock(&self.dictation.run).take_if(|running| running.owner == owner);
        if let Some(running) = running {
            running.stop(self.dictation.grace);
        }
    }

    /// Follows the run of `child` on a thread of its own, and returns it to be kept as the run
    /// going; or, if that thread cannot start, stops it and returns nothing.
    fn dictation_follow(
        &self,
        owner: &str,
        (mut child, stdout): (Child, ChildStdout),
        told: Told,
    ) -> Option<Running> {
        let stdin = child.stdin.take();
        let child = Arc::new(Mutex::new(child));
        let running = Running {
            owner: owner.to_string(),
            stdin,
            child: Arc::clone(&child),
            told: Arc::clone(&told),
        };
        let (run, grace) = (Arc::clone(&self.dictation.run), self.dictation.grace);
        let reading = move || follow(stdout, &told, &child, &run, grace);
        let thread = std::thread::Builder::new().name("dictation".to_string());
        match thread.spawn(reading) {
            Ok(_) => Some(running),
            Err(error) => {
                tell(&running.told, failed(&error));
                end(&running.told);
                running.stop(grace);
                None
            }
        }
    }

    /// The child that listens, started, and its stdout; else what to tell the sink instead.
    fn dictation_child(&self) -> Result<(Child, ChildStdout), DictationEvent> {
        let program = self.listener().ok_or(DictationEvent::Unavailable)?;
        let settings = self.settings().map_err(|error| failed(&error))?;
        if !settings.voice_input {
            return Err(DictationEvent::Unavailable);
        }
        let mut command = Command::new(program);
        // One argument each, never through a shell: the value is the user's own text.
        if !settings.voice_language.is_empty() {
            command.args([LANGUAGE_ARG, &settings.voice_language]);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| failed(&error))?;
        if let Some(stdout) = child.stdout.take() {
            return Ok((child, stdout));
        }
        child.kill().ok();
        child.wait().ok();
        Err(failed(&"the dictation child has no output"))
    }
}

/// A run that failed because of `error`.
fn failed(error: &dyn std::fmt::Display) -> DictationEvent {
    DictationEvent::Failed {
        reason: format!("Dictation could not start: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, Receiver};

    use super::*;
    use crate::{Paths, Settings};

    /// Longer than any of these runs takes, and short enough for a test that fails to say so.
    const WAIT: Duration = Duration::from_secs(10);

    /// The window the runs are started for.
    const WINDOW: &str = "main";

    fn core() -> (tempfile::TempDir, Core) {
        let dir = tempfile::tempdir().expect("temp dir");
        let at = dir.path();
        let paths = Paths {
            data_dir: at.join("data"),
            worktrees_root: at.join("worktrees"),
            claude_config: at.join("claude.json"),
            codex_config: at.join("codex.toml"),
            opencode_config_dir: at.join("opencode"),
            grok_config: at.join("grok/config.toml"),
            cursor_mcp: at.join("cursor/mcp.json"),
            chrome_caches: None,
        };
        let backend = Arc::new(crate::agent::FakeBackend::default());
        let mut core = Core::with_backend(paths, backend).expect("opens");
        core.dictation.grace = Duration::from_millis(300);
        core.dictation.listing = Duration::from_millis(300);
        (dir, core)
    }

    /// A stand-in for the dictation child that runs `script`, written by a child process: one
    /// this process held open would be "Text file busy" to a test starting it on Linux.
    fn stand_in(core: &mut Core, dir: &Path, script: &str) {
        let (source, program) = (dir.join("source"), dir.join("listener"));
        std::fs::write(&source, format!("#!/bin/sh\n{script}\n")).expect("written");
        let installed = Command::new("install")
            .args(["-m", "755"])
            .arg(&source)
            .arg(&program)
            .status()
            .expect("installs");
        assert!(installed.success());
        core.set_dictation_program(program);
    }

    /// A sink that passes what it hears on, and what it hears through.
    fn sink() -> (DictationSink, Receiver<DictationEvent>) {
        let (sender, heard) = mpsc::channel();
        let sink = Box::new(move |event| {
            sender.send(event).ok();
        });
        (sink, heard)
    }

    /// Everything `heard` hears up to `ended`, which must come; and nothing after it.
    fn until_ended(heard: &Receiver<DictationEvent>) -> Vec<DictationEvent> {
        let mut events = Vec::new();
        while events.last() != Some(&DictationEvent::Ended) {
            events.push(heard.recv_timeout(WAIT).expect("ended comes"));
        }
        // `ended` is the last: the sink is gone with it.
        assert!(heard.recv_timeout(Duration::from_millis(200)).is_err());
        events
    }

    fn text(text: &str) -> DictationEvent {
        DictationEvent::Text { text: text.into() }
    }

    /// One JSON line of `event`, as a shell prints it.
    fn printed(event: &str) -> String {
        format!("printf '%s\\n' '{event}'")
    }

    #[test]
    fn every_event_reads_and_writes_as_the_window_expects() {
        let shapes = [
            (DictationEvent::Listening, r#"{"kind":"listening"}"#),
            (text("Hi there"), r#"{"kind":"text","text":"Hi there"}"#),
            (
                DictationEvent::Refused {
                    what: DictationPermission::Microphone,
                },
                r#"{"kind":"refused","what":"microphone"}"#,
            ),
            (
                DictationEvent::Refused {
                    what: DictationPermission::SpeechRecognition,
                },
                r#"{"kind":"refused","what":"speech_recognition"}"#,
            ),
            (
                DictationEvent::NoLocalModel {
                    language: "xx".into(),
                },
                r#"{"kind":"no_local_model","language":"xx"}"#,
            ),
            (DictationEvent::Unavailable, r#"{"kind":"unavailable"}"#),
            (DictationEvent::DictationOff, r#"{"kind":"dictation_off"}"#),
            (DictationEvent::Silent, r#"{"kind":"silent"}"#),
            (
                DictationEvent::Failed {
                    reason: "no input".into(),
                },
                r#"{"kind":"failed","reason":"no input"}"#,
            ),
            (DictationEvent::Ended, r#"{"kind":"ended"}"#),
        ];
        for (event, json) in shapes {
            assert_eq!(serde_json::to_string(&event).expect("writes"), json);
            let read: DictationEvent = serde_json::from_str(json).expect("reads");
            assert_eq!(read, event);
        }
    }

    #[test]
    fn events_arrive_in_order_and_what_cannot_be_read_is_passed_over() {
        let (dir, mut core) = core();
        let script = [
            printed(r#"{"kind":"listening"}"#),
            "echo 'not an event'".to_string(),
            printed(r#"{"kind":"text","text":"Hello"}"#),
            printed(r#"{"kind":"newer","text":"Hello"}"#),
            "printf '\\377\\376\\n'".to_string(),
            printed(r#"{"kind":"text","text":"Hello world"}"#),
            printed(r#"{"kind":"ended"}"#),
            // Nothing after `ended` reaches the window.
            printed(r#"{"kind":"text","text":"too late"}"#),
        ];
        stand_in(&mut core, dir.path(), &script.join("\n"));
        let (sink, heard) = sink();
        core.dictate_start(WINDOW, sink);
        let events = until_ended(&heard);
        assert_eq!(
            events,
            [
                DictationEvent::Listening,
                text("Hello"),
                text("Hello world"),
                DictationEvent::Ended
            ]
        );
    }

    #[test]
    fn a_child_that_goes_without_its_end_has_failed_and_says_nothing_it_printed() {
        let (dir, mut core) = core();
        let script = [
            printed(r#"{"kind":"listening"}"#),
            "echo 'secret words'".to_string(),
            "exit 3".to_string(),
        ];
        stand_in(&mut core, dir.path(), &script.join("\n"));
        let (talking, heard) = sink();
        core.dictate_start(WINDOW, talking);
        let events = until_ended(&heard);
        let reason = match events.as_slice() {
            [
                DictationEvent::Listening,
                DictationEvent::Failed { reason },
                DictationEvent::Ended,
            ] => reason,
            other => panic!("{other:?}"),
        };
        assert!(reason.starts_with(CHILD_WENT), "{reason}");
        assert!(reason.contains('3'), "{reason}");
        assert!(!reason.contains("secret"), "{reason}");

        // Without a word at all, the same.
        stand_in(&mut core, dir.path(), "exit 3");
        let (silent, heard) = sink();
        core.dictate_start(WINDOW, silent);
        let events = until_ended(&heard);
        assert!(
            matches!(
                events.as_slice(),
                [DictationEvent::Failed { .. }, DictationEvent::Ended]
            ),
            "{events:?}"
        );
    }

    #[test]
    fn stopping_closes_the_input_of_the_child_and_its_last_words_come_before_the_end() {
        let (dir, mut core) = core();
        let script = [
            printed(r#"{"kind":"listening"}"#),
            "cat > /dev/null".to_string(),
            printed(r#"{"kind":"text","text":"last words"}"#),
            printed(r#"{"kind":"ended"}"#),
        ];
        stand_in(&mut core, dir.path(), &script.join("\n"));
        let (sink, heard) = sink();
        core.dictate_start(WINDOW, sink);
        let listening = heard.recv_timeout(WAIT).expect("listens");
        assert_eq!(listening, DictationEvent::Listening);
        core.dictate_stop();
        let events = until_ended(&heard);
        assert_eq!(events, [text("last words"), DictationEvent::Ended]);
        // Stopping again, with nothing going, does nothing.
        core.dictate_stop();
    }

    #[test]
    fn a_child_that_will_not_stop_is_killed() {
        let (dir, mut core) = core();
        // `exec`, so that the process killed is the one holding the pipe.
        let script = [
            printed(r#"{"kind":"listening"}"#),
            "exec sleep 600".to_string(),
        ];
        stand_in(&mut core, dir.path(), &script.join("\n"));
        let (sink, heard) = sink();
        core.dictate_start(WINDOW, sink);
        assert_eq!(heard.recv_timeout(WAIT), Ok(DictationEvent::Listening));
        let stopped = Instant::now();
        core.dictate_stop();
        assert_eq!(until_ended(&heard), [DictationEvent::Ended]);
        assert!(stopped.elapsed() < WAIT);
    }

    #[test]
    fn a_second_run_ends_the_first_at_once() {
        let (dir, mut core) = core();
        let script = [
            printed(r#"{"kind":"listening"}"#),
            "cat > /dev/null".to_string(),
            printed(r#"{"kind":"text","text":"from the first"}"#),
        ];
        stand_in(&mut core, dir.path(), &script.join("\n"));
        let (first, first_heard) = sink();
        core.dictate_start(WINDOW, first);
        assert_eq!(
            first_heard.recv_timeout(WAIT),
            Ok(DictationEvent::Listening)
        );
        let (second, second_heard) = sink();
        core.dictate_start(WINDOW, second);
        // Ended before the second run said anything, and nothing of the first after that.
        assert_eq!(until_ended(&first_heard), [DictationEvent::Ended]);
        assert_eq!(
            second_heard.recv_timeout(WAIT),
            Ok(DictationEvent::Listening)
        );
        core.dictate_stop();
        let events = until_ended(&second_heard);
        assert_eq!(events, [text("from the first"), DictationEvent::Ended]);
    }

    #[test]
    fn a_window_that_goes_stops_only_its_own_run() {
        let (dir, mut core) = core();
        let script = [
            printed(r#"{"kind":"listening"}"#),
            "cat > /dev/null".to_string(),
            printed(r#"{"kind":"text","text":"last words"}"#),
        ];
        stand_in(&mut core, dir.path(), &script.join("\n"));
        let (sink, heard) = sink();
        core.dictate_start("session-7", sink);
        assert_eq!(heard.recv_timeout(WAIT), Ok(DictationEvent::Listening));
        // Another window going leaves this run be.
        core.dictate_stop_for(WINDOW);
        assert!(heard.recv_timeout(Duration::from_millis(200)).is_err());
        core.dictate_stop_for("session-7");
        let events = until_ended(&heard);
        assert_eq!(events, [text("last words"), DictationEvent::Ended]);
    }

    #[test]
    fn without_a_program_or_with_voice_input_off_a_run_is_unavailable() {
        let (dir, mut core) = core();
        let unavailable = [DictationEvent::Unavailable, DictationEvent::Ended];
        let (sink_one, heard) = sink();
        core.dictate_start(WINDOW, sink_one);
        assert_eq!(until_ended(&heard), unavailable);
        assert!(!core.dictation_available());
        assert_eq!(
            core.dictation_languages().expect("lists"),
            Vec::<String>::new()
        );

        // Named, but not there, as in a build that left the program out: nothing is started.
        core.set_dictation_program(dir.path().join("missing"));
        assert!(!core.dictation_available());
        assert_eq!(
            core.dictation_languages().expect("lists"),
            Vec::<String>::new()
        );
        let (sink_missing, heard) = sink();
        core.dictate_start(WINDOW, sink_missing);
        assert_eq!(until_ended(&heard), unavailable);

        // The program would listen, but the user turned voice input off: it is not started.
        stand_in(&mut core, dir.path(), &printed(r#"{"kind":"listening"}"#));
        let off = Settings {
            voice_input: false,
            ..Settings::default()
        };
        core.set_settings(&off).expect("saves");
        let (sink_two, heard) = sink();
        core.dictate_start(WINDOW, sink_two);
        assert_eq!(until_ended(&heard), unavailable);
        // Voice input off still leaves dictation available: the settings say whether to offer it.
        assert!(core.dictation_available());
    }

    #[test]
    fn the_program_beside_the_front_end_is_named_only_on_a_mac_that_runs_it() {
        let (dir, mut core) = core();
        core.set_dictation_beside(&dir.path().join("swarmed-app"));
        let beside = dir.path().join(DICTATION_PROGRAM);
        let named = recognises_here().then(|| beside.clone());
        assert_eq!(core.dictation.program, named);
        // Not built yet: not available, wherever it is.
        assert!(!core.dictation_available());

        std::fs::write(&beside, "").expect("written");
        assert_eq!(core.dictation_available(), recognises_here());
    }

    /// Off a Mac nothing recognises; on one, the version decides, which no test can choose.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn nothing_but_a_mac_recognises() {
        assert!(!recognises_here());
    }

    #[test]
    fn the_child_is_told_the_language_the_settings_name() {
        let (dir, mut core) = core();
        let echoed = r#"printf '{"kind":"text","text":"%s"}\n{"kind":"ended"}\n' "$*""#;
        stand_in(&mut core, dir.path(), echoed);
        let (sink_one, heard) = sink();
        core.dictate_start(WINDOW, sink_one);
        // Without a language named, it is given no argument at all.
        let events = until_ended(&heard);
        assert_eq!(events, [text(""), DictationEvent::Ended]);

        let swedish = Settings {
            voice_language: " sv-SE ".into(),
            ..Settings::default()
        };
        core.set_settings(&swedish).expect("saves");
        let (sink_two, heard) = sink();
        core.dictate_start(WINDOW, sink_two);
        let events = until_ended(&heard);
        let said = text("--language sv-SE");
        assert_eq!(events, [said, DictationEvent::Ended]);
    }

    #[test]
    fn the_languages_are_the_ones_the_child_lists() {
        let (dir, mut core) = core();
        // Waited for as long as any machine takes to start a shell: only the child that never
        // answers below is given up on.
        core.dictation.listing = WAIT;
        let listing = r#"[ "$*" = "--languages" ] && echo '["en-US","sv-SE"]'"#;
        stand_in(&mut core, dir.path(), listing);
        let languages = core.dictation_languages().expect("lists");
        assert_eq!(languages, ["en-US", "sv-SE"]);

        stand_in(&mut core, dir.path(), "echo 'not a list'");
        let none = core.dictation_languages().expect("lists");
        assert_eq!(none, Vec::<String>::new());

        // One that does not answer is not waited on for longer than a few seconds.
        core.dictation.listing = Duration::from_millis(300);
        stand_in(&mut core, dir.path(), "exec sleep 600");
        let asked = Instant::now();
        let none = core.dictation_languages().expect("lists");
        assert_eq!(none, Vec::<String>::new());
        assert!(asked.elapsed() < WAIT);
    }
}
