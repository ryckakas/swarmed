//! What is said of the phone app, in the words the command and Settings share.
//!
//! How its way in stands, how a pairing goes, how a phone is connected, whether its app or this
//! Swarmed has to be updated, and how its notices stand. The command prints these words
//! (`phone_pairing.rs`, `serve.rs` and `pairing.rs` in `crates/cli`), and Settings shows them
//! (`phone_settings.rs`), so that nobody is told the same thing in two ways.
//!
//! - **What to do next is each front end's own.** A terminal names a command, and a window a switch
//!   beside the text. So what is said for both ends before that, or takes it.
//! - **A name a phone gave itself is a stranger's.** It is passed in as the core keeps it, one
//!   short line of what can be seen, and is always said to be what the phone calls itself. The
//!   command makes it printable once more.
//! - **Nothing here is a secret.** Neither a pairing code nor the host ID is ever handed to a
//!   function here.

use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::error::Error;
use crate::{PhoneAppMark, PhoneConnection, PhonePairingStage, PhonePush, PhoneUnserved, PhoneWay};

/// For how many seconds no relay, or no word from the Swarmed that answers phones, is nothing to
/// speak of: both take a moment always.
pub const PATIENCE: i64 = 10;

/// Said as a pairing begins.
pub const CODE_COMES: &str = "The code appears here once a relay answers.";

/// Why no relay may have answered, for [`PhoneConnection::NoRelay`], when nothing is known of it:
/// a name that does not exist and a machine that is offline look the same.
pub const NOTHING_HEARD: &str = "this Mac may be offline, its network may block relays, or their \
                                 addresses may be wrong";

/// Said when no relay has answered for longer than [`PATIENCE`], with [`NOTHING_HEARD`] as why.
pub const CONNECTING: &str = "No relay has answered yet, so no phone can connect: this Mac may be \
                              offline, its network may block relays, or their addresses may be \
                              wrong. It is tried again by itself.";

/// Said when the Swarmed that keeps house has said nothing of a pairing for longer than
/// [`PATIENCE`].
pub const UNHEARD: &str = "The Swarmed that is open has not noticed this pairing. It is probably an \
                           older version, which cannot pair phones: update it, or quit it and open \
                           it again if it was updated while it ran.";

/// Said after what stands in the way, once the code was shown.
pub const TIME_GOES_ON: &str = "The code's time goes on meanwhile.";

/// Said with the code.
pub const FOR_YOU_ALONE: &str = "The code is for your own phone alone: show it to nobody.";

/// Said with the code, for whoever scans it with a phone that is paired.
pub const KNOWN_ALREADY: &str = "A phone that is paired with this Mac already only takes over its \
                                 relays by the code.";

/// Said once a phone has used the code up.
pub const SCANNED: &str = "A phone has scanned the code. A number to compare appears here in a \
                           moment.";

/// Said with the question whether the numbers are the same, right after the phone's name.
pub const BY_THE_NUMBER: &str = "Anyone can choose that name, so go by the number alone. It has to \
                                 be on your own phone right now.";

/// Said of a yes while phones were not answered, which they still are not.
pub const YES_WAITS: &str = "Your yes did not count: you are asked again once phones can reach this \
                             Mac.";

/// Said of a yes while phones were not answered, which they are again.
pub const YES_ASKED_AGAIN: &str = "Your yes did not count, because phones could not reach this Mac at \
                                   that moment. So you are asked again.";

/// Why a pairing paired nobody that its front end ended, without the word before it.
pub const STOPPED: &str = "ended before a new phone was paired. The code pairs nobody any more";

/// How the way in stands while the phone app is on and nobody needs it.
pub const CLOSED: &str = "The phone app is on. Its way in is closed until a phone is paired or a \
                          pairing code waits.";

/// How the way in stands while it is being opened.
pub const OPENING: &str = "The way in for the phone app is being opened: it connects to a relay.";

/// Why there is no relay to go to, for [`PhoneConnection::CouldNotOpen`]: the user names some, and
/// none of them can be used. Which and why is among the problems of the settings.
pub const NO_USABLE_RELAY: &str = "none of the addresses in remote_relays can be used, and the \
                                   default relays do not stand in for them";

