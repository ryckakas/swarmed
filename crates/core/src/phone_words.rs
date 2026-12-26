//! What is said of the phone app, in the words the command and Settings share.
//!
//! How its way in stands, how a pairing goes, and how a phone is connected. The command prints these
//! words (`phone_pairing.rs`, `serve.rs` and `pairing.rs` in `crates/cli`), and Settings shows them
//! (`phone_settings.rs`), so that nobody is told the same thing in two ways.
//!
//! - **What to do next is each front end's own.** A terminal names a command, and a window a switch
//!   beside the text. So what is said for both ends before that, or takes it.
//! - **A name a phone gave itself is a stranger's.** It is passed in as the core keeps it, one short
//!   line of what can be seen, and is always said to be what the phone calls itself. The command
//!   makes it printable once more.
//! - **Nothing here is a secret.** Neither a pairing code nor the host ID is ever handed to a function
//!   here.

use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::error::Error;
use crate::{PhoneConnection, PhonePairingStage, PhoneUnserved, PhoneWay};

/// For how many seconds no relay, or no word from the Swarmed that answers phones, is nothing to
/// speak of: both take a moment always.
pub const PATIENCE: i64 = 10;

/// Said as a pairing begins.
pub const CODE_COMES: &str = "The code appears here once a relay answers.";

/// Said when no relay has answered for longer than [`PATIENCE`], and nothing is known of why.
pub const CONNECTING: &str = "No relay has answered yet, so no phone can connect: this Mac may be \
                              offline, or its network may block relays. It is tried again by \
                              itself.";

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

/// How a phone that is connected is connected.
#[must_use]
pub const fn connected(way: PhoneWay) -> &'static str {
    match way {
        PhoneWay::Direct => "Connected directly",
        PhoneWay::Relay => "Connected through a relay",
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

    /// How the phone app stands while it is off and Settings shows it all the same, since a phone is
    /// paired.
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
                                     devices at once.";

    /// Said of an answer to a pairing this window does not have open.
    pub(crate) const NOT_OPEN: &str = "Your answer did not count: this pairing is not open here any \
                                       more.";

    /// Said of a yes before there was a number to compare.
    pub(crate) const NO_NUMBER: &str = "Your yes did not count: no phone shows a number to compare \
                                        yet.";

    /// Said of a no that came after a yes.
    pub(crate) const PAIRED_ALREADY: &str = "Your no came too late: the phone is paired. Revoke it \
                                             under Paired devices.";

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

    /// That no phone was paired, and why.
    pub(crate) fn over(ended: &PhonePairingStage) -> String {
        format!("No phone was paired: {}.", why_none(ended, "Swarmed"))
    }

    /// That a yes was too late, and why.
    pub(crate) fn too_late(ended: &PhonePairingStage) -> String {
        format!("Your yes came too late: {}.", why_none(ended, "Swarmed"))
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

    #[test]
    fn how_a_phone_is_connected_is_said_in_the_window_as_in_the_command() {
        for way in [PhoneWay::Direct, PhoneWay::Relay] {
            let said = format!("\"{}\"", connected(way));
            assert!(REMOTE_ACCESS_TS.contains(&said), "{said}");
        }
    }

    #[test]
    fn what_the_window_says_of_an_end_never_names_the_command() {
        for ended in [
            PhonePairingStage::Refused,
            PhonePairingStage::Expired,
            PhonePairingStage::Replaced,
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
