//! Dictation: what the user says into a message box, recognised on the Mac.
//!
//! The window asks for a run ([`Core::dictate_start`]) and the core starts the front end's own
//! executable again, as a child, with [`DICTATE_ARG`]: the app's `main` answers that argument
//! with [`serve_dictation`], as it answers the tool server's. The child opens the microphone,
//! recognises what it hears with Apple's Speech framework (the `speech` crate) and prints one
//! [`DictationEvent`] a line, as JSON: `listening`, then the whole transcript so far each time
//! it changes. The parent reads those lines on a thread of its own and hands each to the sink
//! the run was started with; the app sends them to the window that asked, and to no other. A
//! line that cannot be read is passed over. A child whose output ends without its own `ended`,
//! neither stopped nor replaced, has failed: its sink hears `failed`, with how it exited and
//! nothing it printed, before `ended`.
//!
//! The listening runs in a process of its own so that what the framework does (a prompt it
//! waits on, a crash, a hang) costs that process alone, and the microphone goes off with it.
//! No window ever captures audio: the app refuses every webview the microphone, the camera and
//! the screen, so that an agent's view or an MCP app cannot reach a microphone the app may use.
//!
//! **On the device only.** A language with no model on this Mac is refused (`no_local_model`),
//! never sent to Apple's servers: the child asks the recogniser whether it recognises on the
//! device before it listens, and the crate's live recognition requires that of every request.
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
//! it. Whether the microphone was refused cannot be read without `unsafe` code (every way to ask
//! is an Objective-C call the bindings mark `unsafe`), and macOS gives a refused app silence,
//! not an error: so a refused microphone is heard as nothing. A run stopped after listening for
//! [`QUIET_ENOUGH`] or longer and hearing nothing says the framework's error (that no speech was
//! detected), which the window takes as a hint to look at the microphone's permission; one
//! stopped sooner, as by a click taken back, just ends. Only a refused speech recognition is
//! said as `refused`.
//!
//! **A run ends with the recogniser's session.** The recogniser marks its last result final, and
//! the crate's bridge delivers nothing after that: a pause in speech is not one, as the crate
//! starts a new region of the transcript after a pause without it. So a run goes on, listening,
//! until it is stopped or that session has ended, and ends then.
//!
//! **The microphone never outlives the run.** Stopping closes the child's stdin: it ends the
//! audio, waits [`LAST_WORDS`] at most for the last of them, prints them and goes. One that has
//! not gone within [`STOP_GRACE`] is killed. A Swarmed that goes closes that stdin too, however
//! it goes, so a child that listens goes with it. One still waiting on the system's permission
//! prompt watches nothing yet: it goes once the prompt is answered or the 30 seconds the crate
//! waits for it are up, at the latest as it finds nobody reading what it prints. The app stops a
//! run when the window it listens for goes or is put away ([`Core::dictate_stop_for`]). One run at a time in a process: a new one
//! ends the one before, whose sink hears `ended` at once and nothing after, so a window never
//! takes the end of an old run for the end of its new one. Every run's sink hears `ended`
//! exactly once, last.
//!
//! **No command.** There is no `swarmed dictate`: what dictation makes is draft text in a
//! message box, which only a window has. The recogniser is behind the `dictation` feature,
//! which only the app turns on, so the `swarmed` command, and `cargo install swarmed`, builds
//! no Swift; a front end built without it is told `unavailable`.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::{Core, lock};

/// The argument that makes a front end's executable the dictation child ([`serve_dictation`]).
pub const DICTATE_ARG: &str = "dictate";

/// Asks the child for the languages with a model on this Mac, instead of listening.
const LANGUAGES_ARG: &str = "--languages";

/// Names the language the child listens for; without it, the system's.
const LANGUAGE_ARG: &str = "--language";

/// How long a stopped child has to go by itself before it is killed.
const STOP_GRACE: Duration = Duration::from_secs(3);

/// How long the child waits for the last words once the audio has ended: less than
/// [`STOP_GRACE`], so that it goes by itself.
#[cfg_attr(
    not(all(target_os = "macos", feature = "dictation")),
    allow(dead_code, reason = "only the recogniser waits for last words")
)]
const LAST_WORDS: Duration = Duration::from_secs(2);

/// How often a stopped child is looked at until it has gone.
const LOOK_EVERY: Duration = Duration::from_millis(25);

