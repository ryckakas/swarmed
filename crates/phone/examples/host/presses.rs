//! Presses are done once and can be asked after, as `crates/protocol/src/press.rs` says and a real
//! host does (`crates/serve/src/presses.rs`), whose words these are.
//!
//! All that a press does here is done at once and in memory, so that one lock is held from looking
//! its key up to keeping its answer. No press is ever found under way.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Mutex, MutexGuard, PoisonError};

use iroh::SecretKey;
use swarmed_protocol::{CameOf, NotStarted, PRESS_KEY_LENGTH, Press};

use crate::Key;
use crate::reply::Reply;

/// How many presses are remembered. None is ever forgotten to make room for another.
const MOST: usize = 4096;

pub(crate) struct Presses(Mutex<Run>);

/// What was pressed since the page came or was updated.
struct Run {
    name: String,
    /// By the phone, since each has keys of its own, and by the press's key.
    keys: HashMap<(Key, String), Came>,
}

/// What a press is answered.
pub(crate) struct Pressed {
    pub(crate) reply: Reply,
    /// When it was done, or none if it was not and is not.
    pub(crate) done: Option<Done>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Done {
    Now,
    /// It came once more, and only its answer is given again.
    Before,
}

enum Came {
    /// The phone was told that it was not done.
    Void,
    Done {
        /// A hash of the command and its arguments.
        what: u64,
        reply: Reply,
    },
}

impl Presses {
    pub(crate) fn new() -> Self {
        Self(Mutex::new(Run::new()))
    }

    /// The name of this run, which a press has to give.
    pub(crate) fn run(&self) -> String {
        self.lock().name.clone()
    }

    /// Begins another run, as when a real host is started again: it knows nothing of the one before.
    pub(crate) fn begins_anew(&self) {
        *self.lock() = Run::new();
    }

    /// What comes of `press`, which is `what`: `work` is done if it is new, and never otherwise.
    pub(crate) fn once(
        &self,
        phone: Key,
        press: &Press,
        what: (&str, &[u8]),
        work: impl FnOnce() -> Reply,
    ) -> Pressed {
        let what = hashed(what);
        let mut run = self.lock();
        if run.name != press.run {
            return not_started(NotStarted::AnotherRun).into();
        }
        let key = (phone, press.key.clone());
        match run.keys.get(&key) {
            Some(Came::Void) => return not_started(NotStarted::Void).into(),
            Some(Came::Done { what: done, .. }) if *done != what => {
                return not_started(NotStarted::NotThis).into();
            }
            Some(Came::Done { reply, .. }) => return Done::Before.with(reply.clone()),
            None if run.keys.len() >= MOST => return full().into(),
            None => {}
        }
        let reply = work();
        let done = Came::Done {
            what,
            reply: reply.clone(),
        };
        run.keys.insert(key, done);
        Done::Now.with(reply)
    }

