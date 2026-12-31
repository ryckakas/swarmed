//! Pairing a browser on another device with Swarmed, for remote access (#714).
//!
//! - **A one-time code** ([`Core::pairing_start`]): [`CODE_LENGTH`] characters from
//!   [`CODE_LETTERS`], which leaves out what reads as another (`0`/`O`, `1`/`I`), valid for
//!   [`CODE_LIFETIME`] and redeemed once. It comes with the address a phone opens to pair,
//!   `http://<tailscale address>:<port>/#pair=<code>`, and that address's QR code. The code is
//!   in the fragment, which a browser never sends: it is in no request line and no log. Without
//!   a Tailscale address there is no such address, and the code is typed by hand.
//! - **Few guesses.** Every wrong code tried counts against every code alive at that moment:
//!   a code is void once [`MAX_TRIES`] wrong ones were tried while it lived, whoever tried
//!   them. With 32⁸ codes, ten guesses find one once in a hundred billion.
//! - **A token per device** ([`Core::pairing_redeem`]): [`TOKEN_BYTES`] random bytes as
//!   base64url, handed once to the browser that redeemed the code, under a name the user gives
//!   it. A front end sends it in a header, never as a cookie, which every port of the host
//!   would be sent.
//! - **Hashes only.** The store keeps a SHA-256 of each code and token, never either. That
//!   keeps paired devices' tokens out of a copy of the database, such as a backup: 32 random
//!   bytes are not found from their hash. It keeps no waiting code from whoever reads the
//!   database: a code is 40 bits, and its hash can be searched within its lifetime. Nor does it
//!   keep out a program running as the user, which can write a device of its own into the store
//!   and turn `remote_access` on in the settings: agents are not sandboxed, and the refusals
//!   below are rails, not walls (`SECURITY.md`). A token is looked up by its hash, so how long
//!   a lookup takes says nothing of the token.
//! - **In the store**, `pairing_codes` and `paired_devices`, not in memory: the command line
//!   makes a code (`swarmed device pair`) and the app's server redeems it.
//! - **Seen, at most once a minute** ([`Core::paired_device`]): every request a server checks
//!   would otherwise write to the database. Settings lists each device with when it was last
//!   seen, and revokes it ([`Core::pairing_revoke`]); a revoked token is unknown from the next
//!   request on, in every process. A phone app is listed with how it is connected too, while it is,
//!   and with its version and whether it or this Swarmed has to be updated, once it has said what it
//!   is (`phone_app.rs`), and whether it gets notices while it is closed or locked
//!   (`phone_push.rs`).
//! - **Two kinds of device, one list** ([`DeviceKind`]). A phone app is paired by its key and
//!   kept in a table of its own (`phone_app.rs`). [`Core::paired_devices`] lists both kinds and
//!   [`Core::pairing_revoke`] takes the id of either; [`Core::paired_device`] finds browsers
//!   alone, by their token, which a phone app does not have.
//! - **Failing closed.** A token that cannot be checked, since the store cannot be read, is
//!   no token.
//! - A device paired or revoked here publishes [`AgentEvent::ConfigChanged`] of kind
//!   [`DEVICES_CHANGED`] on session id 0, so that Settings reads the list again. So does a phone
//!   app that connects here, whose way changes, whose connection ends, which says that it is another
//!   version than before, or whose notices begin or stop.
//! - **Not reachable through `configure`**, not even as a proposal (`configure.rs`), and the
//!   command line refuses to pair or revoke in an agent's shell.

use std::net::Ipv4Addr;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use qrcode::{Color, QrCode};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::account_usage::seconds_now;
use crate::agent::AgentEvent;
use crate::error::{Error, Result};
use crate::phone_app::{PhoneAppSaid, PhoneWay};
use crate::phone_push::PhonePush;
use crate::store::Store;
use crate::{Core, remote_access};

/// How many characters a pairing code has.
pub const CODE_LENGTH: usize = 8;

/// The characters a pairing code is made of.
///
/// Digits and capital letters, without `0`, `1`, `I` and `O`, which read as one another.
/// Thirty-two of them, so that a random byte picks one with no letter likelier than another.
pub const CODE_LETTERS: &str = "23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

/// How long a pairing code can be redeemed, in seconds: five minutes.
pub const CODE_LIFETIME: i64 = 5 * 60;