/// How long the child may take to list the languages before it is killed and none are listed.
const LISTING_WAIT: Duration = Duration::from_secs(5);

/// How long a run has to listen, hearing nothing, before a stop says so: one stopped sooner was
/// more likely started by mistake than spoken into without a microphone.
#[cfg_attr(
    not(all(target_os = "macos", feature = "dictation")),
    allow(dead_code, reason = "only the recogniser hears nothing")
)]
const QUIET_ENOUGH: Duration = Duration::from_secs(4);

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
    /// Dictation is not offered here: not on a Mac, built without it, turned off in the
    /// settings, or the system's recogniser is unavailable.
    Unavailable,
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
    /// The front end's executable, which listens when started with [`DICTATE_ARG`].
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

impl Core {
    /// Lets the window dictate, through `executable` started with [`DICTATE_ARG`]. A front end
    /// passes its own executable, which answers to that argument by calling
    /// [`serve_dictation`]. The command line never does: dictation makes draft text, which only
    /// a window has.
    pub fn set_dictation_program(&mut self, executable: PathBuf) {
        self.dictation.program = Some(executable);
    }

    /// Whether this front end can dictate: built with the recogniser, on a Mac, with a program
    /// to listen through. Starts nothing; the settings may still turn it off.
    #[must_use]
    pub fn dictation_available(&self) -> bool {
        cfg!(all(target_os = "macos", feature = "dictation")) && self.dictation.program.is_some()
    }

    /// The languages dictation can listen for on this Mac, as BCP-47 ids: those with a model on
    /// the device. None where dictation is not available, or the list cannot be read within a
    /// few seconds, after which the child is killed.
    pub fn dictation_languages(&self) -> crate::Result<Vec<String>> {
        let Some(program) = &self.dictation.program else {
            return Ok(Vec::new());
        };
        let mut child = Command::new(program)
            .args([DICTATE_ARG, LANGUAGES_ARG])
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
        let program = self
            .dictation
            .program
            .as_ref()
            .ok_or(DictationEvent::Unavailable)?;
        let settings = self.settings().map_err(|error| failed(&error))?;
        if !settings.voice_input {
            return Err(DictationEvent::Unavailable);
        }
        let mut command = Command::new(program);
        command.arg(DICTATE_ARG);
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

/// What the child was asked for.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    /// The languages with a model on this Mac.
    Languages,
    /// A run, in this language or the system's.
    Listen(Option<String>),
}

/// What the arguments after [`DICTATE_ARG`] ask for. One the child does not know is passed over.
fn asked(args: impl IntoIterator<Item = String>) -> Asked {
    let mut args = args.into_iter();
    let mut language = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            LANGUAGES_ARG => return Asked::Languages,
            LANGUAGE_ARG => language = args.next().filter(|id| !id.is_empty()),
            _ => {}
        }
    }
    Asked::Listen(language)
}

/// What the child prints: one JSON value a line, each flushed at once, for the parent reads
/// them as they come.
struct Out<W: Write>(W);

impl<W: Write> Out<W> {
    fn say(&mut self, event: &DictationEvent) -> io::Result<()> {
        self.line(&serde_json::to_string(event)?)
    }

    fn line(&mut self, line: &str) -> io::Result<()> {
        writeln!(self.0, "{line}")?;
        self.0.flush()
    }
}

/// Serves one dictation run, or the languages there are, as the dictation child.
///
/// A front end's executable becomes that child with [`DICTATE_ARG`]: `args` are the arguments
/// after it, `input` is closed to stop the run, and `output` takes one JSON line for each
/// event, `ended` last. Without `--languages` it listens, in the language `--language` names or
/// the system's, until `input` closes. With it, it prints a JSON array of the languages with a
/// model on this Mac. Built without the recogniser, or off a Mac, it says `unavailable` and
/// lists none.
pub fn serve_dictation(
    args: impl IntoIterator<Item = String>,
    input: impl Read + Send + 'static,
    output: impl Write,
) -> io::Result<()> {
    let mut out = Out(output);
    match asked(args) {
        Asked::Languages => out.line(&serde_json::to_string(&heard::languages())?),
        Asked::Listen(language) => {
            heard::listen(language.as_deref(), input, &mut out)?;
            out.say(&DictationEvent::Ended)
        }
    }
}