    /// What came of `press`. If it was not done, it never will be.
    pub(crate) fn came_of(&self, phone: Key, press: &Press) -> CameOf {
        let mut run = self.lock();
        if run.name != press.run {
            return CameOf::AnotherRun;
        }
        let key = (phone, press.key.clone());
        match run.keys.get(&key) {
            Some(Came::Void) => CameOf::NotDone,
            Some(Came::Done { reply, .. }) => CameOf::Done {
                status: reply.status(),
                answer: reply.said(),
            },
            // "Not done" could not be promised, since the key could not be kept as void.
            None if run.keys.len() >= MOST => CameOf::AnotherRun,
            None => {
                run.keys.insert(key, Came::Void);
                CameOf::NotDone
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, Run> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Of a press that is not done.
impl From<Reply> for Pressed {
    fn from(reply: Reply) -> Self {
        Self { reply, done: None }
    }
}

impl Done {
    const fn with(self, reply: Reply) -> Pressed {
        Pressed {
            reply,
            done: Some(self),
        }
    }

    /// The line for who tries the app out, who sees by it that each press was done once: only the
    /// command, and never what it was called with.
    pub(crate) fn said(self, command: &str) -> String {
        match self {
            Self::Now => format!("Pressed: {command}"),
            Self::Before => format!("Pressed: {command}, again"),
        }
    }
}

impl Run {
    fn new() -> Self {
        Self {
            // Any random name does.
            name: SecretKey::generate().public().to_string(),
            keys: HashMap::new(),
        }
    }
}

/// `400`: a press with no key, or with one that no host takes.
pub(crate) fn unreadable() -> Reply {
    let (from, to) = (PRESS_KEY_LENGTH.start(), PRESS_KEY_LENGTH.end());
    let said = format!(
        "A press needs one key of {from} to {to} letters, digits and signs, and the one run it is \
         meant for."
    );
    Reply::refused(400, &said, None)
}

fn full() -> Reply {
    let said = "Too much of what you did here is still being done on the Mac. Wait for it, then do \
                this again.";
    Reply::refused(503, said, None)
}

fn not_started(why: NotStarted) -> Reply {
    let said = match why {
        NotStarted::Void => {
            "This came too late, after you were told that it was not done, so it was not done now \
             either. Do it again if you still want it."
        }
        NotStarted::AnotherRun => {
            "Swarmed was started again on the Mac since this was sent, so nothing was done now. \
             Look whether it was done before you do it again."
        }
        NotStarted::AnswerGone => {
            "This was done already. What the Mac answered then is no longer kept."
        }
        NotStarted::NotThis => {
            "Nothing was done: the name of this press was used before, for something else."
        }
    };
    Reply::refused(409, said, Some(why))
}

fn hashed(what: (&str, &[u8])) -> u64 {
    let mut hasher = DefaultHasher::new();
    what.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use swarmed_protocol::{CameOf, Press};

    use super::{Done, Presses};
    use crate::reply::Reply;

    const PHONE: [u8; 32] = [1; 32];

    fn press(presses: &Presses, key: &str) -> Press {
        Press {
            key: key.to_owned(),
            run: presses.run(),
        }
    }

    fn done() -> Reply {
        Reply::json(200, &json!("done"))
    }

    fn never() -> Reply {
        unreachable!("it is not to be done")
    }

    #[test]
    fn a_press_is_done_once_and_answered_the_same_again() {
        let presses = Presses::new();
        let press = press(&presses, "one");
        let first = presses.once(PHONE, &press, ("send", b"{}"), done);
        assert_eq!(
            (first.reply.said(), first.done),
            (json!("done"), Some(Done::Now))
        );
        let again = presses.once(PHONE, &press, ("send", b"{}"), never);
        assert_eq!(
            (again.reply.said(), again.done),
            (json!("done"), Some(Done::Before))
        );
        let came = CameOf::Done {
            status: 200,
            answer: json!("done"),
        };
        assert_eq!(presses.came_of(PHONE, &press), came);
        let other = presses.once(PHONE, &press, ("send", b"[]"), never);
        assert_eq!(
            (other.reply.status(), &other.reply.said()["press"]),
            (409, &json!("not_this"))
        );
        assert_eq!(other.done, None);
    }

    #[test]
    fn of_a_press_only_the_command_is_said() {
        assert_eq!(Done::Now.said("session_send"), "Pressed: session_send");
        assert_eq!(
            Done::Before.said("session_send"),
            "Pressed: session_send, again"
        );
    }

    #[test]
    fn a_press_that_was_said_not_to_be_done_is_never_done() {
        let presses = Presses::new();
        let press = press(&presses, "one");
        assert_eq!(presses.came_of(PHONE, &press), CameOf::NotDone);
        let late = presses.once(PHONE, &press, ("send", b"{}"), never);
        assert_eq!(
            (late.reply.status(), &late.reply.said()["press"]),
            (409, &json!("void"))
        );
        assert_eq!(late.done, None);
        let of_another = presses.once([2; 32], &press, ("send", b"{}"), done);
        assert_eq!(of_another.reply.said(), "done");
    }

    #[test]
    fn another_run_knows_nothing_of_the_one_before() {
        let presses = Presses::new();
        let press = press(&presses, "one");
        presses.once(PHONE, &press, ("send", b"{}"), done);
        presses.begins_anew();
        assert_eq!(presses.came_of(PHONE, &press), CameOf::AnotherRun);
        let again = presses.once(PHONE, &press, ("send", b"{}"), never);
        assert_eq!(again.reply.said()["press"], "another_run");
    }
}
