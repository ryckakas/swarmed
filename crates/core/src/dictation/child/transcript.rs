//! A run's transcript: one text across the pauses in what the user says.
//!
//! Apple's recogniser can begin reporting a new utterance without first marking the one before
//! it final, each result then holding that utterance alone: taken as they come, a pause would
//! wipe what was said before it. So results are kept as regions of the audio, by when their
//! words were spoken. A result whose words start after the current region ends begins a new
//! region and keeps the old one; one that overlaps it, or nearly touches it, revises it. A result
//! whose words have no timing yet, as the recogniser often gives while it builds a hypothesis,
//! stands in provisionally until a timed one comes.
//!
//! This is the `speech` crate's `TranscriptAccumulator`, from the Swift bridge its live
//! recognition used, ported to Rust so that it is tested here: the child now feeds the
//! recogniser its own capture, and takes the results as they come.

use crate::dictation::DictationEvent;

/// How far after the current region, in seconds of audio, a result's words may start and still
/// revise it rather than begin a new one.
const TOLERANCE: f64 = 0.15;

/// The words of one stretch of the audio, as the recogniser last had them.
#[derive(Debug, Clone)]
struct Region {
    start: f64,
    end: f64,
    text: String,
}

/// The recogniser's results, as regions of the audio.
#[derive(Debug, Default)]
struct Regions {
    /// Regions a later one followed, in order.
    history: Vec<Region>,
    /// The latest result with timing.
    current: Option<Region>,
    /// The latest result without timing, until one with timing comes.
    pending: Option<String>,
}

impl Regions {
    /// Takes a result, and returns the whole transcript.
    fn update(&mut self, text: &str, segments: impl IntoIterator<Item = (f64, f64)>) -> String {
        let Some((start, end)) = span(segments) else {
            self.pending = Some(text.to_string());
            return self.combined();
        };
        let incoming = Region {
            start,
            end,
            text: text.to_string(),
        };
        if let Some(current) = self.current.take()
            && incoming.start > current.end + TOLERANCE
        {
            self.history.push(current);
        }
        self.current = Some(incoming);
        self.pending = None;
        self.combined()
    }

    /// The regions' words in order, then a provisional result where it adds to them.
    fn combined(&self) -> String {
        let mut parts: Vec<&str> = self
            .history
            .iter()
            .map(|region| region.text.as_str())
            .collect();
        let current = self.current.as_ref().map(|region| region.text.as_str());
        parts.extend(current);
        if let Some(pending) = self.pending.as_deref().filter(|text| !text.is_empty()) {
            with_pending(&mut parts, current, pending);
        }
        parts.retain(|part| !part.is_empty());
        parts.join(" ")
    }
}

/// `parts`, whose last is `current` if there is one, with the provisional `pending`: as a
/// revision of `current` where it starts with it, left out where `current` already starts with
/// it, and as words after it otherwise.
fn with_pending<'a>(parts: &mut Vec<&'a str>, current: Option<&str>, pending: &'a str) {
    match current {
        Some(current) if pending.starts_with(current) => {
            parts.pop();
            parts.push(pending);
        }
        Some(current) if current.starts_with(pending) => {}
        _ => parts.push(pending),
    }
}

/// Where a result's timed words lie in the audio, from the start of the first to the end of the
/// last, given each word's start and duration in seconds; none where no word has a duration yet.
fn span(segments: impl IntoIterator<Item = (f64, f64)>) -> Option<(f64, f64)> {
    let mut timed = segments.into_iter().filter(|&(_, duration)| duration > 0.0);
    let first = timed.next()?;
    let (last_start, last_duration) = timed.last().unwrap_or(first);
    Some((first.0, last_start + last_duration))
}

/// A run's transcript, and what of it was said.
#[derive(Debug, Default)]
pub struct Transcript {
    regions: Regions,
    said: String,
}

impl Transcript {
    /// Takes a result from the recogniser: its `text`, as the recogniser writes it, and its
    /// words' `segments`, each as its start and its duration in seconds of audio. Returns the
    /// whole transcript to say, if it changed.
    pub fn hear(
        &mut self,
        text: &str,
        segments: impl IntoIterator<Item = (f64, f64)>,
    ) -> Option<DictationEvent> {
        let whole = self.regions.update(text, segments);
        if whole == self.said {
            return None;
        }
        self.said.clone_from(&whole);
        Some(DictationEvent::Text { text: whole })
    }

    /// Whether any words were said.
    #[must_use]
    pub fn heard_words(&self) -> bool {
        !self.said.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> DictationEvent {
        DictationEvent::Text { text: text.into() }
    }

    /// Words as the recogniser times them: from `start`, a second each.
    fn timed(start: f64, words: usize) -> Vec<(f64, f64)> {
        let mut at = start;
        let mut segments = Vec::new();
        for _ in 0..words {
            segments.push((at, 1.0));
            at += 1.0;
        }
        segments
    }

    #[test]
    fn a_transcript_is_said_when_it_changes() {
        let mut transcript = Transcript::default();
        assert!(!transcript.heard_words());
        assert_eq!(transcript.hear("", []), None);
        assert_eq!(transcript.hear("Hello", timed(0.0, 1)), Some(text("Hello")));
        assert_eq!(transcript.hear("Hello", timed(0.0, 1)), None);
        let revised = transcript.hear("Hello world", timed(0.0, 2));
        assert_eq!(revised, Some(text("Hello world")));
        assert!(transcript.heard_words());
    }

    #[test]
    fn words_after_a_pause_follow_those_before_it() {
        let mut transcript = Transcript::default();
        transcript.hear("Hello world", timed(0.0, 2));
        // The recogniser starts on a new utterance, holding it alone.
        let after = transcript.hear("Again", timed(4.0, 1));
        assert_eq!(after, Some(text("Hello world Again")));
        let revised = transcript.hear("Again and again", timed(4.0, 3));
        assert_eq!(revised, Some(text("Hello world Again and again")));
        // A result starting within a moment of where the region ends revises it, as one
        // utterance.
        let close = transcript.hear("Again and again, done", timed(7.1, 1));
        assert_eq!(close, Some(text("Hello world Again and again, done")));
    }

    #[test]
    fn words_not_timed_yet_stand_in_until_timed_ones_come() {
        let mut transcript = Transcript::default();
        // Before any timed words, the untimed ones are all there is.
        assert_eq!(transcript.hear("Good", []), Some(text("Good")));
        let timed_first = transcript.hear("Good morning", timed(0.0, 2));
        assert_eq!(timed_first, Some(text("Good morning")));
        // Only words with a duration count as timed.
        let untimed = transcript.hear("Good morning there", [(0.0, 0.0), (0.0, 0.0)]);
        let revision = Some(text("Good morning there"));
        assert_eq!(untimed, revision, "a revision of the region");
        let within = transcript.hear("Good", []);
        assert_eq!(within, Some(text("Good morning")), "already in it");
        let after = transcript.hear("Next", []);
        assert_eq!(after, Some(text("Good morning Next")), "words after it");
        // A timed result takes the place of what stood in.
        let timed_now = transcript.hear("Good morning there", timed(0.0, 3));
        assert_eq!(timed_now, Some(text("Good morning there")));
    }

    #[test]
    fn empty_results_add_no_spaces() {
        let mut transcript = Transcript::default();
        transcript.hear("Hello", timed(0.0, 1));
        assert_eq!(transcript.hear("", timed(3.0, 1)), None);
        assert_eq!(
            transcript.hear("again", timed(6.0, 1)),
            Some(text("Hello again"))
        );
    }
}