/// Where nothing can be recognised: off a Mac, or built without the recogniser.
#[cfg(not(all(target_os = "macos", feature = "dictation")))]
mod heard {
    use std::io::{self, Read, Write};

    use super::{DictationEvent, Out};

    pub(super) fn languages() -> Vec<String> {
        Vec::new()
    }

    pub(super) fn listen(
        _language: Option<&str>,
        input: impl Read,
        out: &mut Out<impl Write>,
    ) -> io::Result<()> {
        // Nothing listens, so there is nothing to stop.
        drop(input);
        out.say(&DictationEvent::Unavailable)
    }
}

/// The recogniser: Apple's Speech framework, on the device.
#[cfg(all(target_os = "macos", feature = "dictation"))]
mod heard;

#[cfg(test)]
mod tests {
    use std::path::Path;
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
    fn the_child_is_asked_for_languages_or_a_run_in_a_language() {
        let args = |args: &[&str]| asked(args.iter().map(ToString::to_string));
        assert_eq!(args(&[]), Asked::Listen(None));
        assert_eq!(args(&["--languages"]), Asked::Languages);
        let swedish = Asked::Listen(Some("sv-SE".into()));
        assert_eq!(args(&["--language", "sv-SE"]), swedish);
        assert_eq!(args(&["--newer", "--language", "sv-SE"]), swedish);
        assert_eq!(args(&["--language", ""]), Asked::Listen(None));
        assert_eq!(args(&["--language"]), Asked::Listen(None));
    }

    /// Built without the recogniser, the child lists no language and hears nothing. With it,
    /// this would ask the system for permission, which no test may.
    #[cfg(not(all(target_os = "macos", feature = "dictation")))]
    #[test]
    fn a_child_built_without_the_recogniser_says_it_is_unavailable() {
        let mut printed = Vec::new();
        let languages = ["--languages".to_string()];
        serve_dictation(languages, io::empty(), &mut printed).expect("serves");
        assert_eq!(String::from_utf8_lossy(&printed), "[]\n");

        let mut printed = Vec::new();
        serve_dictation(Vec::new(), io::empty(), &mut printed).expect("serves");
        assert_eq!(
            String::from_utf8_lossy(&printed),
            "{\"kind\":\"unavailable\"}\n{\"kind\":\"ended\"}\n"
        );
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
        assert_eq!(
            core.dictation_available(),
            cfg!(all(target_os = "macos", feature = "dictation"))
        );
    }

    #[test]
    fn the_child_is_told_the_language_the_settings_name() {
        let (dir, mut core) = core();
        let echoed = r#"printf '{"kind":"text","text":"%s"}\n{"kind":"ended"}\n' "$*""#;
        stand_in(&mut core, dir.path(), echoed);
        let (sink_one, heard) = sink();
        core.dictate_start(WINDOW, sink_one);
        let events = until_ended(&heard);
        assert_eq!(events, [text("dictate"), DictationEvent::Ended]);

        let swedish = Settings {
            voice_language: " sv-SE ".into(),
            ..Settings::default()
        };
        core.set_settings(&swedish).expect("saves");
        let (sink_two, heard) = sink();
        core.dictate_start(WINDOW, sink_two);
        let events = until_ended(&heard);
        let said = text("dictate --language sv-SE");
        assert_eq!(events, [said, DictationEvent::Ended]);
    }

    #[test]
    fn the_languages_are_the_ones_the_child_lists() {
        let (dir, mut core) = core();
        let listing = r#"[ "$*" = "dictate --languages" ] && echo '["en-US","sv-SE"]'"#;
        stand_in(&mut core, dir.path(), listing);
        let languages = core.dictation_languages().expect("lists");
        assert_eq!(languages, ["en-US", "sv-SE"]);

        stand_in(&mut core, dir.path(), "echo 'not a list'");
        let none = core.dictation_languages().expect("lists");
        assert_eq!(none, Vec::<String>::new());

        // One that does not answer is not waited on for longer than a few seconds.
        stand_in(&mut core, dir.path(), "exec sleep 600");
        let asked = Instant::now();
        let none = core.dictation_languages().expect("lists");
        assert_eq!(none, Vec::<String>::new());
        assert!(asked.elapsed() < WAIT);
    }
}
