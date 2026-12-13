//! The recogniser this program listens with: Apple's Speech framework, on the device, through
//! the `speech` crate, fed what the microphone hears by this program's own capture (`ear.rs`).
//! Only the calls into them are here; how a run's transcript is kept, how its sound is made ready
//! and what it says as it ends are the core's (`dictation/child.rs`).
//!
//! The recogniser is given that sound through an audio-buffer task, not the crate's live
//! recognition, which captured the microphone itself and went deaf when a Bluetooth headset
//! switched to its call profile (`ear.rs` says how). The request is as live recognition's was:
//! on the device only, with each hypothesis as it comes, and as dictation. The task reports
//! through its delegate: hypotheses as words come, its final result, and whether it finished
//! successfully. An error is then read from the task, with its domain and code, which tell
//! Dictation turned off from any other.

use std::collections::BTreeSet;
use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use speech::{
    AudioBufferRecognitionRequest, AudioBufferRecognitionTask, AuthorizationStatus,
    RecognitionRequestOptions, RecognitionTaskEvent, SpeechError, SpeechRecognizer, TaskHint,
    Transcription,
};
use swarmed_core::dictation_child::transcript::Transcript;
use swarmed_core::dictation_child::{Ending, Fault, LAST_WORDS, Out, bcp47, last_word};
use swarmed_core::{DictationEvent, DictationPermission};

mod ear;

use ear::Ear;

/// What the child hears while it listens.
enum Heard {
    /// A result from the recogniser: its text, and each word's start and duration in seconds of
    /// audio.
    Words(String, Vec<(f64, f64)>),
    /// The recogniser's session is over: successfully, or not.
    Finished(bool),
    /// The parent closed stdin: stop listening.
    Stopped,
}

impl Heard {
    /// What the task's delegate said, where it matters here.
    fn from_task(event: RecognitionTaskEvent) -> Option<Self> {
        match event {
            RecognitionTaskEvent::DidHypothesizeTranscription(words) => Some(Self::words(words)),
            RecognitionTaskEvent::DidFinishRecognition(result) => {
                Some(Self::words(result.best_transcription))
            }
            RecognitionTaskEvent::DidFinishSuccessfully(fine) => Some(Self::Finished(fine)),
            RecognitionTaskEvent::WasCancelled => Some(Self::Finished(false)),
            _ => None,
        }
    }

    fn words(transcription: Transcription) -> Self {
        let segments = transcription.segments.iter();
        let timing = segments
            .map(|word| (word.timestamp, word.duration))
            .collect();
        Self::Words(transcription.formatted_string, timing)
    }
}

pub(super) fn languages() -> Vec<String> {
    let on_device = |id: &String| {
        SpeechRecognizer::with_locale(id)
            .and_then(|recognizer| recognizer.supports_on_device_recognition())
            .unwrap_or(false)
    };
    let all = SpeechRecognizer::supported_locales().unwrap_or_default();
    let ids: BTreeSet<String> = all
        .iter()
        .filter(|id| on_device(id))
        .map(|id| bcp47(id))
        .collect();
    ids.into_iter().collect()
}

pub(super) fn listen(
    language: Option<&str>,
    input: impl Read + Send + 'static,
    out: &mut Out<impl Write>,
) -> io::Result<()> {
    // Watched from the start, so that a run stopped while the system asks for permission is
    // known to be by the time it would open the microphone.
    let (sender, heard) = mpsc::channel();
    let stopped = watch(input, sender.clone())?;
    match recognizer_for(language) {
        Ok(recognizer) => hear(&recognizer, (sender, &heard, &stopped), out),
        Err(event) => out.say(&event),
    }
}

/// The recogniser for `language`, or the system's, once speech recognition is allowed and
/// the language has a model on this Mac; else what to say instead.
fn recognizer_for(language: Option<&str>) -> Result<SpeechRecognizer, DictationEvent> {
    allowed()?;
    let recognizer = match language {
        Some(id) => SpeechRecognizer::with_locale(id).map_err(|error| failed(&error))?,
        None => SpeechRecognizer::new(),
    };
    if !recognizer.supports_on_device_recognition().unwrap_or(false) {
        let language = language
            .map(str::to_string)
            .or_else(SpeechRecognizer::default_locale_identifier)
            .unwrap_or_default();
        let language = bcp47(&language);
        return Err(DictationEvent::NoLocalModel { language });
    }
    Ok(recognizer)
}

