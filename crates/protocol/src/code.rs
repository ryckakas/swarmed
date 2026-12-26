//! The code a phone pairs by, as a host shows it: a QR code, and the same as text to paste.
//!
//! - **What it holds:** the host's ID, by which the phone finds the host and knows that it is that
//!   one; 32 random bytes; and the relays the host may be connected to. The random bytes are the
//!   seed of a key the phone calls with once, to say who it is. They never cross: the call proves
//!   the key, and that is all the host has to know.
//! - **What it looks like:** [`PRODUCT`], the number of its format, a dash, and all it holds in
//!   base32. Capitals, digits and a dash are what a QR code packs tightest beside digits alone, so
//!   it stays small enough to scan from a terminal. A phone's camera takes it for no link, and so
//!   offers to open none.
//! - **A code that lost its end is none.** Each relay ends with a zero byte, and one more ends the
//!   list, so that a text copied only in part is not taken for one with fewer relays.

use std::fmt;

use data_encoding::BASE32_NOPAD;

/// How every code begins, whatever its format.
const PRODUCT: &str = "SWARMED";

/// The number of the only format there is. An app that reads another tells its user to update it,
/// so a change to what a code holds takes the next number.
const FORMAT: &str = "1";

/// What ends a relay's address, and the list of them. No address has it in it.
const END: u8 = 0;

/// The letters of the code that pairs a browser, and how many it has (`pairing.rs` in the core).
const BROWSER_LETTERS: &str = "23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
const BROWSER_LENGTH: usize = 8;

/// What the address that pairs a browser has before its code, in capitals.
const BROWSER_ADDRESS: &str = "#PAIR=";

/// What a host tells a phone by its QR code, so that the phone can pair with it.
///
/// Whoever has it can answer in the phone's place, so `Debug` shows nothing of it.
#[derive(Clone, PartialEq, Eq)]
pub struct PairingCode {
    /// The host's ID, the public half of its key.
    pub host: [u8; 32],
    /// The seed of the key the phone claims the code with. It is used once and never sent.
    pub secret: [u8; 32],
    /// The addresses of the relays the host may be connected to. Without one it is no code: there
    /// is nowhere to look for the host.
    pub relays: Vec<String>,
}

/// Why a text is no code that pairs the phone app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BadCode {
    /// Its format is one this version does not know.
    #[error("this code is from a newer Swarmed: update the phone app")]
    Newer,
    /// It pairs a browser: the eight letters, or the address with them in it.
    #[error("this code pairs a browser, not the phone app")]
    ForBrowser,
    /// Something else, or a code of which a part is missing.
    #[error("this is no code of Swarmed's for the phone app, or a part of it is missing")]
    NotOne,
}

impl PairingCode {
    /// The code as text, which is also what its QR code says.
    #[must_use]
    pub fn written(&self) -> String {
        let mut held = [self.host, self.secret].concat();
        for relay in &self.relays {
            held.extend_from_slice(relay.as_bytes());
            held.push(END);
        }
        held.push(END);
        format!("{PRODUCT}{FORMAT}-{}", BASE32_NOPAD.encode(&held))
    }

    /// Reads a code as it was scanned, pasted or typed: in small letters too, and with white space
    /// anywhere, as a terminal's line ends leave it.
    pub fn read(text: &str) -> Result<Self, BadCode> {
        let text = text.split_whitespace().collect::<String>();
        let text = text.to_ascii_uppercase();
        let ours = text.strip_prefix(PRODUCT);
        let Some((format, held)) = ours.and_then(|rest| rest.split_once('-')) else {
            return Err(other_than_ours(&text));
        };
        match format {
            FORMAT => decoded(held).ok_or(BadCode::NotOne),
            _ if is_number(format) => Err(BadCode::Newer),
            _ => Err(other_than_ours(&text)),
        }
    }
}

impl fmt::Debug for PairingCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PairingCode").finish_non_exhaustive()
    }
}

/// What the base32 text `held` stands for, or none if any of it is missing or something follows.
fn decoded(held: &str) -> Option<PairingCode> {
    let held = BASE32_NOPAD.decode(held.as_bytes()).ok()?;
    let (host, rest) = held.split_first_chunk()?;
    let (secret, rest) = rest.split_first_chunk()?;
    let relays = rest
        .strip_suffix(&[END, END])?
        .split(|byte| *byte == END)
        .map(|relay| str::from_utf8(relay).ok().filter(|text| !text.is_empty()))
        .map(|relay| relay.map(String::from))
        .collect::<Option<_>>()?;
    Some(PairingCode {
        host: *host,
        secret: *secret,
        relays,
    })
}

fn is_number(format: &str) -> bool {
    !format.is_empty() && format.bytes().all(|byte| byte.is_ascii_digit())
}

