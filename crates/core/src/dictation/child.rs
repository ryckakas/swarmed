//! The child's side of dictation: what the recogniser's program is asked, and how it answers.
//!
//! The program is `swarmed-dictation`, built from `crates/dictation`. What it is asked, how it
//! answers and the rules it hears by are here, and not there, so that they are tested wherever
//! the core is, without the Speech framework; the program holds only the calls into it
//! (`dictation.rs` says how a run goes).
//!
//! The program listens when started as `swarmed-dictation [--language <id>]`, until its stdin
//! closes, printing one [`DictationEvent`] a line, as JSON, `ended` last. Started as
//! `swarmed-dictation --languages`, it prints the languages with a model on this Mac as one JSON
//! array instead.
//!
//! The rules it hears by are here too: how the sound it captures is made ready for the
//! recogniser and told from silence ([`sound`]), how the recogniser's results make one transcript
//! across the pauses in speech ([`transcript`]), and what a run says as it ends ([`last_word`]).

use std::io::{self, Write};
use std::time::Duration;

use super::DictationEvent;

pub mod sound;
pub mod transcript;

/// Asks the child for the languages with a model on this Mac, instead of listening.
pub(super) const LANGUAGES_ARG: &str = "--languages";

/// Names the language the child listens for; without it, the system's.
pub(super) const LANGUAGE_ARG: &str = "--language";

/// How long the child waits for the last words once the audio has ended: less than the parent
/// gives a stopped child before it is killed, so that it goes by itself.
pub const LAST_WORDS: Duration = Duration::from_secs(2);

/// How long a run has to listen, hearing nothing, before a stop says so: one stopped sooner was
/// more likely started by mistake than spoken into without a microphone.
pub const QUIET_ENOUGH: Duration = Duration::from_secs(4);

/// The error domain of Apple's on-device recogniser.
const RECOGNISER_DOMAIN: &str = "kLSRErrorDomain";

/// The on-device recogniser's code for refusing because Siri and Dictation are off.
const DICTATION_IS_OFF: i64 = 201;

/// What the child was asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    /// The languages with a model on this Mac.
    Languages,
    /// A run, in this language or the system's.
    Listen(Option<String>),
}

/// What the program's arguments ask for. One the child does not know is passed over.
pub fn asked(args: impl IntoIterator<Item = String>) -> Asked {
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
#[derive(Debug)]
pub struct Out<W: Write>(W);

impl<W: Write> Out<W> {
    /// Prints to `output`, which is the child's stdout.
    pub fn new(output: W) -> Self {
        Self(output)
    }

    /// Prints `event`, on a line of its own.
    pub fn say(&mut self, event: &DictationEvent) -> io::Result<()> {
        self.line(&serde_json::to_string(event)?)
    }

    /// Prints the languages `ids`, as one JSON array on a line of its own.
    pub fn languages(&mut self, ids: &[String]) -> io::Result<()> {
        self.line(&serde_json::to_string(ids)?)
    }

    fn line(&mut self, line: &str) -> io::Result<()> {
        writeln!(self.0, "{line}")?;
        self.0.flush()
    }
}

/// An error the recogniser ended a run with, as the framework gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    /// The error's domain, such as `kLSRErrorDomain`.
    pub domain: String,
    /// Its code in that domain.
    pub code: i64,
    /// What it says, in the user's language: shown, never matched.
    pub message: String,
}

impl Fault {
    /// Whether the recogniser refused because Siri and Dictation are off: told by the error's
    /// domain and code, as its message is in the user's language.
    #[must_use]
    pub fn is_dictation_off(&self) -> bool {
        self.domain == RECOGNISER_DOMAIN && self.code == DICTATION_IS_OFF
    }
}

/// How a run ended, for [`last_word`] to say what that means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ending {
    /// Whether the run said any words.
    pub heard_words: bool,
    /// How long it listened: until it was stopped, or until the recogniser ended it.
    pub listened: Duration,
    /// Whether it was stopped, rather than ended by the recogniser.
    pub stopped: bool,
    /// Whether the microphone gave it only silence.
    pub silent: bool,
    /// The error the recogniser ended it with, if it did.
    pub fault: Option<Fault>,
}

/// What a run says as it ends, before `ended`, if anything.
///
/// Dictation turned off is always said: no run hears anything until it is on. A run that
/// listened for [`QUIET_ENOUGH`] and got only silence from the microphone says so, unless it
/// said words. Otherwise the recogniser's error is said when the recogniser ended the run by
/// itself, failing. A stopped run's error is that no speech was detected: what was heard stands,
/// and nothing heard is said only after a few seconds of listening, since a run stopped sooner
/// was a click taken back, which just ends.
#[must_use]
pub fn last_word(ending: &Ending) -> Option<DictationEvent> {
    if ending.fault.as_ref().is_some_and(Fault::is_dictation_off) {
        return Some(DictationEvent::DictationOff);
    }
    let long_enough = ending.listened >= QUIET_ENOUGH;
    if ending.silent && long_enough && !ending.heard_words {
        return Some(DictationEvent::Silent);
    }
    let fault = ending.fault.as_ref()?;
    let says = !ending.stopped || (!ending.heard_words && long_enough);
    says.then(|| DictationEvent::Failed {
        reason: fault.message.clone(),
    })
}