/// Why nobody answers phones, without what to do about it and the full stop.
#[must_use]
pub const fn unserved(why: PhoneUnserved) -> &'static str {
    match why {
        PhoneUnserved::RemoteAccessOff => "Remote access is off, so no phone can reach this Mac",
        PhoneUnserved::PhoneAppOff => {
            "The phone app was turned off, so no phone can reach this Mac"
        }
        PhoneUnserved::NoHouse => "No Swarmed is open to answer the phone",
    }
}

/// Why no phone can connect while the way in stands like this, or none if one can or if it is only
/// not known yet.
#[must_use]
pub fn no_way_in(stands: &PhoneConnection) -> Option<String> {
    match stands {
        PhoneConnection::Off | PhoneConnection::Connecting | PhoneConnection::Relay { .. } => None,
        PhoneConnection::NoRelay { since, why } => Some(format!(
            "No relay has answered since {}, so no phone can connect: {why}. It is tried again by \
             itself.",
            clock(*since)
        )),
        PhoneConnection::RelayRefuses { since, relay } => Some(format!(
            "The relay {relay} has refused this version of Swarmed since {}, so no phone can \
             connect: update Swarmed. It is tried again by itself.",
            clock(*since)
        )),
        PhoneConnection::HostKey(why) => Some(format!("No phone can connect: {why}.")),
        PhoneConnection::CouldNotOpen(why) => Some(format!(
            "No phone can connect: {why}. It is tried again every few seconds."
        )),
    }
}

/// How the way in for phones stands, while it is wanted.
#[must_use]
pub fn way_in(stands: &PhoneConnection) -> String {
    if let PhoneConnection::Relay { relay } = stands {
        return format!("Phones reach this Mac from any network, by the relay {relay}");
    }
    no_way_in(stands).unwrap_or_else(|| OPENING.to_string())
}

/// How the way in stands that is at `relay`, which is not in the list any more.
///
/// An endpoint that is opened anew goes by the new list at once, proven or not, and phones know only
/// the old one until then. Nothing is said of whether they were told: for a moment they were, and
/// this host is still there.
#[must_use]
pub fn still_at(relay: &str) -> String {
    format!(
        "This Mac is still at the relay {relay}, which is not in the list. It goes over once a relay \
         in the list answers. Until then, keep Swarmed running and the phone app on, or your phones \
         may not find this Mac."
    )
}

/// How the way in stands while the user names relays and none can be used.
#[must_use]
pub fn no_usable_relay(stands: &PhoneConnection) -> String {
    match stands {
        PhoneConnection::Relay { relay } => format!(
            "Nothing has changed for your phones, since {NO_USABLE_RELAY}: they reach this Mac by \
             the relay {relay}, as before."
        ),
        // Nobody gets in at any relay.
        PhoneConnection::HostKey(_) => way_in(stands),
        _ => format!("No phone can connect: {NO_USABLE_RELAY}."),
    }
}

/// How a phone that is connected is connected.
#[must_use]
pub const fn connected(way: PhoneWay) -> &'static str {
    match way {
        PhoneWay::Direct => "Connected directly",
        PhoneWay::Relay => "Connected through a relay",
    }
}

/// How the notices of a phone stand, which it gets while its app is closed or locked.
#[must_use]
pub const fn notices(push: PhonePush) -> &'static str {
    match push {
        PhonePush::On => "Notices on",
        PhonePush::Lost => "Notices stopped: open the app on this phone once",
        PhonePush::UnusableKey => {
            "Notices stopped: phone-push.key cannot be used. Delete it in the data directory, then \
             open the app on this phone once"
        }
    }
}

/// Said after what has to be updated ([`to_update`]) while the phone is not connected: it may have
/// a newer app by now. One that is too old or too new never gets in, so it only tried to.
#[must_use]
pub const fn when_last_heard(mark: PhoneAppMark) -> &'static str {
    match mark {
        PhoneAppMark::AppBehind | PhoneAppMark::HostBehind => "As of its last connection.",
        PhoneAppMark::AppTooOld | PhoneAppMark::HostTooOld => "As of its last try to connect.",
    }
}

/// What has to be updated, a phone app or this Swarmed, and what happens until then.
///
/// "Here" and not "on this Mac": the host may be a server that runs `swarmed serve`.
#[must_use]
pub const fn to_update(mark: PhoneAppMark) -> &'static str {
    match mark {
        PhoneAppMark::AppTooOld => {
            "Too old for this Swarmed, so it cannot connect. Install a newer phone app on it."
        }
        PhoneAppMark::AppBehind => {
            "Works now, but will stop working with a later update of Swarmed. Install a newer phone \
             app on it in time."
        }
        PhoneAppMark::HostTooOld => {
            "Newer than this Swarmed, so it cannot connect. Update Swarmed here."
        }
        PhoneAppMark::HostBehind => {
            "Works now, but a later phone app will not work with this Swarmed. Update Swarmed here in \
             time."
        }
    }
}