/// What `text`, in capitals and without white space, is if it is no code for the phone app.
fn other_than_ours(text: &str) -> BadCode {
    // People type a dash between the halves of a browser's code, which its own screen skips too.
    let letters: Vec<char> = text.chars().filter(|letter| *letter != '-').collect();
    let is_code = letters.len() == BROWSER_LENGTH
        && letters
            .iter()
            .all(|letter| BROWSER_LETTERS.contains(*letter));
    if is_code || text.contains(BROWSER_ADDRESS) {
        BadCode::ForBrowser
    } else {
        BadCode::NotOne
    }
}

#[cfg(test)]
mod tests {
    use super::{BadCode, PairingCode};

    /// The longest text a QR code of 61 modules a side holds in capitals and digits, with the error
    /// correction a scan from a screen wants (level M).
    const FITS_61_MODULES: usize = 366;

    /// As long as the four relays a host names unless its user chose others.
    const RELAYS: [&str; 4] = [
        "https://use1-1.relay.n0.iroh.link./",
        "https://usw1-1.relay.n0.iroh.link./",
        "https://euc1-1.relay.n0.iroh.link./",
        "https://aps1-1.relay.n0.iroh.link./",
    ];

    fn code(relays: &[&str]) -> PairingCode {
        PairingCode {
            host: std::array::from_fn(|at| u8::try_from(at).expect("under 32")),
            secret: [0xa5; 32],
            relays: relays.iter().map(ToString::to_string).collect(),
        }
    }

    fn read(text: &str) -> Result<PairingCode, BadCode> {
        PairingCode::read(text)
    }

    #[test]
    fn a_code_reads_as_it_was_written() {
        let long = format!("https://{}.example/", "relay".repeat(100));
        for relays in [&RELAYS[..], &RELAYS[..1], &[long.as_str()]] {
            let code = code(relays);
            assert_eq!(read(&code.written()), Ok(code));
        }
    }

    #[test]
    fn a_code_with_the_usual_relays_is_a_qr_code_of_61_modules_a_side() {
        let text = code(&RELAYS).written();
        assert!(text.len() <= FITS_61_MODULES, "{} characters", text.len());
        assert!(
            text.bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'A'..=b'Z' | b'-')),
            "{text}"
        );
    }

    #[test]
    fn case_and_white_space_change_nothing() {
        let code = code(&RELAYS);
        let text = code.written();
        let (one, two) = text.split_at(80);
        assert_eq!(read(&text.to_lowercase()), Ok(code.clone()));
        assert_eq!(read(&format!("  {one}\r\n\t{two}\n")), Ok(code));
    }

    #[test]
    fn a_text_cut_short_at_any_place_is_no_code() {
        let text = code(&RELAYS).written();
        for length in 0..text.len() {
            assert_eq!(read(&text[..length]), Err(BadCode::NotOne), "{length}");
        }
    }

    #[test]
    fn a_text_that_goes_on_is_no_code() {
        let text = code(&RELAYS).written();
        for more in ["A", "AA", "AAAAAAAA", "=", "-", "MFRGG"] {
            assert_eq!(
                read(&format!("{text}{more}")),
                Err(BadCode::NotOne),
                "{more}"
            );
        }
    }

    /// There is nowhere to look for the host, and no address is empty.
    #[test]
    fn a_code_without_a_relay_or_with_an_empty_one_is_none() {
        assert_eq!(read(&code(&[]).written()), Err(BadCode::NotOne));
        assert_eq!(read(&code(&[""]).written()), Err(BadCode::NotOne));
        assert_eq!(
            read(&code(&["", RELAYS[0]]).written()),
            Err(BadCode::NotOne)
        );
    }

    #[test]
    fn another_format_is_a_newer_one_whatever_follows() {
        for newer in [
            "SWARMED2-MFRGG",
            "swarmed2-",
            "SWARMED10-!",
            "SWARMED23-A-B",
        ] {
            assert_eq!(read(newer), Err(BadCode::Newer), "{newer}");
        }
        for none in ["SWARMED-MFRGG", "SWARMEDX-MFRGG", "SWARMED1", "1-MFRGG"] {
            assert_eq!(read(none), Err(BadCode::NotOne), "{none}");
        }
    }

    #[test]
    fn a_browsers_code_is_told_from_one_that_is_none() {
        for browser in [
            "K7PQ3MWX",
            "k7pq-3mwx",
            " K7PQ 3MWX\n",
            "http://100.64.0.1:4711/#pair=K7PQ3MWX",
        ] {
            assert_eq!(read(browser), Err(BadCode::ForBrowser), "{browser}");
        }
        for none in [
            "",
            "K7PQ3MW",
            "K7PQ3MWXY",
            "K7PQ3MW0",
            "https://example.com",
        ] {
            assert_eq!(read(none), Err(BadCode::NotOne), "{none}");
        }
    }

    #[test]
    fn debug_shows_nothing_of_a_code() {
        assert_eq!(format!("{:?}", code(&RELAYS)), "PairingCode { .. }");
    }
}
