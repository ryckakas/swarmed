//! Which relays the phone app finds this host at (#861): n0's four, or those the user names in
//! `remote_relays`.
//!
//! - **One judgement of the list** ([`judged`]), for the problems of the settings, the endpoint,
//!   the pairing code and Settings alike. The list itself is kept as the user wrote it
//!   (`settings.rs`).
//! - **An address that cannot be used costs only itself.** It is left out and named in
//!   [`Core::config_problems`], with why, and the others are in use. It has to be an `https`
//!   address, as a phone calls at no other, without a user name or a password, which every phone
//!   would be told.
//! - **No more than a phone takes** ([`MOST_RELAYS`], [`RELAY_LENGTH`]), so that this host never
//!   counts on one a phone leaves out, and the code still fits a QR code. The first ones count.
//! - **The default ones stand in only where none is named.** With a list of which nothing can be
//!   used, or with what is no list, there is no relay at all ([`Core::phone_relays`] is empty):
//!   whoever named relays may not want this Mac at n0's, and phones that know the user's own would
//!   not look for it there. An endpoint that is open stays where it is then, one that is not stays
//!   closed, and no pairing can be started ([`Error::PhoneRelaysUnusable`]).
//! - **Settings that cannot be read name no relay either,** since nobody can say what is in them.
//! - **Written as iroh writes them,** so that the relay the endpoint says it is at is found in the
//!   list, and one that is there twice in two spellings counts once.

use swarmed_protocol::{MOST_RELAYS, RELAY_LENGTH};
use url::{ParseError, Url};

use crate::Core;
use crate::error::{Error, Result};

/// The relays phones look for this host at, and it connects to, unless the user names others:
/// iroh's own default ones, run by n0.
///
/// Written out here since the core knows nothing of iroh. A test in `swarmed-serve` holds them
/// to iroh's own list, so that an update of iroh which moves them does not go unseen.
pub const PHONE_RELAYS: [&str; 4] = [
    "https://use1-1.relay.n0.iroh.link./",
    "https://usw1-1.relay.n0.iroh.link./",
    "https://euc1-1.relay.n0.iroh.link./",
    "https://aps1-1.relay.n0.iroh.link./",
];

/// Why an address of the user's list is left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LeftOut {
    /// It is no text.
    NotText,
    /// It has a user name or a password in it.
    Login,
    /// It is of another kind, or of none.
    NotHttps,
    /// It names no host.
    NoHost,
    /// It is no address for another reason.
    NoAddress,
    /// It is longer than a phone takes.
    TooLong,
    /// A phone takes no more than those before it.
    TooMany,
}

/// What the user's list comes to.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Judged {
    /// The addresses that are used, in the user's order.
    pub(crate) usable: Vec<String>,
    /// Which are not, counted from 0, and why.
    pub(crate) left_out: Vec<(usize, LeftOut)>,
}

impl LeftOut {
    /// Why, to go on after "is left out, since " and without the full stop.
    pub(crate) fn why(self) -> String {
        match self {
            Self::NotText => "it is no text".to_string(),
            Self::Login => {
                "it has a user name or a password in it, which every phone would be told"
                    .to_string()
            }
            Self::NotHttps => "it does not begin with `https://`".to_string(),
            Self::NoHost => "it names no host".to_string(),
            Self::NoAddress => "it is no address".to_string(),
            Self::TooLong => format!("it is longer than {RELAY_LENGTH} bytes"),
            Self::TooMany => format!("a phone takes {MOST_RELAYS} relays at most"),
        }
    }
}

/// Whether what is wrong with an entry can be said with the entry itself: not where there may be a
/// password in it, whatever else is wrong, or where it is no short line.
pub(crate) fn can_be_shown(written: &str) -> bool {
    written.len() <= RELAY_LENGTH && !written.contains('@') && !written.contains(char::is_control)
}

/// `written` as iroh writes a relay's address, or why it cannot be one.
fn relay(written: &str) -> std::result::Result<String, LeftOut> {
    let mut url = Url::parse(written).map_err(|error| match error {
        ParseError::EmptyHost => LeftOut::NoHost,
        ParseError::RelativeUrlWithoutBase => LeftOut::NotHttps,
        _ => LeftOut::NoAddress,
    })?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(LeftOut::Login);
    }
    if url.scheme() != "https" {
        return Err(LeftOut::NotHttps);
    }
    if !url.path().ends_with('/') {
        url.set_path(&format!("{}/", url.path()));
    }
    let relay = String::from(url);
    if relay.len() > RELAY_LENGTH {
        return Err(LeftOut::TooLong);
    }
    Ok(relay)
}

/// Which addresses of the user's list are used, and why the others are not.
pub(crate) fn judged(named: &[String]) -> Judged {
    let mut judged = Judged::default();
    for (at, written) in named.iter().enumerate() {
        match relay(written) {
            Ok(relay) if judged.usable.contains(&relay) => {}
            Ok(_) if judged.usable.len() == MOST_RELAYS => {
                judged.left_out.push((at, LeftOut::TooMany));
            }
            Ok(relay) => judged.usable.push(relay),
            Err(why) => judged.left_out.push((at, why)),
        }
    }
    judged
}