/// That how a pairing stands could not be told, because of `error`.
#[must_use]
pub fn unread(error: &Error) -> String {
    format!("How the pairing stands cannot be read, which is tried again: {error}")
}

/// What a phone that asks to be paired shows too.
#[must_use]
pub fn asks(number: &str) -> String {
    format!("A phone asks to be paired. Its number is {number}.")
}

/// When the right answer to the question is a no, which is given as `no` says, such as "answer no".
#[must_use]
pub fn another_number(no: &str) -> String {
    format!(
        "If your phone shows another number, or none, {no}: then somebody else has used the code."
    )
}

/// Why no phone was paired, now that a pairing has ended as `ended`, to go on after "no phone was
/// paired: " and without the full stop. `front_end` is what was looking at it, such as "this
/// command".
#[must_use]
pub fn why_none(ended: &PhonePairingStage, front_end: &str) -> String {
    match ended {
        PhonePairingStage::Refused => {
            "you said no, so the phone was refused. The code is used up".to_string()
        }
        PhonePairingStage::Expired => "no phone used the code in time".to_string(),
        PhonePairingStage::Unanswered { .. } => {
            "a phone scanned the code, and nobody said yes in time".to_string()
        }
        PhonePairingStage::Replaced => {
            "another pairing was started, which ended this one: only the newest code counts"
                .to_string()
        }
        PhonePairingStage::RelaysChanged => {
            "the list of relays was changed, and the code names the old ones".to_string()
        }
        _ => format!(
            "the pairing is over. This Mac probably slept, or {front_end} was paused, for about half \
             a minute or longer. It can also be that this Mac's host key is gone"
        ),
    }
}

/// `at`, in seconds since 1970, as the local clock shows it: day, date and time.
fn clock(at: i64) -> String {
    Timestamp::from_second(at).map_or_else(
        |_| at.to_string(),
        |at| {
            at.to_zoned_datetime(TimeZone::system())
                .strftime("%a %d %b %H:%M")
                .to_string()
        },
    )
}

/// What Settings alone says, in the window: what the command has no place for, or says with a next
/// step that is a terminal's.
pub(crate) mod window {
    use super::{
        BY_THE_NUMBER, CODE_COMES, FOR_YOU_ALONE, KNOWN_ALREADY, STOPPED, another_number, unserved,
        why_none,
    };
    use crate::{PhonePairingStage, PhoneUnserved};

    /// How the phone app stands while it is off and Settings shows it all the same, since a phone
    /// is paired.
    pub(crate) const PHONE_APP_OFF: &str = "The phone app is off, so no phone can reach this Mac.";

    /// How it stands in a Swarmed that arrived second.
    pub(crate) const ELSEWHERE: &str = "Another Swarmed runs on the same data and answers phones in \
                                        this one's place. This one takes over once that one quits.";

    /// How it stands in the moment before this Swarmed takes the place of one that has quit.
    pub(crate) const HERE_SOON: &str = "No Swarmed answers phones at this moment. This one begins to \
                                        within a few seconds, by itself.";

    /// Said after what stands in the way, while a phone waits for the answer.
    pub(crate) const ASKED_AGAIN: &str = "You are asked again once phones can reach this Mac.";

    /// Said once a phone is paired.
    pub(crate) const PAIRED: &str = "The phone is paired. If you lose it, revoke it under Paired \
                                     phones at once.";

    /// Said of an answer to a pairing this window does not have open.
    pub(crate) const NOT_OPEN: &str = "Your answer did not count: this pairing is not open here any \
                                       more.";

    /// Said of a yes before there was a number to compare.
    pub(crate) const NO_NUMBER: &str = "Your yes did not count: no phone shows a number to compare \
                                        yet.";

    /// Said of a no that came after a yes.
    pub(crate) const PAIRED_ALREADY: &str = "Your no came too late: the phone is paired. Revoke it \
                                             under Paired phones.";

