//! What a host tells a phone that is not connected to it, and what the two settle for that (#874).
//!
//! The app drops its connection as its user puts it away. So the host sends a **push**: a message
//! that Google's push service hands to the phone, encrypted for that phone alone. This is what
//! stands in one, and what the phone says at [`Door::Push`](crate::Door::Push) to get any. Neither
//! the encryption nor the sending is here.
//!
//! - **A push holds all that waits on the host, and no single event** ([`Waits`]). So the newest one
//!   says everything: one that was lost or came late does no harm, and an answer given on the host
//!   takes its notice off the phone.
//! - **One push ends it all** ([`Push::NotPaired`]): the last that a phone gets, once its user revoked it
//!   on the host. An app that is closed could learn of that in no other way. One that does not know the
//!   word does nothing, and hears it as it next calls.
//! - **Nothing from a conversation is in it** but, as a title, perhaps the beginning of the user's
//!   first message, by which a session is called that has no other. An entry has names, a kind and a
//!   time, and no field that an answer, a tool's name or what a tool was given could go into.
//! - **Every push has the same length** ([`PUSH_LENGTH`]), or its length would tell Google how much
//!   waits. It is filled up with spaces, which JSON may have behind it. The encryption could fill it
//!   up as well, but then each reader's own library would have to take that away again.
//! - **Nobody can be asked back as one is read.** So it names the protocol number it is written for,
//!   the one the phone picked when it was last connected, and what cannot be read costs as little as
//!   it can ([`Push::read`]).
//! - **Where a phone gets its pushes is a secret:** its address, its key and the secret beside them.
//!   With all three and the host's signing key, anybody could show notices on it. None of them is in
//!   a `Debug` or an error.

use std::collections::BTreeSet;
use std::fmt;

use data_encoding::BASE64URL_NOPAD;
use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::first::Unreadable;
use crate::numbers::SPOKEN;
use crate::shown::{self, shown_name};

/// How long every push is, in bytes, before it is encrypted.
pub const PUSH_LENGTH: usize = 2048;

/// Where a phone has the host forget its [`PushRegistration`], with `POST` and no body.
pub const PUSH_END_PATH: &str = "/end";

/// Where a phone asks for a sample, with `POST` and no body. A [`PushTried`] is the answer.
pub const PUSH_TRY_PATH: &str = "/try";

/// What a push says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Push {
    /// What waits on the host now, in place of all that it told the phone before.
    Waits(Waits),
    /// The sample that the phone's user asked for.
    Sample,
    /// The host's user revoked this phone. Nothing more comes from there.
    NotPaired,
    /// A kind this version does not know, or a [`Push::NotPaired`] that is not in its words. The app
    /// does nothing.
    Unknown,
}

/// All that waits for the user on a host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waits {
    /// Which of two pushes is the newer one: it is higher in each than in the one before.
    pub number: i64,
    /// The sessions that wait, the most pressing first.
    pub waits: Vec<Waiting>,
    /// How many more wait than `waits` has.
    pub more: usize,
}

/// One session that waits for the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waiting {
    /// The session, by its id on the host.
    pub session: i64,
    /// Its title. It may be empty, as every name here may.
    #[serde(deserialize_with = "shown::name")]
    pub title: String,
    /// The name of its repository. A chat has none.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "name_if_any"
    )]
    pub repository: Option<String>,
    /// The name of its task, or of the chat.
    #[serde(deserialize_with = "shown::name")]
    pub task: String,
    /// Why it waits.
    pub kind: WaitingKind,
    /// When it came to wait in this way, in seconds since 1970. That the user looks at it does not
    /// move this, so the same session with the same kind and time is the same notice.
    pub since: i64,
    /// Whether the user has seen already that it waits, in the app or at the host, so that the phone
    /// shows it without a sound.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quiet: bool,
}

/// Why a session waits for the user, the most pressing first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitingKind {
    /// It asks for a decision.
    NeedsYou,
    /// Its agent stopped with an error.
    Failed,
    /// Its agent has finished, and nobody has looked at the answer yet.
    Finished,
}

