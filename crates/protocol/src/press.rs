//! A press: what the user pressed on a device elsewhere, which is done once and never twice (#855).
//!
//! A device can lose its host just after it sent a press, and then does not know whether it was
//! done: a Mac that fell asleep may do it as it wakes. So a press has a name, by which the device
//! finds out what came of it.
//!
//! - **Both ways in say the same,** a browser's over HTTP and the phone app's over iroh. Over HTTP
//!   the name is in the headers [`PRESS_HEADER`] and [`RUN_HEADER`], over iroh in the request's
//!   head. The answers are the same JSON on both.
//! - **The same key again starts nothing.** It gets what came of the first, from the same device
//!   and for as long as the host keeps it.
//! - **Asking after a press never starts it either** ([`PRESS_PATH`], [`CameOf`]). Told that it was
//!   not done, a device can rely on it: from then on the key is void, so the press starts nothing
//!   if it arrives after all.
//! - **A host remembers presses for one run,** from when it began to let devices in until it stops.
//!   A press names the run it was meant for, so that another, which cannot know what the one before
//!   did, starts nothing.
//! - **Pressing again on purpose is a new press,** with a new key.
//!
//! A press that cannot be read is refused, never run as one without a name: its sender counts on
//! being able to ask after it.

use std::ops::RangeInclusive;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::first::Unreadable;

/// The HTTP header that holds a press's key. HTTP reads its name in capitals or small letters.
pub const PRESS_HEADER: &str = "Swarmed-Press";

/// The HTTP header that holds the run a press is meant for.
pub const RUN_HEADER: &str = "Swarmed-Run";

/// Where a device asks after a press, with `POST` and the press's own key and run. It sends no
/// body, and a [`CameOf`] is the answer.
pub const PRESS_PATH: &str = "/api/press";

/// How many characters a press's key has: enough that no two are alike by chance, and few enough
/// that a host can remember thousands.
pub const PRESS_KEY_LENGTH: RangeInclusive<usize> = 16..=64;

/// The name of one press.
///
/// It is no secret: a host looks a key up only among those of the device that asks.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Press {
    /// What the device made up for this press alone, at random. [`Press::key_fits`] says which
    /// keys a host takes.
    pub key: String,
    /// The host's run the press is meant for, as `GET /api` names it in `run`.
    pub run: String,
}

/// What came of a press, as a host answers a device that asks after it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "press", rename_all = "snake_case")]
pub enum CameOf {
    /// It was done, or refused as it was run: this is what its sender was, or would have been,
    /// answered.
    Done {
        /// The status of the press's own answer, by HTTP's numbers.
        status: u16,
        /// The body of the press's own answer.
        answer: Value,
    },
    /// It was not done and will not be: the host had not seen the key, which is void from now on.
    NotDone,
    /// It was done, but what it answered is no longer kept.
    AnswerGone,
    /// The host cannot say: the press was meant for another run than this one.
    ///
    /// A word this version does not know is read as this one, and so is what is no word: what came
    /// of the press is then not known either.
    #[serde(other)]
    AnotherRun,
}

/// Why a call that names a press started nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotStarted {
    /// The device was told before that the press was not done, which made its key void.
    Void,
    /// The press is meant for another run of the host.
    AnotherRun,
    /// The press was done before, and what it answered is no longer kept.
    AnswerGone,
    /// The key was used before for another command, or for other arguments.
    NotThis,
}

/// The body of a refusal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refused {
    /// Why, in words for the user.
    pub error: String,
    /// Why nothing was started, when the call named a press and the status is 409.
    ///
    /// A word this version does not know is none: the status alone says that nothing was started.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "known"
    )]
    pub press: Option<NotStarted>,
}

impl Press {
    /// Whether a host takes the key: as long as [`PRESS_KEY_LENGTH`] says, and of ASCII's letters,
    /// digits and signs alone, since an HTTP header holds no others.
    #[must_use]
    pub fn key_fits(&self) -> bool {
        PRESS_KEY_LENGTH.contains(&self.key.len())
            && self.key.bytes().all(|byte| byte.is_ascii_graphic())
    }
}

impl CameOf {
    /// Reads the body of the answer. What cannot be read counts as [`CameOf::AnotherRun`]: nothing
    /// but the host's own word says that a press was done, or that it was not.
    #[must_use]
    pub fn read(body: &[u8]) -> Self {
        serde_json::from_slice(body).unwrap_or(Self::AnotherRun)
    }
}

impl Refused {
    /// Reads a refusal's body.
    pub fn read(body: &[u8]) -> Result<Self, Unreadable> {
        serde_json::from_slice(body).map_err(|_| Unreadable)
    }
}

/// A word of [`NotStarted`], or none for anything else.
fn known<'de, D: Deserializer<'de>>(from: D) -> Result<Option<NotStarted>, D::Error> {
    let written = Value::deserialize(from)?;
    Ok(NotStarted::deserialize(written).ok())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{CameOf, NotStarted, Press, Refused};

    fn fits(key: &str) -> bool {
        let press = Press {
            key: key.into(),
            run: "a run".into(),
        };
        press.key_fits()
    }

    #[test]
    fn a_key_has_16_to_64_characters() {
        for (length, taken) in [(0, false), (15, false), (16, true), (64, true), (65, false)] {
            assert_eq!(fits(&"k".repeat(length)), taken, "{length}");
        }
    }

    /// Otherwise a key could be sent over iroh that no browser can send.
    #[test]
    fn a_key_holds_only_what_an_http_header_can() {
        assert!(fits("0f8b6c1e-4a52-4d0e"));
        for other in [' ', '\n', '\0', '\u{7f}', 'é'] {
            assert!(!fits(&format!("0f8b6c1e{other}4a52-4d0e")), "{other:?}");
        }
    }

    /// Taken for "not done", any of these could have the user press again what was done.
    #[test]
    fn what_came_of_a_press_is_said_by_a_known_word_alone() {
        for unknown in [
            json!({ "press": "half_done" }),
            json!({ "press": "half_done", "status": 200, "answer": null }),
            json!({ "press": "done" }),
            json!({ "press": "done", "status": "200", "answer": null }),
            json!({ "press": 7 }),
            json!({ "error": "Nothing is here." }),
            json!("not_done"),
        ] {
            let read = CameOf::read(unknown.to_string().as_bytes());
            assert_eq!(read, CameOf::AnotherRun, "{unknown}");
        }
        assert_eq!(CameOf::read(b""), CameOf::AnotherRun);
    }

    #[test]
    fn a_refusal_is_read_whatever_it_says_of_a_press() {
        let read = |press: serde_json::Value| {
            let body = json!({ "error": "No.", "press": press }).to_string();
            let refused = Refused::read(body.as_bytes()).expect("a refusal");
            assert_eq!(refused.error, "No.");
            refused.press
        };
        assert_eq!(read(json!("void")), Some(NotStarted::Void));
        for unknown in [json!("later"), json!(7), json!(null), json!({ "void": 1 })] {
            assert_eq!(read(unknown.clone()), None, "{unknown}");
        }
        assert!(Refused::read(b"{}").is_err());
    }

    #[test]
    fn a_refusal_that_is_about_no_press_says_nothing_of_one() {
        let refused = Refused {
            error: "Nothing is here.".into(),
            press: None,
        };
        let sent = serde_json::to_value(refused).expect("has a form in JSON");
        assert_eq!(sent, json!({ "error": "Nothing is here." }));
    }
}