/// How many wrong codes may be tried while a code lives before it is void.
pub const MAX_TRIES: i64 = 10;

/// How many random bytes a paired device's token is made of.
pub const TOKEN_BYTES: usize = 32;

/// How long, in seconds, a device's `last_seen_at` is left alone after it was set.
pub const SEEN_EVERY: i64 = 60;

/// The longest name a paired device may have, in characters.
pub const MAX_NAME_CHARS: usize = 60;

/// The kind of [`AgentEvent::ConfigChanged`] a change of the list of paired devices publishes.
///
/// One was paired or revoked, or how a phone app is connected changed. That one was seen again is
/// no change.
pub const DEVICES_CHANGED: &str = "paired_devices";

/// A pairing code just made, with what a phone needs to redeem it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingStart {
    /// The code, [`CODE_LENGTH`] characters of [`CODE_LETTERS`].
    pub code: String,
    /// The address that pairs a browser that opens it, `http://<tailscale address>:<port>/
    /// #pair=<code>`; none when the Mac has no Tailscale address.
    pub url: Option<String>,
    /// When the code stops pairing, in seconds since 1970.
    pub expires_at: i64,
    /// The QR code of `url`, one text per row of modules, top to bottom: `'1'` for a dark
    /// module, `'0'` for a light one. No quiet zone: whoever draws it leaves four modules of
    /// light around it. Empty when there is no `url`.
    pub qr: Vec<String>,
}

/// What a paired device is, and so how it proves that it is paired.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    /// A browser that redeemed a pairing code: it has a token, and comes over HTTP.
    Browser,
    /// The phone app: it has a key of its own, and comes over iroh (`phone_app.rs`).
    PhoneApp,
}

/// A device paired with this Swarmed: a browser on another device, or a phone app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedDevice {
    /// Its id, which revokes it. No two devices have had the same, whatever their kind.
    pub id: i64,
    /// The name the user gave it as they paired it.
    pub name: String,
    /// What it is.
    pub kind: DeviceKind,
    /// When it was paired, in seconds since 1970.
    pub paired_at: i64,
    /// When it was last seen, to the minute, in seconds since 1970; none before its first
    /// request after pairing.
    pub last_seen_at: Option<i64>,
    /// Which way it is connected now; none while it is not. A browser never has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connected: Option<PhoneWay>,
    /// What a phone app said of itself as it last connected; none before it did. A browser never has
    /// one: its page comes from this Swarmed, and so fits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<PhoneAppSaid>,
    /// Whether a phone app gets notices while it is closed or locked, or did until they stopped; none
    /// while they are off here (`remote_push`), and for one that never registered. A browser never
    /// has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push: Option<PhonePush>,
}

/// SHA-256 of `secret`, in lowercase hex.
pub(crate) fn hashed(secret: impl AsRef<[u8]>) -> String {
    hex(&Sha256::digest(secret))
}

/// `bytes` in lowercase hex.
pub(crate) fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    bytes
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 15])
        .map(|nibble| char::from(HEX[usize::from(nibble)]))
        .collect()
}

/// `count` random bytes from the system.
pub(crate) fn random_bytes(count: usize) -> Result<Vec<u8>> {
    let mut bytes = vec![0; count];
    getrandom::fill(&mut bytes)
        .map_err(|error| Error::Io(std::io::Error::other(error.to_string())))?;
    Ok(bytes)
}

/// A new pairing code: each byte picks one of the 32 letters by its last five bits.
fn new_code() -> Result<String> {
    let letters = CODE_LETTERS.as_bytes();
    let code = random_bytes(CODE_LENGTH)?
        .into_iter()
        .map(|byte| char::from(letters[usize::from(byte & 31)]))
        .collect();
    Ok(code)
}

/// The address that opens Swarmed in a browser with `code` filled in. The phone app knows it by its
/// end, as one that is not for it (`code.rs` in `swarmed-protocol`).
fn pairing_url(address: Ipv4Addr, port: u16, code: &str) -> String {
    format!("http://{address}:{port}/#pair={code}")
}

/// A new token for a paired device.
fn new_token() -> Result<String> {
    Ok(URL_SAFE_NO_PAD.encode(random_bytes(TOKEN_BYTES)?))
}