/// How notices stand for the phone that asks, as the host answers `GET /`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushStanding {
    /// Whether the host's user has turned them on there.
    pub on: bool,
    /// The public half of the key that the host signs its pushes with, by which the phone gets an
    /// address that takes pushes from this host alone. None while they are off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<PushKey>,
    /// Whether the host has an address of this phone's that still works, as far as it knows.
    pub registered: bool,
}

/// Where and how a phone gets its pushes, which it says with `POST /`.
///
/// It takes the place of what the phone said before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushRegistration {
    /// Where the host sends them.
    pub address: PushAddress,
    /// The key of the host's that the phone got this address for, as [`PushStanding`] had it. The push
    /// service takes there what is signed with that key alone, so a host that has another one by now
    /// does not take the address.
    pub signer: PushKey,
    /// The public half of the key that they are encrypted for, which the phone made for this alone.
    pub key: PushKey,
    /// What the phone made up beside the key, so that knowing that one is not enough.
    pub secret: PushSecret,
    /// The kinds that the phone's user turned off there, and which are not sent. A kind that this
    /// version does not know is left out: it sends none of that.
    #[serde(default, deserialize_with = "known_kinds")]
    pub off: BTreeSet<WaitingKind>,
}

/// What came of a sample, as the host answers `POST /try`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum PushTried {
    /// The push service took it, and will hand it to the phone.
    Sent,
    /// The push service does not know the phone's address any more, so the phone has to register
    /// again.
    Gone,
    /// The host did not reach the push service, or that did not take it now.
    NotReached,
    /// An outcome this version does not know, or cannot read: nobody can say whether a sample
    /// comes.
    #[serde(other)]
    Unknown,
}

/// The address that a phone gets its pushes at.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PushAddress(String);

/// Bytes that are shown nowhere. In JSON they are text, in base64url without padding.
#[derive(Clone, PartialEq, Eq)]
pub struct HiddenBytes<const LENGTH: usize>([u8; LENGTH]);

/// The public half of a key on the curve P-256: a point, uncompressed. Whether the bytes are one is
/// for whoever uses them to see.
pub type PushKey = HiddenBytes<65>;

/// What a phone made up beside its key: the authentication secret of RFC 8291.
pub type PushSecret = HiddenBytes<16>;

/// A push as it crosses, with its `List` of what waits.
#[derive(Serialize, Deserialize)]
#[serde(tag = "push", rename_all = "snake_case")]
enum Crossing<List> {
    Waits {
        protocol: u32,
        number: i64,
        waits: List,
        #[serde(default, skip_serializing_if = "is_default")]
        more: usize,
    },
    Sample {
        protocol: u32,
    },
    NotPaired {
        #[serde(default, deserialize_with = "number_if_any")]
        protocol: Option<u32>,
    },
    #[serde(other)]
    Unknown,
}

impl Push {
    /// The push in the words of this `protocol` number, as it is encrypted.
    ///
    /// Each name is cut to one line. The entries are taken in their order for as long as they fit,
    /// and those left over are added to `more`.
    #[must_use]
    pub fn written(&self, protocol: u32) -> [u8; PUSH_LENGTH] {
        let body = match self {
            Self::Waits(waits) => waits.fitted(protocol),
            Self::Sample => json(&Crossing::<()>::Sample { protocol }),
            Self::NotPaired => json(&Crossing::<()>::NotPaired {
                protocol: Some(protocol),
            }),
            Self::Unknown => json(&Crossing::<()>::Unknown),
        };
        let mut filled = [b' '; PUSH_LENGTH];
        for (place, byte) in filled.iter_mut().zip(body) {
            *place = byte;
        }
        filled
    }