/// Whether speech recognition is allowed, asking the user the first time: the system's
/// prompt, which the child waits on.
fn allowed() -> Result<(), DictationEvent> {
    let status = match SpeechRecognizer::authorization_status() {
        AuthorizationStatus::NotDetermined => {
            SpeechRecognizer::request_authorization().map_err(|error| failed(&error))?
        }
        status => status,
    };
    if status.is_authorized() {
        return Ok(());
    }
    Err(DictationEvent::Refused {
        what: DictationPermission::SpeechRecognition,
    })
}

/// Listens until stdin closes, which `stopped` says and `heard` brings, or the recogniser has
/// said its last, printing what it hears, and what went wrong if anything did. The recogniser
/// tells `heard` through `sender`.
fn hear(
    recognizer: &SpeechRecognizer,
    (sender, heard, stopped): (Sender<Heard>, &Receiver<Heard>, &AtomicBool),
    out: &mut Out<impl Write>,
) -> io::Result<()> {
    let task = match start(recognizer, sender) {
        Ok(task) => Arc::new(task),
        Err(error) => return out.say(&not_started(error)),
    };
    // Stopped already, as during the permission prompt: the microphone is never opened.
    if stopped.load(Ordering::SeqCst) {
        return Ok(());
    }
    let ear = match Ear::open(Arc::clone(&task)) {
        Ok(ear) => ear,
        Err(reason) => return out.say(&DictationEvent::Failed { reason }),
    };
    out.say(&DictationEvent::Listening)?;
    let mut run = Run {
        task: &task,
        ear: Some(ear),
        transcript: Transcript::default(),
        silent: false,
        since: Instant::now(),
        stopped: None,
    };
    let fault = run.follow(heard, out)?;
    // The microphone is off by the time anything more is said.
    let ending = run.end(fault);
    match last_word(&ending) {
        Some(event) => out.say(&event),
        None => Ok(()),
    }
}

/// Starts the recogniser on the sound this program gives it, telling `heard` what it makes of it.
fn start(
    recognizer: &SpeechRecognizer,
    heard: Sender<Heard>,
) -> Result<AudioBufferRecognitionTask, SpeechError> {
    let options = RecognitionRequestOptions::new()
        .with_requires_on_device_recognition(true)
        .with_should_report_partial_results(true)
        .with_task_hint(TaskHint::Dictation);
    let request = AudioBufferRecognitionRequest::new().with_options(options);
    recognizer.start_audio_buffer_task(&request, move |event| {
        if let Some(event) = Heard::from_task(event) {
            heard.send(event).ok();
        }
    })
}

/// Watches `input` on a thread of its own, which is closed by the parent to stop, and by the
/// system when the parent goes: then the flag returned is set, and `heard` hears it.
fn watch(
    mut input: impl Read + Send + 'static,
    heard: Sender<Heard>,
) -> io::Result<Arc<AtomicBool>> {
    let stopped = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stopped);
    let watching = move || {
        io::copy(&mut input, &mut io::sink()).ok();
        flag.store(true, Ordering::SeqCst);
        heard.send(Heard::Stopped).ok();
    };
    let thread = std::thread::Builder::new().name("dictation stdin".to_string());
    thread.spawn(watching)?;
    Ok(stopped)
}

/// A run as it listens.
struct Run<'a> {
    task: &'a AudioBufferRecognitionTask,
    /// The microphone, until the run stops or ends.
    ear: Option<Ear>,
    transcript: Transcript,
    /// Whether the microphone gave only silence, known once it is off.
    silent: bool,
    /// When it started listening, and when it was stopped.
    since: Instant,
    stopped: Option<Instant>,
}

impl Run<'_> {
    /// Prints what `heard` brings until the recogniser has said its last, which ends its
    /// session, or has not within [`LAST_WORDS`] of the stop; returns the error it ended with,
    /// if it did. A pause in speech is no last word: the session goes on, and the transcript
    /// keeps what was said before it.
    fn follow(
        &mut self,
        heard: &Receiver<Heard>,
        out: &mut Out<impl Write>,
    ) -> io::Result<Option<Fault>> {
        while let Some(next) = next_heard(heard, self.stopped) {
            match next {
                Heard::Words(text, timing) => self.words(&text, timing, out)?,
                Heard::Stopped => self.stop(),
                Heard::Finished(true) => return Ok(None),
                Heard::Finished(false) => return Ok(Some(self.fault())),
            }
        }
        Ok(None)
    }

    /// Prints the whole transcript, if a result changed it.
    fn words(
        &mut self,
        text: &str,
        timing: Vec<(f64, f64)>,
        out: &mut Out<impl Write>,
    ) -> io::Result<()> {
        match self.transcript.hear(text, timing) {
            Some(event) => out.say(&event),
            None => Ok(()),
        }
    }

    /// Stops listening: the microphone goes off, what it heard reaches the recogniser, and the
    /// recogniser's audio ends, which brings its last words.
    fn stop(&mut self) {
        self.close_ear();
        self.task.end_audio();
        self.stopped = Some(Instant::now());
    }

    fn close_ear(&mut self) {
        if let Some(ear) = self.ear.take() {
            self.silent = ear.close().is_silent();
        }
    }

    /// The error the task ended with, as the framework gives it.
    fn fault(&self) -> Fault {
        match self.task.error() {
            Some(error) => Fault {
                domain: error.domain,
                code: error.code,
                message: error.localized_description,
            },
            None => Fault {
                domain: String::new(),
                code: 0,
                message: "Speech recognition stopped without saying why".to_string(),
            },
        }
    }

    /// How the run ended, with the microphone off by then.
    fn end(mut self, fault: Option<Fault>) -> Ending {
        self.close_ear();
        let until = self.stopped.unwrap_or_else(Instant::now);
        Ending {
            heard_words: self.transcript.heard_words(),
            listened: until.duration_since(self.since),
            stopped: self.stopped.is_some(),
            silent: self.silent,
            fault,
        }
    }
}