    /// Said when the pairing was ended and the store could not be told.
    pub(crate) const NOT_VOIDED: &str = "The pairing was ended, but its code could not be voided: it \
                                         ends by itself within half a minute.";

    /// Said while no relay has answered, and that is nothing to speak of yet.
    pub(crate) fn connecting() -> String {
        format!("Connecting to a relay. {CODE_COMES}")
    }

    /// Said with the code.
    pub(crate) fn waits() -> String {
        format!("{FOR_YOU_ALONE} {KNOWN_ALREADY} Nothing is asked here then.")
    }

    /// Said with the number.
    pub(crate) fn asks() -> String {
        format!("{BY_THE_NUMBER} {}", another_number("refuse"))
    }

    /// Why nobody answers phones, and what to do about it.
    pub(crate) fn no_answer(why: PhoneUnserved) -> String {
        match why {
            PhoneUnserved::RemoteAccessOff | PhoneUnserved::PhoneAppOff => {
                format!("{}: turn it on to go on.", unserved(why))
            }
            PhoneUnserved::NoHouse => HERE_SOON.to_string(),
        }
    }

    /// Why a pairing paired nobody, and what to do about it where that is not plain.
    fn why(ended: &PhonePairingStage) -> String {
        let why = why_none(ended, "Swarmed");
        match ended {
            PhonePairingStage::RelaysChanged => format!("{why}. Start again for a new code."),
            _ => format!("{why}."),
        }
    }

    /// That no phone was paired, and why.
    pub(crate) fn over(ended: &PhonePairingStage) -> String {
        format!("No phone was paired: {}", why(ended))
    }

    /// That a yes was too late, and why.
    pub(crate) fn too_late(ended: &PhonePairingStage) -> String {
        format!("Your yes came too late: {}", why(ended))
    }