/// A code as typed, as it is compared: in capitals, without spaces and dashes, which a person
/// may type between its halves.
fn code_typed(typed: &str) -> String {
    typed
        .chars()
        .filter(|letter| !letter.is_whitespace() && *letter != '-')
        .map(|letter| letter.to_ascii_uppercase())
        .collect()
}

/// A device's name as it is kept: trimmed, and refused when empty, too long, or holding a
/// control character.
pub(crate) fn name_kept(typed: &str) -> Result<String> {
    let name = typed.trim();
    if name.is_empty() {
        return Err(Error::DeviceNameInvalid(
            "give the device a name, such as \"Phone\", to know it by in Settings".to_string(),
        ));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(Error::DeviceNameInvalid(format!(
            "a device's name has at most {MAX_NAME_CHARS} characters"
        )));
    }
    if name.chars().any(char::is_control) {
        return Err(Error::DeviceNameInvalid(
            "a device's name is one line of text".to_string(),
        ));
    }
    Ok(name.to_string())
}

/// Whether it is time to note that `device` was seen: not before [`SEEN_EVERY`] since it last
/// was.
pub(crate) fn seen_due(device: &PairedDevice, now: i64) -> bool {
    device
        .last_seen_at
        .is_none_or(|seen| now - seen >= SEEN_EVERY)
}

/// The QR code of `text`, as [`PairingStart::qr`] holds it.
pub(crate) fn qr_rows(text: &str) -> Vec<String> {
    let Ok(code) = QrCode::new(text.as_bytes()) else {
        return Vec::new();
    };
    let width = code.width();
    code.to_colors()
        .chunks(width)
        .map(|row| {
            row.iter()
                .map(|module| if *module == Color::Dark { '1' } else { '0' })
                .collect()
        })
        .collect()
}

impl Store {
    /// Keeps a code by its hash until `expires_at`, deleting first the codes no longer alive.
    fn pairing_code_put(&self, code_hash: &str, expires_at: i64, now: i64) -> Result<()> {
        self.pairing_codes_forget(now)?;
        let sql = "INSERT INTO pairing_codes (code_hash, expires_at) VALUES (?1, ?2)";
        self.conn.execute(sql, params![code_hash, expires_at])?;
        Ok(())
    }

    /// Deletes the codes that expired or are void.
    fn pairing_codes_forget(&self, now: i64) -> Result<()> {
        let sql = "DELETE FROM pairing_codes WHERE expires_at <= ?1 OR tries >= ?2";
        self.conn.execute(sql, params![now, MAX_TRIES])?;
        Ok(())
    }

    /// Takes the code with this hash if it is alive: deleted, so that it pairs once, in one
    /// statement, so that two processes redeeming it at once cannot both have it. Says whether
    /// it was there. A wrong code counts a try against every code alive.
    fn pairing_code_take(&self, code_hash: &str, now: i64) -> Result<bool> {
        self.pairing_codes_forget(now)?;
        let sql = "DELETE FROM pairing_codes \
                   WHERE code_hash = ?1 AND expires_at > ?2 AND tries < ?3 RETURNING id";
        let taken: Option<i64> = self
            .conn
            .query_row(sql, params![code_hash, now, MAX_TRIES], |row| row.get(0))
            .optional()?;
        if taken.is_some() {
            return Ok(true);
        }
        let sql = "UPDATE pairing_codes SET tries = tries + 1 WHERE expires_at > ?1";
        self.conn.execute(sql, params![now])?;
        Ok(false)
    }

    /// Keeps a device paired now under `name`, by its token's hash.
    fn paired_device_put(&self, name: &str, token_hash: &str, now: i64) -> Result<PairedDevice> {
        let sql = "INSERT INTO paired_devices (name, token_hash, paired_at) VALUES (?1, ?2, ?3) \
                   RETURNING id, name, paired_at, last_seen_at";
        let device = self
            .conn
            .query_row(sql, params![name, token_hash, now], device_from_row)?;
        Ok(device)
    }

    /// The device whose token has this hash.
    fn paired_device_by_hash(&self, token_hash: &str) -> Result<Option<PairedDevice>> {
        let sql = "SELECT id, name, paired_at, last_seen_at FROM paired_devices \
                   WHERE token_hash = ?1";
        let device = self
            .conn
            .query_row(sql, params![token_hash], device_from_row)
            .optional()?;
        Ok(device)
    }