    /// Reads a push once it is decrypted.
    ///
    /// An entry that cannot be read, or that waits for something this version does not know, costs
    /// only itself. [`Unreadable`] is a push from which nobody can tell what waits, though something
    /// may: one that is none, one for a protocol number this version does not speak, and one that
    /// says that something waits and has no entry that can be read.
    ///
    /// The app forgets the host at [`Push::NotPaired`], so that counts only in the words of a number
    /// this version speaks. In any other it is [`Push::Unknown`] and never [`Unreadable`]: a host that
    /// has ended the pairing does not say that something waits.
    pub fn read(body: &[u8]) -> Result<Self, Unreadable> {
        // Serde would take a list for a push too, by what stands first in it.
        if !body.trim_ascii_start().starts_with(b"{") {
            return Err(Unreadable);
        }
        let crossed: Crossing<Vec<Value>> = serde_json::from_slice(body).map_err(|_| Unreadable)?;
        match crossed {
            Crossing::Waits {
                protocol,
                number,
                waits,
                more,
            } if SPOKEN.contains(&protocol) => Waits::known(number, &waits, more).map(Self::Waits),
            Crossing::Waits { .. } => Err(Unreadable),
            Crossing::Sample { .. } => Ok(Self::Sample),
            Crossing::NotPaired {
                protocol: Some(protocol),
            } if SPOKEN.contains(&protocol) => Ok(Self::NotPaired),
            Crossing::NotPaired { .. } | Crossing::Unknown => Ok(Self::Unknown),
        }
    }
}

impl Waits {
    /// What of it can be read, unless something waits and nothing says what.
    fn known(number: i64, listed: &[Value], more: usize) -> Result<Self, Unreadable> {
        let waits: Vec<Waiting> = each_known(listed);
        let something_waits = more > 0 || !listed.is_empty();
        if waits.is_empty() && something_waits {
            return Err(Unreadable);
        }
        Ok(Self {
            number,
            waits,
            more,
        })
    }

    /// As JSON of [`PUSH_LENGTH`] at most, with the first of the entries and the rest counted.
    fn fitted(&self, protocol: u32) -> Vec<u8> {
        let shown: Vec<Waiting> = self.waits.iter().map(Waiting::shown).collect();
        let with_the_first = |kept: usize| {
            json(&Crossing::Waits {
                protocol,
                number: self.number,
                waits: &shown[..kept],
                more: self.more.saturating_add(shown.len() - kept),
            })
        };
        // An entry is longer than what it takes off the count, so each of these is longer than the
        // one before.
        (1..=shown.len())
            .map(with_the_first)
            .take_while(|body| body.len() <= PUSH_LENGTH)
            .last()
            .unwrap_or_else(|| with_the_first(0))
    }
}

impl Waiting {
    /// The same with its names as they can be shown.
    fn shown(&self) -> Self {
        Self {
            title: shown_name(&self.title),
            repository: self.repository.as_deref().map(shown_name),
            task: shown_name(&self.task),
            ..self.clone()
        }
    }
}

impl PushStanding {
    /// Reads the answer's body. Notices that are on without a key are none that a phone could
    /// register for, so that is not readable either.
    pub fn read(body: &[u8]) -> Result<Self, Unreadable> {
        let standing: Self = serde_json::from_slice(body).map_err(|_| Unreadable)?;
        if standing.on && standing.key.is_none() {
            return Err(Unreadable);
        }
        Ok(standing)
    }
}

impl PushRegistration {
    /// Reads the request's body. Where the address leads and whether the key is one is not looked
    /// at.
    pub fn read(body: &[u8]) -> Result<Self, Unreadable> {
        serde_json::from_slice(body).map_err(|_| Unreadable)
    }
}

impl PushTried {
    /// Reads the answer's body. What cannot be read counts as [`PushTried::Unknown`].
    #[must_use]
    pub fn read(body: &[u8]) -> Self {
        serde_json::from_slice(body).unwrap_or(Self::Unknown)
    }
}

impl PushAddress {
    /// The address, as the phone's push service gave it out.
    #[must_use]
    pub fn new(address: impl Into<String>) -> Self {
        Self(address.into())
    }

    /// The address itself, to be sent to and stored, and never shown.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for PushAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PushAddress(..)")
    }
}