    /// That the window ended the pairing itself.
    pub(crate) fn stopped() -> String {
        format!("The pairing was {STOPPED}.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Settings shows of a device in the window.
    const REMOTE_ACCESS_TS: &str = include_str!("../../../ui/src/remoteAccess.ts");

    /// The sample data the window is worked on with, which says all this without a core.
    const MOCK_PHONE_TS: &str = include_str!("../../../ui/src/api/mockPhone.ts");

    /// What the window makes of each thing it is told of its pairing.
    const PHONE_PAIRING_TS: &str = include_str!("../../../ui/src/phonePairing.ts");

    /// What stands where a sentence takes something in, a time or a reason.
    const GAP: &str = "\u{2026}";

    /// `source`, in TypeScript, with a gap for each `${...}`.
    fn with_gaps(source: &str) -> String {
        let mut parts = source.split("${");
        let first = parts.next().unwrap_or_default().to_string();
        parts.fold(first, |read, part| {
            let rest = part.split_once('}').map_or("", |(_, rest)| rest);
            read + GAP + rest
        })
    }

    /// Every sentence the sample shows that is made here.
    fn shown_by_the_sample() -> Vec<String> {
        let since = 1_000_000;
        let (relay, why) = (|| GAP.to_string(), || GAP.to_string());
        let stands = [
            PhoneConnection::Relay { relay: relay() },
            PhoneConnection::NoRelay { since, why: why() },
            PhoneConnection::RelayRefuses {
                since,
                relay: relay(),
            },
            PhoneConnection::HostKey(why()),
            PhoneConnection::CouldNotOpen(why()),
            PhoneConnection::Connecting,
        ];
        let ends = [
            PhonePairingStage::Refused,
            PhonePairingStage::Expired,
            PhonePairingStage::Unanswered {
                name: String::new(),
            },
            PhonePairingStage::RelaysChanged,
        ];
        let whole = [
            CLOSED,
            CONNECTING,
            NOTHING_HEARD,
            SCANNED,
            window::PHONE_APP_OFF,
            window::PAIRED,
            window::NOT_OPEN,
            window::NO_NUMBER,
        ];
        let made = [
            format!("{}.", unserved(PhoneUnserved::RemoteAccessOff)),
            window::connecting(),
            window::waits(),
            window::asks(),
            window::stopped(),
            still_at(GAP),
            no_usable_relay(&PhoneConnection::Off),
            Error::PhoneRelaysUnusable(GAP.into()).to_string(),
        ];
        let at = clock(since);
        let stands = stands.iter().map(|stands| way_in(stands).replace(&at, GAP));
        let whole = whole.iter().map(ToString::to_string);
        let ends = ends.iter().map(window::over);
        stands.chain(whole).chain(ends).chain(made).collect()
    }

    #[test]
    fn the_sample_says_all_it_shows_in_the_words_of_the_app() {
        let sample = with_gaps(MOCK_PHONE_TS);
        for said in shown_by_the_sample() {
            let literal = ['"', '`'].map(|quote| format!("{quote}{said}{quote}"));
            assert!(
                literal.iter().any(|literal| sample.contains(literal)),
                "{said}"
            );
        }
    }

    /// In a pairing both are said of the same trouble, one ten seconds after the other.
    #[test]
    fn that_no_relay_has_answered_yet_has_the_reasons_of_there_being_none() {
        let reasons = format!(": {NOTHING_HEARD}. It is tried again by itself.");
        assert!(CONNECTING.ends_with(&reasons), "{CONNECTING}");
    }

    /// By these words the window tells a reason that belongs beside the end of its pairing from one
    /// that the end has made pointless, which it drops.
    #[test]
    fn an_answer_that_came_too_late_says_so_in_the_words_the_window_looks_for() {
        let words = "came too late";
        let looks_for = format!("const TOO_LATE = \"{words}\";");
        assert!(PHONE_PAIRING_TS.contains(&looks_for), "{looks_for}");
        let unanswered = PhonePairingStage::Unanswered {
            name: String::new(),
        };
        let late = [
            PhonePairingStage::Refused,
            PhonePairingStage::Expired,
            unanswered,
            PhonePairingStage::Replaced,
            PhonePairingStage::RelaysChanged,
            PhonePairingStage::Ended,
        ];
        let late = late.iter().map(window::too_late);
        for said in late.chain([window::PAIRED_ALREADY.to_string()]) {
            assert!(said.contains(words), "{said}");
        }
        for said in [
            window::NOT_OPEN,
            window::NO_NUMBER,
            YES_WAITS,
            YES_ASKED_AGAIN,
        ] {
            assert!(!said.contains(words), "{said}");
        }
    }

    #[test]
    fn how_a_phone_is_connected_is_said_in_the_window_as_in_the_command() {
        for way in [PhoneWay::Direct, PhoneWay::Relay] {
            let said = format!("\"{}\"", connected(way));
            assert!(REMOTE_ACCESS_TS.contains(&said), "{said}");
        }
    }

    #[test]
    fn how_notices_stand_is_said_in_the_window_as_in_the_command() {
        for push in [PhonePush::On, PhonePush::Lost, PhonePush::UnusableKey] {
            let said = format!("\"{}\"", notices(push));
            assert!(REMOTE_ACCESS_TS.contains(&said), "{said}");
        }
    }

    const MARKS: [PhoneAppMark; 4] = [
        PhoneAppMark::AppTooOld,
        PhoneAppMark::AppBehind,
        PhoneAppMark::HostTooOld,
        PhoneAppMark::HostBehind,
    ];

    #[test]
    fn what_has_to_be_updated_is_said_in_the_window_as_in_the_command() {
        let said = MARKS.map(|mark| [to_update(mark), when_last_heard(mark)]);
        for said in said.as_flattened() {
            assert!(REMOTE_ACCESS_TS.contains(&format!("\"{said}\"")), "{said}");
        }
    }

    #[test]
    fn a_phone_that_cannot_connect_is_not_said_to_have_been_connected() {
        for mark in MARKS {
            let kept_out = to_update(mark).contains("cannot connect");
            let tried = when_last_heard(mark) == "As of its last try to connect.";
            assert_eq!(kept_out, tried, "{mark:?}");
        }
    }

    #[test]
    fn what_the_window_says_of_an_end_never_names_the_command() {
        for ended in [
            PhonePairingStage::Refused,
            PhonePairingStage::Expired,
            PhonePairingStage::Replaced,
            PhonePairingStage::RelaysChanged,
            PhonePairingStage::Ended,
        ] {
            let said = format!("{} {}", window::over(&ended), window::too_late(&ended));
            assert!(!said.contains("command"), "{said}");
        }
        for why in [
            PhoneUnserved::RemoteAccessOff,
            PhoneUnserved::PhoneAppOff,
            PhoneUnserved::NoHouse,
        ] {
            let said = window::no_answer(why);
            assert!(
                !said.contains("swarmed serve") && !said.contains(".toml"),
                "{said}"
            );
        }
    }
}