/// The next thing heard: waited for as long as it takes while listening, and for what is
/// left of [`LAST_WORDS`] once stopped.
fn next_heard(heard: &Receiver<Heard>, stopped: Option<Instant>) -> Option<Heard> {
    match stopped {
        None => heard.recv().ok(),
        Some(at) => heard
            .recv_timeout(LAST_WORDS.saturating_sub(at.elapsed()))
            .ok(),
    }
}

/// What to say for a run the recogniser would not start.
fn not_started(error: SpeechError) -> DictationEvent {
    match error {
        SpeechError::NotAuthorized(_) => DictationEvent::Refused {
            what: DictationPermission::SpeechRecognition,
        },
        SpeechError::RecognizerUnavailable(_) => DictationEvent::Unavailable,
        error => failed(&error),
    }
}

/// A run that failed because of `error`, said as the framework says it.
fn failed(error: &SpeechError) -> DictationEvent {
    DictationEvent::Failed {
        reason: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::Duration;

    use super::ear::{Chunk, Feeding, RATE};
    use super::*;

    #[test]
    fn a_closed_input_is_known_by_its_flag_before_it_is_heard() {
        let (sender, heard) = mpsc::channel();
        let stopped = watch(io::empty(), sender).expect("watches");
        let next = heard.recv_timeout(Duration::from_secs(10));
        assert!(matches!(next, Ok(Heard::Stopped)));
        assert!(stopped.load(Ordering::SeqCst));
    }

    #[test]
    fn refusals_and_an_unavailable_recogniser_are_said_as_such() {
        let refused = DictationEvent::Refused {
            what: DictationPermission::SpeechRecognition,
        };
        assert_eq!(
            not_started(SpeechError::NotAuthorized("no".into())),
            refused
        );
        assert_eq!(
            not_started(SpeechError::RecognizerUnavailable("no".into())),
            DictationEvent::Unavailable
        );
        assert!(matches!(
            not_started(SpeechError::AudioLoadFailed("no input".into())),
            DictationEvent::Failed { reason } if reason.contains("no input")
        ));
    }

    /// Speech from files, recognised through the path the microphone's sound takes: in chunks as
    /// the stream hands them on, then fed, resampled, to an audio-buffer task, whose results make
    /// the transcript. It opens no microphone and asks the system nothing, but needs speech
    /// recognition allowed already, and takes as long as the speech, so it is run by hand:
    /// `cargo test -p swarmed-dictation -- --ignored --nocapture heard_through`.
    #[test]
    #[ignore = "recognises speech, which needs the permission given already: run by hand"]
    fn speech_is_heard_through_the_path_the_microphone_takes() {
        let status = SpeechRecognizer::authorization_status();
        assert!(
            status.is_authorized(),
            "speech recognition is not allowed: {status:?}"
        );
        let dir = tempfile::tempdir().expect("temp dir");
        // As a built-in microphone gives it, and as a Bluetooth headset in its call profile.
        let (built_in, headset) = (("LEF32@48000", "2"), ("LEF32@24000", "1"));
        let cases = [
            (
                "short",
                "hello world, this is a test",
                ["hello world", "this is a test"],
                built_in,
            ),
            (
                "paused",
                "hello world [[slnc 5000]] this is a test after a long pause",
                ["hello world", "after a long pause"],
                built_in,
            ),
            (
                "headset",
                "dictating through a headset works",
                ["through a headset", "works"],
                headset,
            ),
        ];
        for (name, said, parts, format) in cases {
            let heard = heard_through(&spoken(dir.path(), (name, said), format));
            let plain = plain(&heard);
            let missing: Vec<&str> = parts
                .into_iter()
                .filter(|part| !plain.contains(part))
                .collect();
            assert!(missing.is_empty(), "{name}: {missing:?} not in {heard:?}");
        }
    }

    /// `text` as `say` speaks it, written as a microphone might give it: in `format`, such as
    /// `LEF32@48000` for 32-bit floats at 48 kHz, in `channels`.
    fn spoken(dir: &Path, (name, text): (&str, &str), (format, channels): (&str, &str)) -> PathBuf {
        let (aiff, wav) = (
            dir.join(format!("{name}.aiff")),
            dir.join(format!("{name}.wav")),
        );
        let mut say = Command::new("say");
        say.args(["-v", "Samantha", "-o"]).arg(&aiff).arg(text);
        assert!(say.status().expect("says").success());
        let mut convert = Command::new("afconvert");
        convert.args(["-f", "WAVE", "-d", format, "-c", channels]);
        assert!(
            convert
                .arg(&aiff)
                .arg(&wav)
                .status()
                .expect("converts")
                .success()
        );
        wav
    }

    /// The transcript the speech in `wav` makes, fed in real time.
    fn heard_through(wav: &Path) -> String {
        let (channels, rate, samples) = read_wav(wav);
        let recognizer = recognizer_for(Some("en-US")).expect("an on-device recogniser");
        let (sender, heard) = mpsc::channel();
        let task = Arc::new(start(&recognizer, sender).expect("starts"));
        let native = task.native_audio_format().expect("a native format");
        eprintln!(
            "{}: {channels} channels at {rate} Hz; the task's own: {native:?}",
            wav.display()
        );
        assert!(
            (native.sample_rate - f64::from(RATE)).abs() < 1.0,
            "{native:?}"
        );
        let mut feeding = Feeding::new(Arc::clone(&task));
        Chunk::each(
            &samples,
            (channels, rate),
            |value| value,
            |chunk| {
                feeding.feed(&chunk);
                std::thread::sleep(Duration::from_secs_f64(1024.0 / f64::from(rate)));
            },
        );
        let loudness = feeding.finish();
        assert!(!loudness.is_silent());
        task.end_audio();
        let mut transcript = Transcript::default();
        let mut said = String::new();
        while let Ok(next) = heard.recv_timeout(Duration::from_secs(10)) {
            match next {
                Heard::Words(text, timing) => said = shown(transcript.hear(&text, timing), said),
                Heard::Finished(fine) => return finished(fine, &task, said),
                Heard::Stopped => (),
            }
        }
        said
    }

    /// What was said last: the transcript in `event` if there is one, printed, else `said`.
    fn shown(event: Option<DictationEvent>, said: String) -> String {
        let Some(DictationEvent::Text { text }) = event else {
            return said;
        };
        eprintln!("  {text}");
        text
    }

    /// `said`, once the recogniser said how it finished.
    fn finished(fine: bool, task: &AudioBufferRecognitionTask, said: String) -> String {
        eprintln!("  finished: {fine}, {:?}", task.error());
        said
    }

    /// `text` in lower case, without punctuation.
    fn plain(text: &str) -> String {
        let kept = text
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace());
        kept.collect::<String>().to_lowercase()
    }

    /// The channels, rate and samples of a WAV file of 32-bit floats.
    fn read_wav(path: &Path) -> (u16, u32, Vec<f32>) {
        let bytes = std::fs::read(path).expect("reads");
        let (mut format, mut samples) = (None, Vec::new());
        let mut at = 12;
        while at + 8 <= bytes.len() {
            let id = &bytes[at..at + 4];
            let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().expect("four"));
            let body = &bytes[at + 8..(at + 8 + size as usize).min(bytes.len())];
            match id {
                b"fmt " => format = Some(format_of(body)),
                b"data" => samples = floats_of(body),
                _ => (),
            }
            at += 8 + size as usize + size as usize % 2;
        }
        let (channels, rate) = format.expect("a format");
        (channels, rate, samples)
    }

    /// The channels and rate a WAV file's format says.
    fn format_of(body: &[u8]) -> (u16, u32) {
        let channels = u16::from_le_bytes(body[2..4].try_into().expect("two"));
        let rate = u32::from_le_bytes(body[4..8].try_into().expect("four"));
        (channels, rate)
    }

    /// The 32-bit floats a WAV file's data holds.
    fn floats_of(body: &[u8]) -> Vec<f32> {
        let (floats, _) = body.as_chunks::<4>();
        floats
            .iter()
            .map(|&float| f32::from_le_bytes(float))
            .collect()
    }
}