    /// Sets when device `id` was last seen.
    fn paired_device_seen(&self, id: i64, now: i64) -> Result<()> {
        let sql = "UPDATE paired_devices SET last_seen_at = ?2 WHERE id = ?1";
        self.conn.execute(sql, params![id, now])?;
        Ok(())
    }

    /// Every paired browser, in the order they were paired.
    fn paired_browsers(&self) -> Result<Vec<PairedDevice>> {
        let sql = "SELECT id, name, paired_at, last_seen_at FROM paired_devices ORDER BY id";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map([], device_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Deletes browser `id`; says whether it was there.
    fn paired_device_delete(&self, id: i64) -> Result<bool> {
        let sql = "DELETE FROM paired_devices WHERE id = ?1";
        Ok(self.conn.execute(sql, params![id])? > 0)
    }
}

fn device_from_row(row: &Row<'_>) -> rusqlite::Result<PairedDevice> {
    Ok(PairedDevice {
        id: row.get(0)?,
        name: row.get(1)?,
        kind: DeviceKind::Browser,
        paired_at: row.get(2)?,
        last_seen_at: row.get(3)?,
        connected: None,
        app: None,
        push: None,
    })
}

impl Core {
    /// Makes a pairing code, valid for [`CODE_LIFETIME`], with the address that redeems it
    /// and its QR code when the Mac has a Tailscale address. Made whether remote access is on
    /// or not: a front end says when it is off. Blocks while Tailscale is asked, at most once a
    /// minute (`remote_access.rs`).
    pub fn pairing_start(&self) -> Result<PairingStart> {
        let port = self.settings()?.remote_port;
        let code = new_code()?;
        let now = seconds_now();
        let expires_at = now + CODE_LIFETIME;
        self.store()
            .pairing_code_put(&hashed(&code), expires_at, now)?;
        let url =
            remote_access::tailscale_address().map(|address| pairing_url(address, port, &code));
        let qr = url.as_deref().map_or_default(qr_rows);
        Ok(PairingStart {
            code,
            url,
            expires_at,
            qr,
        })
    }

    /// Redeems pairing code `code`, as typed, for a device called `name`: the code is used
    /// up, and the device's new token is returned with it, once; only its hash is kept.
    /// Refused with [`Error::PairingRefused`] for a code that is wrong, used, expired or void,
    /// which counts as a wrong try; and with [`Error::DeviceNameInvalid`] for a name that
    /// cannot be kept, which counts for nothing.
    pub fn pairing_redeem(&self, code: &str, name: &str) -> Result<(String, PairedDevice)> {
        let name = name_kept(name)?;
        let token = new_token()?;
        let now = seconds_now();
        let device = self.paired_device_new(code, &name, &hashed(&token), now)?;
        self.paired_devices_changed();
        Ok((token, device))
    }

    /// Takes `code` and keeps a device paired with it, under the store's lock throughout.
    fn paired_device_new(
        &self,
        code: &str,
        name: &str,
        token_hash: &str,
        now: i64,
    ) -> Result<PairedDevice> {
        let store = self.store();
        if !store.pairing_code_take(&hashed(code_typed(code)), now)? {
            return Err(Error::PairingRefused);
        }
        store.paired_device_put(name, token_hash, now)
    }

    /// The browser `token` belongs to, or none for a token that was never handed out, or was
    /// revoked: the check of every request a remote front end makes. Sets when the device was
    /// last seen, unless that was less than [`SEEN_EVERY`] ago. A store that cannot be read
    /// gives none.
    #[must_use]
    pub fn paired_device(&self, token: &str) -> Option<PairedDevice> {
        if token.is_empty() {
            return None;
        }
        let store = self.store();
        let mut device = store.paired_device_by_hash(&hashed(token)).ok()??;
        let now = seconds_now();
        if seen_due(&device, now) && store.paired_device_seen(device.id, now).is_ok() {
            device.last_seen_at = Some(now);
        }
        Some(device)
    }

    /// Every paired device, browsers and phone apps, in the order they were paired.
    pub fn paired_devices(&self) -> Result<Vec<PairedDevice>> {
        let phones = self.phone_apps_listed()?;
        let mut devices = self.store().paired_browsers()?;
        devices.extend(phones);
        // Both kinds' ids come from one sequence.
        devices.sort_by_key(|device| device.id);
        Ok(devices)
    }

    /// Revokes device `id`, a browser or a phone app: its token or key is unknown from now on. A phone
    /// app that gets notices is told so by a last push, which the Swarmed that keeps house sends
    /// (`phone_push/last.rs`).
    pub fn pairing_revoke(&self, id: i64) -> Result<()> {
        if !self.paired_device_gone(id)? {
            return Err(Error::DeviceNotPaired(id));
        }
        self.paired_devices_changed();
        Ok(())
    }

    /// Deletes device `id`, whichever kind it is; says whether it was there.
    fn paired_device_gone(&self, id: i64) -> Result<bool> {
        let last = self.phone_push_last_kept(seconds_now());
        let store = self.store();
        Ok(store.paired_device_delete(id)? || store.phone_app_revoke(id, last.as_ref())?)
    }

    /// Tells this process's front ends that the list of paired devices changed
    /// ([`DEVICES_CHANGED`]).
    pub(crate) fn paired_devices_changed(&self) {
        let kind = DEVICES_CHANGED.to_string();
        self.live.publish_apart(AgentEvent::ConfigChanged { kind });
    }
}

#[cfg(test)]
mod tests {
    use swarmed_protocol::{BadCode, PairingCode};

    use super::*;

    #[test]
    fn a_code_is_eight_letters_none_of_which_reads_as_another() {
        assert_eq!(CODE_LETTERS.len(), 32);
        for _ in 0..200 {
            let code = new_code().expect("makes one");
            assert_eq!(code.len(), CODE_LENGTH);
            assert!(
                code.chars().all(|letter| CODE_LETTERS.contains(letter)),
                "{code}"
            );
            assert!(!code.contains(['0', '1', 'I', 'O']), "{code}");
        }
    }

    /// The protocol has a copy of what a code is made of, since it cannot see this crate.
    #[test]
    fn the_phone_app_knows_every_browsers_code_and_its_address_as_not_for_it() {
        let letters: Vec<char> = CODE_LETTERS.chars().collect();
        let mut codes: Vec<String> = letters.chunks(CODE_LENGTH).map(String::from_iter).collect();
        codes.push(new_code().expect("makes one"));
        let url = |code: &String| pairing_url(Ipv4Addr::LOCALHOST, 7420, code);
        let urls: Vec<String> = codes.iter().map(url).collect();
        for text in codes.into_iter().chain(urls) {
            let read = PairingCode::read(&text);
            assert_eq!(read.err(), Some(BadCode::ForBrowser), "{text}");
        }
    }

    #[test]
    fn a_code_is_compared_in_capitals_without_spaces_or_dashes() {
        assert_eq!(code_typed(" abcd-efgh "), "ABCDEFGH");
        assert_eq!(code_typed("AB CD\tEF GH"), "ABCDEFGH");
    }

    #[test]
    fn a_token_is_thirty_two_random_bytes_in_base64url() {
        let token = new_token().expect("makes one");
        let bytes = URL_SAFE_NO_PAD.decode(&token).expect("base64url");
        assert_eq!(bytes.len(), TOKEN_BYTES);
        assert!(!token.contains(['+', '/', '=']), "{token}");
        assert_ne!(token, new_token().expect("makes one"));
    }

    #[test]
    fn the_hash_is_sha_256_in_hex() {
        assert_eq!(
            hashed("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn a_name_is_one_short_line() {
        assert_eq!(name_kept("  Phone ").expect("kept"), "Phone");
        assert!(matches!(name_kept(" "), Err(Error::DeviceNameInvalid(_))));
        assert!(matches!(
            name_kept(&"x".repeat(MAX_NAME_CHARS + 1)),
            Err(Error::DeviceNameInvalid(_))
        ));
        assert!(matches!(
            name_kept("a\nb"),
            Err(Error::DeviceNameInvalid(_))
        ));
    }

    #[test]
    fn the_qr_code_is_square_rows_of_ones_and_zeros() {
        let rows = qr_rows("http://100.101.102.103:24287/#pair=ABCDEFGH");
        assert!(rows.len() >= 21, "{}", rows.len());
        assert!(rows.iter().all(|row| row.len() == rows.len()));
        assert!(
            rows.iter()
                .all(|row| row.chars().all(|c| c == '0' || c == '1'))
        );
        // The finder pattern's top row, in the top left corner: seven dark modules.
        assert!(rows[0].starts_with("11111110"), "{}", rows[0]);
    }
}
