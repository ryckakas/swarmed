//! The recogniser this program listens with: Apple's Speech framework, on the device, through
//! the `speech` crate. Only the calls into it are here; what an update says, and how a language
//! is written, are the core's (`dictation/child.rs`).

use std::collections::BTreeSet;
use std::io::{self, Read, Write};
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use speech::{AuthorizationStatus, LiveRecognition, SpeechError, SpeechRecognizer};
use swarmed_core::dictation_child::{LAST_WORDS, Out, bcp47, event_for};
use swarmed_core::{DictationEvent, DictationPermission};

/// What the child hears while it listens.
enum Heard {
    /// An update from the recogniser: the transcript so far, and whether it is the last.
    Update(String, bool),
    /// The parent closed stdin: stop listening.
    Stopped,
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
    match recognizer_for(language) {
        Ok(recognizer) => hear(&recognizer, input, out),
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

/// Listens until `input` closes or the recogniser has said its last, printing what it
/// hears.
fn hear(
    recognizer: &SpeechRecognizer,
    mut input: impl Read + Send + 'static,
    out: &mut Out<impl Write>,
) -> io::Result<()> {
    let (sender, heard) = mpsc::channel();
    let updates = sender.clone();
    let started = LiveRecognition::start_accumulated(recognizer, move |update| {
        let heard = Heard::Update(update.transcript, update.is_final);
        updates.send(heard).ok();
    });
    let live = match started {
        Ok(live) => live,
        Err(error) => return out.say(&not_started(error)),
    };
    out.say(&DictationEvent::Listening)?;
    let since = Instant::now();
    // Closed by the parent to stop, and by the system when the parent goes.
    let watching = move || {
        io::copy(&mut input, &mut io::sink()).ok();
        sender.send(Heard::Stopped).ok();
    };
    let thread = std::thread::Builder::new().name("dictation stdin".to_string());
    thread.spawn(watching)?;
    let followed = follow(&live, (&heard, since), out);
    // Dropped before `ended` is said: the microphone is off by then.
    drop(live);
    followed
}

/// Prints what `heard` brings, from listening `since`, until the recogniser has said its last,
/// which ends its session, or has not within [`LAST_WORDS`] of the stop. A pause in speech is
/// no last word: the session goes on, and the crate starts a new region of the transcript.
fn follow(
    live: &LiveRecognition,
    (heard, since): (&Receiver<Heard>, Instant),
    out: &mut Out<impl Write>,
) -> io::Result<()> {
    let mut said = String::new();
    let mut stopped: Option<Instant> = None;
    while let Some(next) = next_heard(heard, stopped) {
        let (transcript, last) = match next {
            Heard::Stopped => {
                live.end_audio();
                stopped = Some(Instant::now());
                continue;
            }
            Heard::Update(transcript, last) => (transcript, last),
        };
        let listened = stopped.map(|at| at.duration_since(since));
        if let Some(event) = event_for(&transcript, last, &mut said, listened) {
            out.say(&event)?;
        }
        if last {
            break;
        }
    }
    Ok(())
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
    use super::*;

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
}