/// `id` as BCP-47 writes it, as the window and the settings take it: `en-US` for the system's
/// `en_US`, and without what follows an `@`, such as a region the user set apart.
#[must_use]
pub fn bcp47(id: &str) -> String {
    let id = id.split_once('@').map_or(id, |(id, _)| id);
    id.replace('_', "-")
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn the_child_prints_one_line_of_json_each() {
        let mut printed = Vec::new();
        let mut out = Out::new(&mut printed);
        out.say(&DictationEvent::Listening).expect("prints");
        out.languages(&["en-US".to_string(), "sv-SE".to_string()])
            .expect("prints");
        out.say(&DictationEvent::Ended).expect("prints");
        assert_eq!(
            String::from_utf8_lossy(&printed),
            "{\"kind\":\"listening\"}\n[\"en-US\",\"sv-SE\"]\n{\"kind\":\"ended\"}\n"
        );
    }

    fn fault(domain: &str, code: i64, message: &str) -> Fault {
        Fault {
            domain: domain.into(),
            code,
            message: message.into(),
        }
    }

    #[test]
    fn dictation_turned_off_is_told_by_its_domain_and_code_never_its_words() {
        let off = fault("kLSRErrorDomain", 201, "Siri and Dictation are disabled");
        assert!(off.is_dictation_off());
        // In another language, the same.
        assert!(
            fault(
                "kLSRErrorDomain",
                201,
                "Siri und Diktieren sind deaktiviert"
            )
            .is_dictation_off()
        );
        // The same words from another domain or code are another error.
        assert!(
            !fault(
                "kAFAssistantErrorDomain",
                201,
                "Siri and Dictation are disabled"
            )
            .is_dictation_off()
        );
        assert!(
            !fault("kLSRErrorDomain", 1110, "Siri and Dictation are disabled").is_dictation_off()
        );
    }

    #[test]
    fn a_run_ends_saying_what_went_wrong_when_it_matters() {
        let quiet = Ending {
            heard_words: false,
            listened: QUIET_ENOUGH,
            stopped: true,
            silent: false,
            fault: Some(fault("kAFAssistantErrorDomain", 1110, "No speech detected")),
        };
        let failed = Some(DictationEvent::Failed {
            reason: "No speech detected".into(),
        });
        // Sound, but nothing recognised, after a while: the recogniser's error.
        assert_eq!(last_word(&quiet), failed);
        // Stopped at once: a click taken back, which just ends.
        let at_once = Ending {
            listened: Duration::from_secs(1),
            ..quiet.clone()
        };
        assert_eq!(last_word(&at_once), None);
        // Stopped after words were heard: they stand, and the error goes unsaid.
        let after_words = Ending {
            heard_words: true,
            ..quiet.clone()
        };
        assert_eq!(last_word(&after_words), None);
        // Ended by the recogniser failing: said, words or not, however soon.
        let by_itself = Ending {
            stopped: false,
            heard_words: true,
            listened: Duration::from_secs(1),
            ..quiet.clone()
        };
        assert_eq!(last_word(&by_itself), failed);
        // Stopped without an error and without words: nothing to say.
        let fine = Ending {
            fault: None,
            ..quiet.clone()
        };
        assert_eq!(last_word(&fine), None);
    }

    #[test]
    fn silence_from_the_microphone_is_said_after_a_while() {
        let silent = Ending {
            heard_words: false,
            listened: QUIET_ENOUGH,
            stopped: true,
            silent: true,
            fault: Some(fault("kAFAssistantErrorDomain", 1110, "No speech detected")),
        };
        assert_eq!(last_word(&silent), Some(DictationEvent::Silent));
        let no_error = Ending {
            fault: None,
            ..silent.clone()
        };
        assert_eq!(last_word(&no_error), Some(DictationEvent::Silent));
        // Stopped at once, it was a click taken back.
        let at_once = Ending {
            listened: Duration::from_secs(1),
            ..silent.clone()
        };
        assert_eq!(last_word(&at_once), None);
        // Words heard, the microphone gave sound, whatever was measured.
        let heard = Ending {
            heard_words: true,
            ..silent.clone()
        };
        assert_eq!(last_word(&heard), None);
    }

    #[test]
    fn dictation_turned_off_is_always_said() {
        let off = Ending {
            heard_words: false,
            listened: Duration::ZERO,
            stopped: false,
            silent: true,
            fault: Some(fault(
                "kLSRErrorDomain",
                201,
                "Siri and Dictation are disabled",
            )),
        };
        assert_eq!(last_word(&off), Some(DictationEvent::DictationOff));
        let stopped_later = Ending {
            stopped: true,
            listened: QUIET_ENOUGH,
            ..off
        };
        assert_eq!(
            last_word(&stopped_later),
            Some(DictationEvent::DictationOff)
        );
    }

    #[test]
    fn languages_are_written_as_bcp_47() {
        assert_eq!(bcp47("en_US"), "en-US");
        assert_eq!(bcp47("en-US"), "en-US");
        assert_eq!(bcp47("en_US@rg=dezzzz"), "en-US");
        assert_eq!(bcp47("zh_Hant_TW"), "zh-Hant-TW");
        assert_eq!(bcp47(""), "");
    }
}