impl<const LENGTH: usize> HiddenBytes<LENGTH> {
    /// These bytes, to be shown nowhere from now on.
    #[must_use]
    pub const fn new(bytes: [u8; LENGTH]) -> Self {
        Self(bytes)
    }

    /// The bytes themselves.
    #[must_use]
    pub const fn bytes(&self) -> &[u8; LENGTH] {
        &self.0
    }

    /// What [`HiddenBytes::written`] wrote, or none for anything else.
    #[must_use]
    pub fn read(written: &str) -> Option<Self> {
        let bytes = BASE64URL_NOPAD.decode(written.as_bytes()).ok()?;
        bytes.try_into().ok().map(Self)
    }

    /// The bytes as text, in base64url without padding.
    #[must_use]
    pub fn written(&self) -> String {
        BASE64URL_NOPAD.encode(&self.0)
    }
}

impl<const LENGTH: usize> fmt::Debug for HiddenBytes<LENGTH> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HiddenBytes(..)")
    }
}

impl<const LENGTH: usize> Serialize for HiddenBytes<LENGTH> {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&self.written())
    }
}

impl<'de, const LENGTH: usize> Deserialize<'de> for HiddenBytes<LENGTH> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let written = String::deserialize(from)?;
        // Without the text itself, which an error would carry to whoever prints it.
        Self::read(&written).ok_or_else(|| D::Error::custom("not the bytes that are due"))
    }
}

/// A push as JSON.
fn json(push: &impl Serialize) -> Vec<u8> {
    // Text, numbers, and lists and maps of them always have a form in JSON.
    serde_json::to_vec(push).unwrap_or_default()
}

/// Those of a list that this version knows. What else stands in it costs only itself.
fn each_known<Known: DeserializeOwned, All: FromIterator<Known>>(listed: &[Value]) -> All {
    let known = listed.iter().map(Known::deserialize);
    known.filter_map(Result::ok).collect()
}

fn known_kinds<'de, D: Deserializer<'de>>(from: D) -> Result<BTreeSet<WaitingKind>, D::Error> {
    Ok(each_known(&Vec::deserialize(from)?))
}

fn name_if_any<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    let written = Option::<String>::deserialize(from)?;
    Ok(written.as_deref().map(shown_name))
}