impl Core {
    /// The addresses of the relays the endpoint connects to and phones look for it at: those the
    /// user names (`remote_relays`), or [`PHONE_RELAYS`] while they name none.
    ///
    /// Empty when the user names some and none can be used, or when the settings cannot be read:
    /// then there is no relay to go to, and an endpoint that is open stays where it is.
    #[must_use]
    pub fn phone_relays(&self) -> Vec<String> {
        self.phone_relays_named().unwrap_or_default().0
    }

    /// As [`Core::phone_relays`], and whether the user named them. An error when the settings
    /// cannot be read.
    pub(crate) fn phone_relays_named(&self) -> Result<(Vec<String>, bool)> {
        let named = self.settings()?.remote_relays;
        if named.is_empty() {
            return Ok((PHONE_RELAYS.map(String::from).to_vec(), false));
        }
        Ok((judged(&named).usable, true))
    }

    /// The relays for a pairing code, which is none without one.
    pub(crate) fn phone_relays_for_a_code(&self) -> Result<Vec<String>> {
        let (relays, _) = self.phone_relays_named()?;
        if relays.is_empty() {
            return Err(Error::PhoneRelaysUnusable(self.paths.settings()));
        }
        Ok(relays)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(named: &[&str]) -> Vec<String> {
        named.iter().map(ToString::to_string).collect()
    }

    /// The most a phone takes, each of its own.
    fn full() -> Vec<String> {
        (0..MOST_RELAYS)
            .map(|at| format!("https://relay{at}.example/"))
            .collect()
    }

    #[test]
    fn an_address_is_used_as_iroh_writes_it_and_only_once() {
        let named = list(&[
            "https://relay.example",
            " HTTPS://Relay.Example:443/ ",
            "https://relay.example.:8443/swarmed",
            "https://192.168.1.20",
            "https://relay.example.:8443/swarmed/",
        ]);
        let judged = judged(&named);
        assert_eq!(judged.left_out, []);
        let used = [
            "https://relay.example/",
            "https://relay.example.:8443/swarmed/",
            "https://192.168.1.20/",
        ];
        assert_eq!(judged.usable, used);
    }

    #[test]
    fn the_default_ones_are_written_as_they_would_be_from_the_users_list() {
        assert_eq!(judged(&list(&PHONE_RELAYS)).usable, PHONE_RELAYS);
    }

    #[test]
    fn an_address_that_cannot_be_used_costs_only_itself() {
        let long = |length: usize| format!("https://{}/", "a".repeat(length - 9));
        for (written, why) in [
            ("http://relay.example", LeftOut::NotHttps),
            ("wss://relay.example", LeftOut::NotHttps),
            ("relay.example", LeftOut::NotHttps),
            ("relay.example:8443", LeftOut::NotHttps),
            ("", LeftOut::NotHttps),
            ("https://", LeftOut::NoHost),
            ("https:", LeftOut::NoHost),
            ("https://relay.example:port", LeftOut::NoAddress),
            ("https://rel ay.example", LeftOut::NoAddress),
            ("https://me@relay.example", LeftOut::Login),
            ("https://me:secret@relay.example", LeftOut::Login),
            ("https://:secret@relay.example", LeftOut::Login),
            ("http://me:secret@relay.example", LeftOut::Login),
            (&long(RELAY_LENGTH + 1), LeftOut::TooLong),
        ] {
            let judged = judged(&list(&[
                "https://one.example/",
                written,
                "https://two.example/",
            ]));
            assert_eq!(judged.left_out, [(1, why)], "{written}");
            let others = ["https://one.example/", "https://two.example/"];
            assert_eq!(judged.usable, others, "{written}");
        }
        assert_eq!(judged(&[long(RELAY_LENGTH)]).left_out, []);
    }

    #[test]
    fn the_first_ones_count_where_there_are_more_than_a_phone_takes() {
        let mut named = full();
        // One that is there already takes no place, and neither does one that cannot be used.
        named.insert(1, named[0].clone());
        named.insert(2, "relay.example".to_string());
        named.push("https://one-more.example/".to_string());
        let judged = judged(&named);
        assert_eq!(judged.usable, full());
        let left_out = [(2, LeftOut::NotHttps), (10, LeftOut::TooMany)];
        assert_eq!(judged.left_out, left_out);
    }

    /// Whatever is wrong with it: a password may stand in what is no address, too.
    #[test]
    fn nothing_that_may_have_a_password_in_it_is_shown() {
        for written in [
            "http://me:secret@relay.example",
            "https://me:secret@",
            "https://me:secret@relay.example:port",
            "me:secret@relay.example",
        ] {
            relay(written).expect_err("cannot be used");
            assert!(!can_be_shown(written), "{written}");
        }
        assert!(can_be_shown("http://relay.example") && can_be_shown("7"));
        assert!(!can_be_shown(&"a".repeat(500)) && !can_be_shown("a\nb"));
    }
}
