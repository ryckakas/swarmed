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

use std::io::{self, Write};
use std::time::Duration;

use super::DictationEvent;

/// Asks the child for the languages with a model on this Mac, instead of listening.
pub(super) const LANGUAGES_ARG: &str = "--languages";

/// Names the language the child listens for; without it, the system's.
pub(super) const LANGUAGE_ARG: &str = "--language";

/// How long the child waits for the last words once the audio has ended: less than the parent
/// gives a stopped child before it is killed, so that it goes by itself.
pub const LAST_WORDS: Duration = Duration::from_secs(2);

/// How long a run has to listen, hearing nothing, before a stop says so: one stopped sooner was
/// more likely started by mistake than spoken into without a microphone.
const QUIET_ENOUGH: Duration = Duration::from_secs(4);

/// How the Speech framework's bridge reports an error to the live callback: as a final
/// transcript that starts so. A recogniser writes a sentence with a capital, so what is heard
/// does not.
const ERROR_PREFIX: &str = "error: ";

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

/// What an update from the recogniser says, if anything.
///
/// That is its transcript when it changed (`said` is the last one said), or the error the
/// bridge sent as one, which comes only as the `last` update. `listened` is how long the run
/// listened before it was stopped, if it was. Not stopped, an error is the recogniser failing,
/// and said. Stopped, the error is that no speech was detected: what was heard stands, and
/// nothing heard is said only after a few seconds of listening, since a run stopped sooner was a
/// click taken back.
pub fn event_for(
    transcript: &str,
    last: bool,
    said: &mut String,
    listened: Option<Duration>,
) -> Option<DictationEvent> {
    if let Some(reason) = transcript.strip_prefix(ERROR_PREFIX).filter(|_| last) {
        let says = listened.is_none_or(|listened| said.is_empty() && listened >= QUIET_ENOUGH);
        return says.then(|| DictationEvent::Failed {
            reason: reason.to_string(),
        });
    }
    if transcript == said.as_str() {
        return None;
    }
    transcript.clone_into(said);
    Some(DictationEvent::Text {
        text: transcript.to_string(),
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

    #[test]
    fn a_transcript_is_said_when_it_changes_and_an_error_when_it_matters() {
        let mut said = String::new();
        let (long, short) = (Some(QUIET_ENOUGH), Some(Duration::from_secs(1)));
        let text = |text: &str| Some(DictationEvent::Text { text: text.into() });
        assert_eq!(event_for("", false, &mut said, None), None);
        assert_eq!(event_for("Hello", false, &mut said, None), text("Hello"));
        assert_eq!(event_for("Hello", false, &mut said, None), None);
        assert_eq!(
            event_for("Hello world", true, &mut said, long),
            text("Hello world")
        );
        // Stopped after words were heard: they stand, and the error goes unsaid.
        let error = "error: No speech detected";
        assert_eq!(event_for(error, true, &mut said, long), None);
        // Not stopped, or stopped after a while with nothing heard: the error is said, without
        // the bridge's prefix.
        let failed = Some(DictationEvent::Failed {
            reason: "No speech detected".into(),
        });
        assert_eq!(event_for(error, true, &mut String::new(), long), failed);
        assert_eq!(event_for(error, true, &mut said, None), failed);
        // Stopped at once with nothing heard: a click taken back, which just ends.
        assert_eq!(event_for(error, true, &mut String::new(), short), None);
        // Only a last update carries an error.
        assert_eq!(
            event_for("error: typed", false, &mut String::new(), None),
            text("error: typed")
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