/// A protocol number, or none for anything else that stands in its place.
fn number_if_any<'de, D: Deserializer<'de>>(from: D) -> Result<Option<u32>, D::Error> {
    Ok(u32::deserialize(Value::deserialize(from)?).ok())
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{
        PUSH_LENGTH, Push, PushAddress, PushKey, PushRegistration, PushSecret, PushStanding,
        PushTried, Waiting, WaitingKind, Waits,
    };
    use crate::first::Unreadable;
    use crate::shown::{NAME_LENGTH, shown_name};

    fn waiting(session: i64, name: &str) -> Waiting {
        Waiting {
            session,
            title: name.into(),
            repository: Some(name.into()),
            task: name.into(),
            kind: WaitingKind::NeedsYou,
            since: 1_798_279_200,
            quiet: false,
        }
    }

    fn all(waits: Vec<Waiting>) -> Waits {
        Waits {
            number: 1_798_279_215_000,
            waits,
            more: 0,
        }
    }

    /// `waits` as the phone reads what the host wrote of it.
    fn crossed(waits: &Waits) -> Waits {
        let written = Push::Waits(waits.clone()).written(1);
        match Push::read(&written) {
            Ok(Push::Waits(read)) => read,
            other => panic!("read as {other:?}"),
        }
    }

    fn read(push: &Value) -> Result<Push, Unreadable> {
        Push::read(push.to_string().as_bytes())
    }

    /// A push with these entries, as a host may write it.
    fn listing(waits: &Value) -> Value {
        json!({ "push": "waits", "protocol": 1, "number": 7, "waits": waits })
    }

    /// Names that take the most room in every way there is, and those that are cut to nothing.
    fn awkward_names() -> Vec<String> {
        [
            "a",
            "\"",
            "\\",
            "\u{1}",
            "\n",
            "\u{7f}",
            "\u{2028}",
            "\u{202e}",
            "é",
            "手",
            "\u{1f339}",
            "\u{10ffff}",
            "</script>",
            "\\u0000\"}]",
        ]
        .into_iter()
        .flat_map(|part| [1, NAME_LENGTH, 500].map(|times| part.repeat(times)))
        .chain([String::new()])
        .collect()
    }

    #[test]
    fn a_push_is_json_and_then_spaces_whatever_it_says() {
        let many = all((0..300).map(|id| waiting(id, "Fix the login")).collect());
        let pushes = [
            Push::Waits(all(Vec::new())),
            Push::Waits(all(vec![waiting(1, "Fix the login")])),
            Push::Waits(many),
            Push::Sample,
            Push::NotPaired,
            Push::Unknown,
        ];
        for push in pushes {
            let written = push.written(1);
            let body = written.trim_ascii_end();
            assert!(body.len() < PUSH_LENGTH, "{push:?}");
            assert_eq!((body.first(), body.last()), (Some(&b'{'), Some(&b'}')));
            assert!(written[body.len()..].iter().all(|byte| *byte == b' '));
            assert_eq!(Push::read(&written), Push::read(body), "{push:?}");
        }
    }

    #[test]
    fn a_list_that_fits_is_read_as_it_was_written() {
        let chat = Waiting {
            repository: None,
            kind: WaitingKind::Finished,
            quiet: true,
            ..waiting(2, "Which roses need the least water?")
        };
        let waits = all(vec![waiting(1, "Fix the login"), chat]);
        assert_eq!(crossed(&waits), waits);
        assert_eq!(crossed(&all(Vec::new())), all(Vec::new()));
    }

    /// The first entries stay in their order, everything else is counted, and one more would not
    /// have fitted: held for names of every length that JSON makes of them.
    #[test]
    fn as_many_entries_as_fit_are_written_and_the_rest_is_counted() {
        for name in awkward_names() {
            let waits = all((0..100).map(|id| waiting(id, &name)).collect());
            let read = crossed(&waits);
            let kept = read.waits.len();
            assert!(kept > 0, "{name:?}");
            assert_eq!(kept + read.more, 100, "{name:?}");

            let shown = shown_name(&name);
            let first = (0..100).map(|id| waiting(id, &shown));
            assert!(read.waits.iter().cloned().eq(first.take(kept)), "{name:?}");

            let taken = Push::Waits(waits).written(1).trim_ascii_end().len();
            let next = waiting(i64::try_from(kept).expect("a small number"), &shown);
            let next = serde_json::to_vec(&next).expect("has a form in JSON");
            let with_the_next = taken + b",".len() + next.len();
            assert!(with_the_next > PUSH_LENGTH, "{name:?}");
        }
    }

    /// Else a push could say that something waits and not what, which no phone can read.
    #[test]
    fn one_entry_always_fits() {
        for name in awkward_names() {
            let longest = Waiting {
                session: i64::MIN,
                since: i64::MIN,
                quiet: true,
                ..waiting(0, &name)
            };
            let waits = Waits {
                number: i64::MIN,
                waits: vec![longest.clone(), longest.clone(), longest],
                more: usize::MAX,
            };
            let written = Push::Waits(waits).written(u32::MAX);
            let push: Value = serde_json::from_slice(&written).expect("JSON");
            let kept = push["waits"].as_array().map(Vec::len);
            assert!(kept > Some(0), "{name:?}");
            assert_eq!(push["more"], json!(usize::MAX), "{name:?}");
        }
    }

    #[test]
    fn what_was_left_out_before_is_counted_too() {
        let waits = Waits {
            more: 3,
            ..all((0..100).map(|id| waiting(id, "Fix the login")).collect())
        };
        let read = crossed(&waits);
        assert_eq!(read.waits.len() + read.more, 103);
    }

    /// An agent can choose a title, and whoever writes a push may write anything.
    #[test]
    fn a_name_is_one_line_on_both_sides() {
        let name = "Fix\u{1b}[2J the\nlogin\u{202e}";
        let written = Push::Waits(all(vec![waiting(1, name)])).written(1);
        let text = String::from_utf8(written.to_vec()).expect("JSON is text");
        assert_eq!(text.matches("Fix[2J the login\"").count(), 3, "{text}");

        let entry = json!([{ "session": 1, "title": name, "repository": name, "task": name,
            "kind": "needs_you", "since": 1_798_279_200 }]);
        let Ok(Push::Waits(read)) = read(&listing(&entry)) else {
            panic!("not read as a list");
        };
        assert_eq!(read.waits, [waiting(1, "Fix[2J the login")]);
    }

    #[test]
    fn an_entry_that_cannot_be_read_costs_only_itself() {
        let sound = json!({ "session": 1, "title": "a", "repository": "a", "task": "a",
            "kind": "needs_you", "since": 1_798_279_200 });
        let mut broken = vec![Value::Null, json!(7), json!("a"), json!([]), json!({})];
        for field in ["session", "title", "task", "kind", "since"] {
            let mut without = sound.clone();
            without.as_object_mut().expect("an object").remove(field);
            broken.push(without);
        }
        for (field, value) in [
            ("kind", json!("checks_failed")),
            ("kind", json!("Failed")),
            ("session", json!("1")),
            ("repository", json!(7)),
            ("since", json!(1.5)),
        ] {
            let mut other = sound.clone();
            other[field] = value;
            broken.push(other);
        }
        for entry in broken {
            let beside = read(&listing(&json!([entry, sound, entry])));
            let kept = Waits {
                number: 7,
                ..all(vec![waiting(1, "a")])
            };
            assert_eq!(beside, Ok(Push::Waits(kept)), "{entry}");
            let alone = read(&listing(&json!([entry])));
            assert_eq!(alone, Err(Unreadable), "{entry}");
        }
    }

    /// Taken for an empty list, one that only counts would take every notice off the phone.
    #[test]
    fn an_empty_list_takes_everything_away_only_if_nothing_is_counted() {
        let none = Waits {
            number: 7,
            ..all(Vec::new())
        };
        let mut push = listing(&json!([]));
        assert_eq!(read(&push), Ok(Push::Waits(none)));
        push["more"] = json!(2);
        assert_eq!(read(&push), Err(Unreadable));
    }

    /// A later host may send what this version knows nothing of, and the app then does nothing.
    #[test]
    fn a_kind_of_push_that_nobody_knows_is_told_from_one_that_cannot_be_read() {
        for unknown in [
            json!({ "push": "later", "protocol": 1 }),
            json!({ "push": "later", "protocol": 90, "number": 7, "waits": "all" }),
            json!({ "push": "Waits", "protocol": 1, "number": 7, "waits": [] }),
            json!({ "push": "" }),
        ] {
            assert_eq!(read(&unknown), Ok(Push::Unknown), "{unknown}");
        }
        for unreadable in [
            json!({ "push": 7, "protocol": 1 }),
            json!({ "protocol": 1, "number": 7, "waits": [] }),
            json!({ "push": "waits", "number": 7, "waits": [] }),
            json!({ "push": "waits", "protocol": 1, "waits": [] }),
            json!({ "push": "waits", "protocol": 1, "number": 7 }),
            json!({ "push": "waits", "protocol": 1, "number": 7, "waits": {} }),
            json!({ "push": "waits", "protocol": 1, "number": 7, "waits": [], "more": -1 }),
            json!("waits"),
            json!([]),
        ] {
            assert_eq!(read(&unreadable), Err(Unreadable), "{unreadable}");
        }
        for nothing in [&b""[..], b"    ", b"waits", &[0xff, 0xfe]] {
            assert_eq!(Push::read(nothing), Err(Unreadable));
        }
    }

    /// The app deletes what it has of the host for good at this word, so nothing that only looks like it
    /// counts. Nor may any of these be taken for something that waits.
    #[test]
    fn only_the_word_itself_in_a_number_that_is_spoken_says_not_paired() {
        let written = Push::NotPaired.written(1);
        assert_eq!(
            written.trim_ascii_end(),
            br#"{"push":"not_paired","protocol":1}"#
        );
        assert_eq!(Push::read(&written), Ok(Push::NotPaired));
        let of_a_later_host = json!({ "push": "not_paired", "protocol": 1, "since": 7 });
        assert_eq!(read(&of_a_later_host), Ok(Push::NotPaired));

        for number in [0, 90, u32::MAX] {
            let written = Push::NotPaired.written(number);
            assert_eq!(Push::read(&written), Ok(Push::Unknown), "{number}");
        }
        for other in [
            json!({ "push": "not_paired" }),
            json!({ "push": "not_paired", "protocol": null }),
            json!({ "push": "not_paired", "protocol": "1" }),
            json!({ "push": "not_paired", "protocol": -1 }),
            json!({ "push": "not_paired", "protocol": 1.5 }),
            json!({ "push": "not_paired", "protocol": [1] }),
            json!({ "push": "not_paired", "protocol": u64::MAX }),
            json!({ "push": "Not_Paired", "protocol": 1 }),
            json!({ "push": "not_paired ", "protocol": 1 }),
        ] {
            assert_eq!(read(&other), Ok(Push::Unknown), "{other}");
        }
        for none in [
            r#"["not_paired",1]"#,
            r#"["not_paired",{"protocol":1}]"#,
            r#"{"not_paired":{"protocol":1}}"#,
            r#"{"later":{"push":"not_paired","protocol":1}}"#,
            r#"{"push":"waits","push":"not_paired","protocol":1}"#,
            r#"{"push":"not_paired","protocol":1}{}"#,
            r#"{"push":"not_paired","protocol":1"#,
        ] {
            assert_ne!(Push::read(none.as_bytes()), Ok(Push::NotPaired), "{none}");
        }
    }

    /// After a break the same words may mean something else.
    #[test]
    fn a_list_for_a_number_that_is_not_spoken_is_not_read() {
        let mut push = listing(&json!([]));
        push["protocol"] = json!(90);
        assert_eq!(read(&push), Err(Unreadable));
    }

    fn registration() -> Value {
        let halves = |at: usize| if at < 33 { 0x55 } else { 0x66 };
        json!({
            "address": "https://fcm.googleapis.com/fcm/send/made-up",
            "signer": PushKey::new([0x44; 65]).written(),
            "key": PushKey::new(std::array::from_fn(halves)).written(),
            "secret": PushSecret::new([0x77; 16]).written(),
            "off": ["finished"],
        })
    }

    fn registered(registration: &Value) -> Result<PushRegistration, Unreadable> {
        PushRegistration::read(registration.to_string().as_bytes())
    }

    #[test]
    fn a_kind_turned_off_that_nobody_knows_is_left_out() {
        let off = |off: Value| {
            let mut body = registration();
            body["off"] = off;
            registered(&body).map(|read| read.off.into_iter().collect::<Vec<_>>())
        };
        let (failed, finished) = (WaitingKind::Failed, WaitingKind::Finished);
        assert_eq!(
            off(json!(["finished", "failed"])),
            Ok(vec![failed, finished])
        );
        let more = json!(["later", 7, "finished", null, "finished"]);
        assert_eq!(off(more), Ok(vec![finished]));
        assert_eq!(off(json!([])), Ok(Vec::new()));
        assert_eq!(off(json!("finished")), Err(Unreadable));

        let mut without = registration();
        without.as_object_mut().expect("an object").remove("off");
        assert_eq!(registered(&without).map(|read| read.off.len()), Ok(0));
    }

    #[test]
    fn a_registration_without_all_it_always_has_is_refused() {
        let whole = registration();
        assert!(registered(&whole).is_ok());
        for field in ["address", "signer", "key", "secret"] {
            let mut without = whole.clone();
            without.as_object_mut().expect("an object").remove(field);
            assert_eq!(registered(&without), Err(Unreadable), "without {field}");
        }
    }

    #[test]
    fn a_key_or_a_secret_is_read_from_its_own_text_alone() {
        let secret = PushSecret::new([0x77; 16]);
        let written = secret.written();
        assert_eq!(PushSecret::read(&written), Some(secret));
        assert_eq!(PushKey::new([0x55; 65]).written().len(), 87);
        for other in [
            String::new(),
            written[4..].to_string(),
            format!("{written}AAAA"),
            format!("{written}=="),
            format!(" {written}"),
            written.replacen('d', "+", 1),
            PushKey::new([0x77; 65]).written(),
        ] {
            assert_eq!(PushSecret::read(&other), None, "{other:?}");
            let mut broken = registration();
            broken["secret"] = json!(other);
            assert_eq!(registered(&broken), Err(Unreadable), "{other:?}");
        }
    }

    #[test]
    fn notices_that_are_on_without_a_key_are_not_readable() {
        let read = |standing: Value| PushStanding::read(standing.to_string().as_bytes());
        let off = PushStanding {
            on: false,
            key: None,
            registered: true,
        };
        assert_eq!(read(json!({ "on": false, "registered": true })), Ok(off));
        for unreadable in [
            json!({ "on": true, "registered": true }),
            json!({ "on": true, "key": null, "registered": true }),
            json!({ "on": true, "key": "short", "registered": true }),
            json!({ "on": false }),
            json!({ "registered": true }),
        ] {
            assert_eq!(read(unreadable.clone()), Err(Unreadable), "{unreadable}");
        }
    }

    /// Taken for "sent", any of these would have the user wait for a notice that never comes.
    #[test]
    fn what_came_of_a_sample_is_said_by_a_known_word_alone() {
        for unknown in [
            json!({ "outcome": "later" }),
            json!({ "outcome": 7 }),
            json!({ "sent": true }),
            json!("sent"),
        ] {
            let read = PushTried::read(unknown.to_string().as_bytes());
            assert_eq!(read, PushTried::Unknown, "{unknown}");
        }
        assert_eq!(PushTried::read(b""), PushTried::Unknown);
    }

    /// Neither as they are, nor as the numbers that a list of bytes is shown as.
    #[test]
    fn debug_shows_no_address_key_or_secret() {
        let body = registration();
        let registration = registered(&body).expect("a registration");
        let standing = PushStanding {
            on: true,
            key: Some(registration.key.clone()),
            registered: true,
        };
        let shown = [
            format!("{registration:?} {registration:#?}"),
            format!("{standing:?} {standing:#?}"),
            format!("{:?}", registration.address),
            format!("{:?} {:?}", registration.key, registration.secret),
        ]
        .concat();
        for field in ["address", "signer", "key", "secret"] {
            let written = body[field].as_str().expect("a text");
            assert!(!shown.contains(written), "{field}: {shown}");
        }
        for part in ["googleapis", "made-up", "68", "85", "102", "119", "0x"] {
            assert!(!shown.contains(part), "{part}: {shown}");
        }
        assert!(shown.contains("PushAddress(..)"), "{shown}");
    }

    /// Whoever reads one of them alone gets an error of serde's, which may be printed.
    #[test]
    fn no_error_shows_an_address_key_or_secret() {
        let marked = json!("made-up-mark");
        let error = |shown: Result<(), serde_json::Error>| shown.expect_err("no key").to_string();
        for shown in [
            error(serde_json::from_value::<PushKey>(marked.clone()).map(drop)),
            error(serde_json::from_value::<PushSecret>(marked.clone()).map(drop)),
            error(serde_json::from_value::<PushAddress>(json!([marked])).map(drop)),
        ] {
            assert!(!shown.contains("made-up-mark"), "{shown}");
        }
        assert_eq!(Unreadable.to_string(), "the message could not be read");
    }
}
