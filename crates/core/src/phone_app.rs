//! The phone app, as this host knows it (#857): the host's own key, the phones paired with it,
//! whether they may reach it now, and how that stands. The endpoint they reach is
//! `swarmed-serve`'s (`phone/`), which asks everything here and decides nothing itself.
//!
//! - **Off, and out of sight.** `remote_phone` is off by default, is not written into
//!   `settings.toml` while it is off, and counts only while `remote_access` is on. Whether any
//!   front end shows anything of the phone app is one value, [`Core::phone_app_shown`]: showing
//!   it to everyone later is one change there.
//! - **On is not yet connected.** [`Core::phone_endpoint_wanted`] is the one decision to open the
//!   endpoint, which connects out and listens beyond Tailscale: both settings on, this process
//!   keeping house (`presence.rs`), and a phone that is paired or a pairing code that waits, or
//!   did until two minutes ago (`phone_pairing.rs`). Settings that cannot be read are off, as
//!   they are for browsers, and a Swarmed that quits opens nothing any more. A host key or a
//!   store that cannot be read is an error and never a yes, so that nothing opens on a guess.
//!   Which relays the endpoint goes to is in `phone_relays.rs`.
//! - **A phone is known by its key and by nothing else.** The connection proves it, so there is
//!   no token, and [`Core::phone_app`] finds the phone by it, as [`Core::paired_device`] finds a
//!   browser by its token. The two never meet: a key is no token and a token no key, so neither
//!   kind can pass as the other. The key is a public one and is kept as it is: whoever reads it
//!   in the store can do nothing with it.
//! - **"Not paired" and "cannot tell" are two answers.** A phone told that it is not paired
//!   forgets all it holds, for good, so [`Core::phone_app`] says `None` only when it knows. It is
//!   asked under the host key the endpoint is open with, and knows only while the file holds just
//!   that key. A file that is gone may be back in a moment, as while a backup is put back or a
//!   disk is away, so it is an error ([`Error::HostKeyGone`]), and so is another key in its
//!   place, or a store or a host key that cannot be read. The phone hears "try again".
//! - **An unknown key is refused before it connects,** so that a stranger learns nothing of this
//!   Mac and costs it no handshake, also while a pairing code waits. A phone that answers one calls
//!   with the code's own key, and then with its own, which the pairing knows by then
//!   (`phone_pairing.rs`). [`Core::phone_caller`] says who calls, by the key alone. A
//!   phone the user revoked has to be told, so its key is kept (`phone_apps_revoked`), without
//!   name or time, until it is paired again or a new host key is made. That key lets nobody in.
//!   Only the user's revoke keeps one: a phone that unpairs itself knows, and leaves none.
//! - **A phone takes itself off the list** ([`Core::phone_app_unpair`]), by the key it proved and
//!   no other: nothing it says names a device. From then on it is a stranger.
//! - **The host key** ([`PhoneHostKey`]) is what phones know this host by: [`KEY_BYTES`] random
//!   bytes in a file of the data directory that only the user can read, the same for the app and
//!   `swarmed serve`. Not the keychain, which asks for a password when a second program reads
//!   an entry and is locked under launchd and ssh. A file that others can read, such as one put
//!   back from a backup, is set back to the user alone as it is read, and not used if that fails.
//!   The key is never logged, and its `Debug` shows nothing. Whoever has it can pretend to be
//!   this host to its phones, and is let in nowhere.
//! - **Made once, whole or not at all.** The key is written beside its place, flushed to the
//!   disk, and moved there without ever replacing one that is there, so that of two Swarmeds
//!   making it at once the second takes the first one's. It is made only when one is needed, as
//!   a phone is paired. A file that is there but cannot be read, or is no key, is
//!   [`Error::HostKeyUnusable`] and changes nothing: making another would unpair every phone.
//! - **Deleting the file is how the user makes a new one**, and takes every phone off the list,
//!   since none can reach the host under another key; paired browsers stay. For that each row
//!   holds a hash of the host key it was paired under, and counts only while that key is the one
//!   there. So the phones are off the list the moment the file goes, and there is no moment in
//!   which a new key is there and the old phones still count. The endpoint closes with it. Their
//!   rows go when a new key is made; nothing waits on that, and put back before then, the file
//!   brings its phones back.
//! - **A table of its own** (`phone_apps`): an older Swarmed on the same data lists every row of
//!   `paired_devices` as a browser. The ids of both come from one sequence, `paired_devices`',
//!   which an older Swarmed goes on from too when it pairs a browser, so that an id names one
//!   device, whichever kind it is, in [`Core::paired_devices`] and [`Core::pairing_revoke`].
//! - **How it stands** ([`PhoneConnection`]) is said by the endpoint, as the server for browsers
//!   says its problem (`remote_access.rs`), and a change of it is told once.
//! - **How a phone is connected** ([`PhoneWay`]) is on the list of paired devices while it is: which
//!   way, and no address of either side. It is in the store, since the command line reads the list
//!   in a process of its own. The host notes it as a phone connects, as the way changes and once a
//!   minute ([`Core::phone_app_connected`]), and each note counts for [`CONNECTED_FOR`] seconds: a
//!   host that crashed cannot take it back. A note from further ahead than that does not count
//!   either, so that a clock that was set back leaves nobody connected for hours.
//! - **Only a beginning, a change of the way and an end are told**
//!   ([`DEVICES_CHANGED`](crate::DEVICES_CHANGED)). The host looks up every phone that is in when
//!   that is told, and front ends read the list again, which nobody needs once a minute. A phone on a
//!   network that drops all the time has it told all the time, since only a change of the way is held
//!   for a moment first. That is known, and let be: all it costs is a few short reads of the store.
//! - **Being connected is being seen,** so a note also says when the phone was last seen, and
//!   [`Core::phone_app`] leaves that alone meanwhile: one write a minute for a phone, not two.
//! - **What a phone app says of itself is kept,** its version and the protocol numbers it speaks
//!   ([`Core::phone_app_said`]), each time a paired phone connects, also as it is turned away because
//!   the two do not fit. A new app is installed by hand, at the computer, so the list has to say in
//!   time that it is due. Of a phone that is still pairing, was revoked or was never known nothing is
//!   kept.
//! - **What has to be updated goes by the numbers alone** ([`PhoneAppMark`]), never by a version, which
//!   is only shown: an app's below this Swarmed's is normal. It is worked out as the list is read,
//!   against the numbers this Swarmed speaks, and never stored. So it is right as soon as this side
//!   was updated, before the phone has connected again.
//! - **Not reachable through `configure`**, not even as a proposal (`configure.rs`).

use std::collections::HashSet;
use std::fmt;
use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use swarmed_protocol::{Fit, Older, SPOKEN, fit, noted};

use crate::account_usage::seconds_now;
use crate::error::{Error, Result};
use crate::pairing::{DeviceKind, PairedDevice, hashed, hex, name_kept, random_bytes, seen_due};
use crate::store::Store;
use crate::{Core, Settings, lock};

/// How many bytes the host key has, and a phone's public key.
pub const KEY_BYTES: usize = 32;

/// How long, in seconds, a phone counts as connected after the host last noted that it is: a minute
/// until the next note, and half of one more for a host that is late with it.
pub const CONNECTED_FOR: i64 = 90;

/// The key phones know this host by: whoever has it can pretend to be this host to them.
///
/// Never logged: its `Debug` shows nothing of it.
#[derive(Clone, PartialEq, Eq)]
pub struct PhoneHostKey([u8; KEY_BYTES]);

impl PhoneHostKey {
    /// The key itself, for the endpoint alone.
    #[must_use]
    pub const fn bytes(&self) -> &[u8; KEY_BYTES] {
        &self.0
    }

    /// What the rows paired under it hold. The key is not found from it.
    pub(crate) fn hashed(&self) -> String {
        hashed(self.0)
    }
}

impl fmt::Debug for PhoneHostKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PhoneHostKey(..)")
    }
}

/// How the way in for phones stands, as its endpoint last said.
///
/// It names relays, and no address of this machine or of a phone. It is stored with a pairing that
/// is open (`phone_pairing.rs`), so variants and fields are only added.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneConnection {
    /// No endpoint is open: it is not wanted, or this process does not keep house.
    #[default]
    Off,
    /// It is open, and no relay has answered or failed yet.
    Connecting,
    /// Phones find this host at this relay.
    Relay {
        /// The relay's address.
        relay: String,
    },
    /// No relay answers, so no phone can call, not even one on the same network: a connection
    /// begins at a relay. A phone that is connected directly stays so. It is tried again by
    /// itself.
    NoRelay {
        /// Since when, in seconds since 1970.
        since: i64,
        /// Why, in words for the user.
        why: String,
    },
    /// The relay refuses the version of iroh this Swarmed carries: Swarmed has to be updated.
    RelayRefuses {
        /// Since when, in seconds since 1970.
        since: i64,
        /// The relay's address.
        relay: String,
    },
    /// The host key cannot be used, so no phone gets in: why, in words for the user.
    HostKey(String),
    /// It is wanted and could not be opened, which is tried again: why, in words for the user.
    CouldNotOpen(String),
}

/// Which way a phone that is connected reaches this host.
///
/// The way alone, and never an address of either side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneWay {
    /// From one to the other, with nothing in between that passes it on.
    Direct,
    /// Through a relay, which passes on what it cannot read.
    Relay,
}

impl PhoneWay {
    /// The word the store has for it.
    const fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Relay => "relay",
        }
    }

    /// The way the store's word names, or none for a word of a newer Swarmed.
    fn parse(word: &str) -> Option<Self> {
        [Self::Direct, Self::Relay]
            .into_iter()
            .find(|way| way.as_str() == word)
    }
}

/// Which side has to be updated, a phone app or this Swarmed, and whether that is urgent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneAppMark {
    /// The app is too old to connect.
    AppTooOld,
    /// The app connects, and is the one that stops at a later break.
    AppBehind,
    /// This Swarmed is too old for the app, which cannot connect.
    HostTooOld,
    /// The app connects, and a later one will not: this Swarmed is behind.
    HostBehind,
}

impl PhoneAppMark {
    /// What has to be updated of a host that speaks the numbers `ours` and an app that speaks
    /// `theirs`, or none where both have the same newest one.
    fn of(ours: &[u32], theirs: &[u32]) -> Option<Self> {
        match fit(ours, theirs) {
            Fit::Fits => None,
            Fit::Behind(Older::Theirs) => Some(Self::AppBehind),
            Fit::Behind(Older::Ours) => Some(Self::HostBehind),
            Fit::Apart(Older::Theirs) => Some(Self::AppTooOld),
            Fit::Apart(Older::Ours) => Some(Self::HostTooOld),
        }
    }
}

/// What a phone app said of itself as it last connected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneAppSaid {
    /// Its version, such as `0.4.41`, for a person to read; empty if it named none.
    pub version: String,
    /// What has to be updated, by the numbers it named and those this Swarmed speaks now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<PhoneAppMark>,
}

impl PhoneAppSaid {
    /// What the store has of it, for a Swarmed that speaks the numbers `ours`: none before the app
    /// was heard, or when the list of its numbers cannot be read.
    fn kept(ours: &[u32], version: Option<String>, speaks: Option<&str>) -> Option<Self> {
        let theirs: Vec<u32> = serde_json::from_str(speaks?).ok()?;
        Some(Self {
            version: version?,
            mark: PhoneAppMark::of(ours, &theirs),
        })
    }
}

/// Who is calling, by its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhoneCaller {
    /// A phone that is paired.
    Paired,
    /// Whoever has a pairing code that waits, or did a moment ago, by the code's one-time key.
    Code,
    /// A phone that used a pairing code up and waits for the user's yes, or is to hear why there
    /// was none.
    Asking,
    /// A phone that was paired until the user revoked it, and is to hear that.
    Revoked,
    /// Anybody else.
    Unknown,
}

/// The key in the file at `path`, or none if there is no file. Anything else that is there is an
/// error, never none: none is what a new one is made for. Only the user can read the file
/// afterwards.
fn host_key_read(path: &Path) -> Result<Option<PhoneHostKey>> {
    let unusable = |reason: String| Error::HostKeyUnusable {
        path: path.to_path_buf(),
        reason,
    };
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(unusable(format!("it cannot be read ({error})"))),
    };
    // One byte more than a key has, so that a longer file is seen to be one.
    let mut held = Vec::with_capacity(KEY_BYTES + 1);
    (&file)
        .take(KEY_BYTES as u64 + 1)
        .read_to_end(&mut held)
        .map_err(|error| unusable(format!("it cannot be read ({error})")))?;
    let key = <[u8; KEY_BYTES]>::try_from(held)
        .map_err(|_| unusable(format!("it is not {KEY_BYTES} bytes long")))?;
    // What a disk may leave of a file it lost. As a key it would be one that anybody knows.
    if key == [0; KEY_BYTES] {
        return Err(unusable("it holds nothing but zeros".to_string()));
    }
    users_alone(&file).map_err(|error| {
        unusable(format!(
            "others can read it, and that cannot be changed ({error})"
        ))
    })?;
    Ok(Some(PhoneHostKey(key)))
}

/// Takes from everyone but the user what the file's mode lets them do. On the open file, so that
/// it is the one the key was read from.
fn users_alone(file: &File) -> std::io::Result<()> {
    let mut allowed = file.metadata()?.permissions();
    let for_others = allowed.mode() & 0o077;
    if for_others != 0 {
        allowed.set_mode(0o600);
        file.set_permissions(allowed)?;
    }
    Ok(())
}

/// Makes a key at `path`, whole or not at all, and never in place of one that is there: the key
/// that is there afterwards, which another process may have made meanwhile.
fn host_key_made(path: &Path) -> Result<PhoneHostKey> {
    let folder = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(folder)?;
    // Only the user can read a file made this way, from its first moment.
    let mut beside = tempfile::Builder::new()
        .prefix(".phone-host")
        .tempfile_in(folder)?;
    beside.write_all(&random_bytes(KEY_BYTES)?)?;
    // On the disk before it has its name, so that no crash leaves half a key under it.
    beside.as_file().sync_all()?;
    match beside.persist_noclobber(path) {
        // The name too, as well as the disk allows.
        Ok(_) => drop(File::open(folder).and_then(|folder| folder.sync_all())),
        Err(refused) if refused.error.kind() == ErrorKind::AlreadyExists => {}
        Err(refused) => return Err(refused.error.into()),
    }
    host_key_read(path)?.ok_or_else(|| Error::HostKeyUnusable {
        path: path.to_path_buf(),
        reason: "it was gone again as soon as it was made".to_string(),
    })
}

/// The key `hex` wrote, or none for anything else.
fn unhexed(written: &str) -> Option<[u8; KEY_BYTES]> {
    let (pairs, _) = written.as_bytes().as_chunks::<2>();
    if written.len() != 2 * KEY_BYTES {
        return None;
    }
    let mut key = [0; KEY_BYTES];
    for (byte, pair) in key.iter_mut().zip(pairs) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(key)
}

/// The columns of a phone app, as [`phone_from_row`] reads them.
const COLUMNS: &str = "id, name, paired_at, last_seen_at, connected_way, connected_until, \
                       app_version, app_speaks";

/// How a phone is connected at `now`, by the last note of it, which counts until `until`.
fn connected_at(now: i64, way: Option<&str>, until: Option<i64>) -> Option<PhoneWay> {
    let left = until? - now;
    let counts = 0 < left && left <= CONNECTED_FOR;
    way.filter(|_| counts).and_then(PhoneWay::parse)
}

fn phone_from_row(row: &Row<'_>) -> rusqlite::Result<PairedDevice> {
    let way: Option<String> = row.get(4)?;
    let speaks: Option<String> = row.get(7)?;
    Ok(PairedDevice {
        id: row.get(0)?,
        name: row.get(1)?,
        kind: DeviceKind::PhoneApp,
        paired_at: row.get(2)?,
        last_seen_at: row.get(3)?,
        connected: connected_at(seconds_now(), way.as_deref(), row.get(5)?),
        app: PhoneAppSaid::kept(SPOKEN, row.get(6)?, speaks.as_deref()),
    })
}

/// An id no paired device of either kind has had, as `paired_devices` would give its next row.
///
/// `SQLite` counts it up itself, for a row that is gone again before anyone could see it:
/// `drawing` is a transaction.
fn device_id_drawn(drawing: &Transaction<'_>) -> Result<i64> {
    // No token has this for its hash, so were the row there it would be no way in.
    let sql = "INSERT INTO paired_devices (name, token_hash, paired_at) VALUES ('', '', 0) \
               RETURNING id";
    let id = drawing.query_row(sql, [], |row| row.get(0))?;
    drawing.execute("DELETE FROM paired_devices WHERE id = ?1", params![id])?;
    Ok(id)
}

/// Keeps a phone paired now, by its key, under the host key with this hash. One paired under it
/// already stays the device it is, and takes the new name: two rows for one key would leave a way in
/// when one is revoked. It is no revoked one any more.
///
/// `adding` is an immediate transaction, so that no other process draws an id between the steps, and
/// whoever began it ends it: with what else has to hold for the phone to get in.
pub(crate) fn phone_app_put_on(
    adding: &Transaction<'_>,
    name: &str,
    phone_key: &str,
    host_key_hash: &str,
    now: i64,
) -> Result<PairedDevice> {
    let sql = format!(
        "UPDATE phone_apps SET name = ?1 WHERE phone_key = ?2 AND host_key_hash = ?3 \
         RETURNING {COLUMNS}"
    );
    let named = params![name, phone_key, host_key_hash];
    let there = adding.query_row(&sql, named, phone_from_row).optional()?;
    let device = if let Some(device) = there {
        device
    } else {
        let id = device_id_drawn(adding)?;
        let sql = format!(
            "INSERT INTO phone_apps (id, name, phone_key, host_key_hash, paired_at) \
             VALUES (?1, ?2, ?3, ?4, ?5) RETURNING {COLUMNS}"
        );
        let new = params![id, name, phone_key, host_key_hash, now];
        adding.query_row(&sql, new, phone_from_row)?
    };
    let sql = "DELETE FROM phone_apps_revoked WHERE phone_key = ?1 AND host_key_hash = ?2";
    adding.execute(sql, params![phone_key, host_key_hash])?;
    Ok(device)
}

/// The phone with this key, paired under the host key with this hash.
pub(crate) fn phone_app_by_key_on(
    on: &Connection,
    phone_key: &str,
    host_key_hash: &str,
) -> Result<Option<PairedDevice>> {
    let sql =
        format!("SELECT {COLUMNS} FROM phone_apps WHERE phone_key = ?1 AND host_key_hash = ?2");
    let found = on
        .query_row(&sql, params![phone_key, host_key_hash], phone_from_row)
        .optional()?;
    Ok(found)
}

impl Store {
    /// Keeps a phone paired now ([`phone_app_put_on`]).
    fn phone_app_put(
        &self,
        name: &str,
        phone_key: &str,
        host_key_hash: &str,
        now: i64,
    ) -> Result<PairedDevice> {
        let adding = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let device = phone_app_put_on(&adding, name, phone_key, host_key_hash, now)?;
        adding.commit()?;
        Ok(device)
    }

    /// Whose this key is `now`, under the host key with this hash.
    fn phone_caller(&self, key: &str, host_key_hash: &str, now: i64) -> Result<PhoneCaller> {
        // One statement, so that no pairing or revoke comes between the answers. A phone goes by
        // the last pairing it was in: if that one paired it, it is on the list, or was revoked
        // since and is to hear that.
        let sql = "SELECT CASE \
                   WHEN EXISTS (SELECT 1 FROM phone_apps \
                                WHERE phone_key = ?1 AND host_key_hash = ?2) THEN 'paired' \
                   WHEN EXISTS (SELECT 1 FROM phone_pairings \
                                WHERE code_key = ?1 AND host_key_hash = ?2 AND known_until > ?3) \
                                THEN 'code' \
                   WHEN (SELECT ended IS NOT 'paired' FROM phone_pairings \
                         WHERE phone_key = ?1 AND host_key_hash = ?2 AND known_until > ?3 \
                         ORDER BY id DESC LIMIT 1) THEN 'asking' \
                   WHEN EXISTS (SELECT 1 FROM phone_apps_revoked \
                                WHERE phone_key = ?1 AND host_key_hash = ?2) THEN 'revoked' \
                   END";
        let who = |row: &Row<'_>| row.get(0);
        let found: Option<String> =
            self.conn
                .query_row(sql, params![key, host_key_hash, now], who)?;
        Ok(match found.as_deref() {
            Some("paired") => PhoneCaller::Paired,
            Some("code") => PhoneCaller::Code,
            Some("asking") => PhoneCaller::Asking,
            Some("revoked") => PhoneCaller::Revoked,
            _ => PhoneCaller::Unknown,
        })
    }

    /// The phones paired under the host key with this hash, or every one kept for none.
    fn phone_apps(&self, host_key_hash: Option<&str>) -> Result<Vec<PairedDevice>> {
        let sql = format!(
            "SELECT {COLUMNS} FROM phone_apps WHERE ?1 IS NULL OR host_key_hash = ?1 ORDER BY id"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map(params![host_key_hash], phone_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The keys, as they are written, of the phones paired under the host key with this hash.
    fn phone_app_keys(&self, host_key_hash: &str) -> Result<Vec<String>> {
        let sql = "SELECT phone_key FROM phone_apps WHERE host_key_hash = ?1";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map(params![host_key_hash], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Sets when phone `id` was last seen.
    fn phone_app_seen(&self, id: i64, now: i64) -> Result<()> {
        let sql = "UPDATE phone_apps SET last_seen_at = ?2 WHERE id = ?1";
        self.conn.execute(sql, params![id, now])?;
        Ok(())
    }

    /// Notes that the phone with this key is connected this way `now`, and seen with it. Says
    /// whether that is news to whoever read the list before. A phone that is not there is noted
    /// nowhere, and is no news.
    fn phone_app_connected(
        &self,
        phone_key: &str,
        host_key_hash: &str,
        way: PhoneWay,
        now: i64,
    ) -> Result<bool> {
        let Some(before) = phone_app_by_key_on(&self.conn, phone_key, host_key_hash)? else {
            return Ok(false);
        };
        let seen = if seen_due(&before, now) {
            Some(now)
        } else {
            before.last_seen_at
        };
        let sql = "UPDATE phone_apps SET connected_way = ?2, connected_until = ?3, \
                   last_seen_at = ?4 WHERE id = ?1";
        let noted = params![before.id, way.as_str(), now + CONNECTED_FOR, seen];
        // Another process may have revoked it since it was read.
        let there = self.conn.execute(sql, noted)? > 0;
        Ok(there && before.connected != Some(way))
    }

    /// Notes that the phone with this key is connected no more. Says whether it was noted as
    /// connected, also when that has lapsed since: nobody was told of the lapse.
    fn phone_app_disconnected(&self, phone_key: &str, host_key_hash: &str) -> Result<bool> {
        let sql = "UPDATE phone_apps SET connected_way = NULL, connected_until = NULL \
                   WHERE phone_key = ?1 AND host_key_hash = ?2 AND connected_way IS NOT NULL";
        let ended = self.conn.execute(sql, params![phone_key, host_key_hash])?;
        Ok(ended > 0)
    }

    /// Notes what the phone with this key said of itself: its version, and the numbers it speaks as
    /// they are written. Says whether that is news. A phone that is not there is noted nowhere, and
    /// is no news.
    fn phone_app_said(
        &self,
        phone_key: &str,
        host_key_hash: &str,
        version: &str,
        speaks: &str,
    ) -> Result<bool> {
        let sql = "UPDATE phone_apps SET app_version = ?3, app_speaks = ?4 \
                   WHERE phone_key = ?1 AND host_key_hash = ?2 \
                   AND (app_version IS NOT ?3 OR app_speaks IS NOT ?4)";
        let said = params![phone_key, host_key_hash, version, speaks];
        Ok(self.conn.execute(sql, said)? > 0)
    }

    /// Deletes phone `id` and keeps its key as a revoked one; says whether it was there. The key
    /// is kept under the host key the phone was paired under, which its row alone knows while the
    /// key's file cannot be read.
    pub(crate) fn phone_app_revoke(&self, id: i64) -> Result<bool> {
        let revoking = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let kept = "INSERT OR IGNORE INTO phone_apps_revoked (phone_key, host_key_hash) \
                    SELECT phone_key, host_key_hash FROM phone_apps WHERE id = ?1";
        revoking.execute(kept, params![id])?;
        let gone = revoking.execute("DELETE FROM phone_apps WHERE id = ?1", params![id])?;
        revoking.commit()?;
        Ok(gone > 0)
    }

    /// Deletes the phone with this key, paired under the host key with this hash, and keeps nothing
    /// of it; says whether it was there.
    fn phone_app_unpair(&self, phone_key: &str, host_key_hash: &str) -> Result<bool> {
        let sql = "DELETE FROM phone_apps WHERE phone_key = ?1 AND host_key_hash = ?2";
        let gone = self.conn.execute(sql, params![phone_key, host_key_hash])?;
        Ok(gone > 0)
    }

    /// Deletes the phones paired under any host key but the one with this hash, the keys that were
    /// revoked under one, and the pairings started under one.
    fn phone_apps_forget_others(&self, host_key_hash: &str) -> Result<()> {
        let forgetting = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        for table in ["phone_apps", "phone_apps_revoked", "phone_pairings"] {
            let sql = format!("DELETE FROM {table} WHERE host_key_hash <> ?1");
            forgetting.execute(&sql, params![host_key_hash])?;
        }
        forgetting.commit()?;
        Ok(())
    }
}

impl Core {
    /// The key phones know this host by, or none if none was made or its file was deleted.
    /// [`Error::HostKeyUnusable`] when one is there that cannot be read, or is no key.
    pub fn phone_host_key(&self) -> Result<Option<PhoneHostKey>> {
        host_key_read(&self.paths.phone_host_key())
    }

    /// The key phones know this host by, made now if there is none: for pairing a phone, which
    /// has to be told it. The phones paired under an earlier key are forgotten then; they
    /// already count no more. One that is there and cannot be used is an error, as in
    /// [`Core::phone_host_key`], and is left as it is.
    pub fn phone_host_key_or_new(&self) -> Result<PhoneHostKey> {
        if let Some(key) = self.phone_host_key()? {
            return Ok(key);
        }
        let key = host_key_made(&self.paths.phone_host_key())?;
        self.store().phone_apps_forget_others(&key.hashed())?;
        Ok(key)
    }

    /// The phone with this key, paired under the host key `under`, or none for one that was never
    /// paired or was revoked: the check of every connection and request of a phone. `under` is
    /// the key the phone reached this host by, the endpoint's own. Sets when the phone was last
    /// seen, as [`Core::paired_device`] does, unless it is connected: [`Core::phone_app_connected`]
    /// does it then.
    ///
    /// An error when that cannot be told, which must never pass for none: a phone told it is not
    /// paired forgets everything it holds of this host. [`Error::HostKeyGone`] is one: `under` is
    /// not the key that is there.
    pub fn phone_app(
        &self,
        under: &PhoneHostKey,
        key: &[u8; KEY_BYTES],
    ) -> Result<Option<PairedDevice>> {
        let found = phone_app_by_key_on(&self.store().conn, &hex(key), &under.hashed())?;
        self.phone_host_key_still(under)?;
        let Some(mut device) = found else {
            return Ok(None);
        };
        let now = seconds_now();
        let due = device.connected.is_none() && seen_due(&device, now);
        if due && self.store().phone_app_seen(device.id, now).is_ok() {
            device.last_seen_at = Some(now);
        }
        Ok(Some(device))
    }

    /// Notes that the phone with this key, paired under the host key `under`, is connected and which
    /// way. For the endpoint alone: as the phone gets in, as its way changes, and once a minute
    /// while it stays, since a note counts for [`CONNECTED_FOR`] seconds. Sets when it was last
    /// seen, unless that was less than [`SEEN_EVERY`](crate::SEEN_EVERY) ago.
    ///
    /// Publishes [`DEVICES_CHANGED`](crate::DEVICES_CHANGED) when the phone was not connected before,
    /// or was another way; the same said again publishes nothing. A phone that was revoked, or was
    /// never paired, is noted nowhere, which is no error.
    pub fn phone_app_connected(
        &self,
        under: &PhoneHostKey,
        key: &[u8; KEY_BYTES],
        way: PhoneWay,
    ) -> Result<()> {
        let news =
            self.store()
                .phone_app_connected(&hex(key), &under.hashed(), way, seconds_now())?;
        if news {
            self.paired_devices_changed();
        }
        Ok(())
    }

    /// Notes that the phone with this key, paired under the host key `under`, is connected no more.
    /// For the endpoint alone, once the last connection of the phone has ended.
    ///
    /// Publishes [`DEVICES_CHANGED`](crate::DEVICES_CHANGED) if it was noted as connected. One that
    /// was not, or is not paired, is no error.
    pub fn phone_app_disconnected(
        &self,
        under: &PhoneHostKey,
        key: &[u8; KEY_BYTES],
    ) -> Result<()> {
        let news = self
            .store()
            .phone_app_disconnected(&hex(key), &under.hashed())?;
        if news {
            self.paired_devices_changed();
        }
        Ok(())
    }

    /// Notes what the app on the phone with this key, paired under the host key `under`, said of
    /// itself as it connected: its `version`, and the protocol numbers it `speaks`, of which a few are
    /// kept. For the endpoint alone, before it decides whether the two fit, so that the list of
    /// devices names a phone that is turned away because they do not.
    ///
    /// Publishes [`DEVICES_CHANGED`](crate::DEVICES_CHANGED) if it said something else before, or
    /// nothing yet. A phone that is not paired is noted nowhere, which is no error.
    pub fn phone_app_said(
        &self,
        under: &PhoneHostKey,
        key: &[u8; KEY_BYTES],
        version: &str,
        speaks: &[u32],
    ) -> Result<()> {
        let speaks = serde_json::to_string(&noted(speaks))?;
        let news = self
            .store()
            .phone_app_said(&hex(key), &under.hashed(), version, &speaks)?;
        if news {
            self.paired_devices_changed();
        }
        Ok(())
    }

    /// Takes the phone with this key, paired under the host key `under`, off the list of paired
    /// devices, as the phone itself asked for. For the endpoint alone, by the key the phone's
    /// connection has proven.
    ///
    /// Unlike [`Core::pairing_revoke`] it keeps no key to tell the phone by later: the phone knows.
    /// One that is not on the list, as when the user revoked it a moment ago, is no error, since it
    /// is off either way.
    ///
    /// [`Error::HostKeyGone`] when `under` is not the key that is there, and then nothing is
    /// changed: put back, the file would bring the phone back.
    pub fn phone_app_unpair(&self, under: &PhoneHostKey, key: &[u8; KEY_BYTES]) -> Result<()> {
        self.phone_host_key_still(under)?;
        let news = self.store().phone_app_unpair(&hex(key), &under.hashed())?;
        if news {
            self.paired_devices_changed();
        }
        Ok(())
    }

    /// Who calls with this key, for a host that phones know by the key `under`: asked before the
    /// call is answered, by the key the caller is named by and has not proven yet. So it lets
    /// nobody in, which is [`Core::phone_app`]'s to say, and marks none as seen. An error as
    /// there.
    ///
    /// Whoever pairs comes before a revoked phone, so that one the user revoked can be paired again
    /// and is not told meanwhile that it is not paired.
    pub fn phone_caller(&self, under: &PhoneHostKey, key: &[u8; KEY_BYTES]) -> Result<PhoneCaller> {
        let found = self
            .store()
            .phone_caller(&hex(key), &under.hashed(), seconds_now())?;
        self.phone_host_key_still(under)?;
        Ok(found)
    }

    /// The keys of the phones paired now under the host key `under`: for the endpoint to keep
    /// places for them, by the key a caller names before it has proven it. Never for letting one
    /// in, which is [`Core::phone_app`]'s to say, and it marks none as seen. An error as there.
    pub fn phone_app_keys(&self, under: &PhoneHostKey) -> Result<HashSet<[u8; KEY_BYTES]>> {
        let written = self.store().phone_app_keys(&under.hashed())?;
        self.phone_host_key_still(under)?;
        Ok(written.iter().filter_map(|key| unhexed(key)).collect())
    }

    /// Refuses unless `under` is the host key that is there. Whoever reads the store asks it
    /// afterwards: making another key deletes the rows of this one, so a row that was not found
    /// says something only while this key still stands.
    pub(crate) fn phone_host_key_still(&self, under: &PhoneHostKey) -> Result<()> {
        if self.phone_host_key()?.as_ref() == Some(under) {
            Ok(())
        } else {
            Err(Error::HostKeyGone(self.paths.phone_host_key()))
        }
    }

    /// Pairs the phone with this key, called `name`. One that is paired already stays the device
    /// it is, under the new name. Makes the host key if there is none.
    ///
    /// Asks nobody, so no front end calls it: a phone gets in by the user's yes
    /// ([`Core::phone_pairing_answer`]). It is for tests, which need one that is paired. Refused
    /// with [`Error::DeviceNameInvalid`] for a name that cannot be kept.
    pub fn phone_app_add(&self, name: &str, key: &[u8; KEY_BYTES]) -> Result<PairedDevice> {
        let name = name_kept(name)?;
        let host = self.phone_host_key_or_new()?.hashed();
        let added = self
            .store()
            .phone_app_put(&name, &hex(key), &host, seconds_now())?;
        self.paired_devices_changed();
        Ok(added)
    }

    /// The phones on the list of paired devices: those paired under the host key there is, none
    /// when there is none. With one that cannot be read, every phone kept: whether they still
    /// count is not known, nobody gets in meanwhile, and the user can still revoke them.
    pub(crate) fn phone_apps_listed(&self) -> Result<Vec<PairedDevice>> {
        let under = match self.phone_host_key() {
            Ok(Some(host)) => Some(host.hashed()),
            Ok(None) => return Ok(Vec::new()),
            Err(_) => None,
        };
        self.store().phone_apps(under.as_deref())
    }

    /// Whether a phone is paired under the host key there is. An error when that cannot be told: the
    /// host key or the store cannot be read.
    pub(crate) fn phone_app_paired(&self) -> Result<bool> {
        let Some(host) = self.phone_host_key()? else {
            return Ok(false);
        };
        Ok(!self.store().phone_apps(Some(&host.hashed()))?.is_empty())
    }

    /// Whether the way in for phones is to be open here, now: the one decision, for the endpoint
    /// to ask at each look.
    ///
    /// Only while the user has both `remote_access` and `remote_phone` on, this process keeps
    /// house and is not leaving, and a phone is paired or a pairing is known: its code waits, its
    /// phone waits for the yes, or it ended a moment ago (`phone_pairing.rs`). While any of the
    /// first four is not so, neither the host key nor the store is read. Settings that cannot be
    /// read are no, since nobody can say that the user has them on. An error is for the host key
    /// and the store alone, and is no yes: an endpoint that is not open stays closed.
    ///
    /// Pairings that have been over for longer are deleted here, as the endpoint looks.
    pub fn phone_endpoint_wanted(&self) -> Result<bool> {
        if !self.house_here() || self.phones_left() {
            return Ok(false);
        }
        let on = |settings: Settings| settings.remote_access && settings.remote_phone;
        if !self.settings().is_ok_and(on) {
            return Ok(false);
        }
        let Some(host) = self.phone_host_key()? else {
            return Ok(false);
        };
        let (host, now) = (host.hashed(), seconds_now());
        let store = self.store();
        store.phone_pairings_forget(now)?;
        Ok(!store.phone_apps(Some(&host))?.is_empty() || store.phone_pairing_known(&host, now)?)
    }

    /// Whether front ends show anything of the phone app: only while the user turned it on
    /// (`remote_phone`) or a phone is paired. The one value every front end asks, since the app
    /// is not released, and a switch that leads nowhere would only puzzle whoever finds it. Not
    /// a protection, so what cannot be read counts as no.
    #[must_use]
    pub fn phone_app_shown(&self) -> bool {
        let on = self.settings().is_ok_and(|settings| settings.remote_phone);
        on || self
            .phone_apps_listed()
            .is_ok_and(|phones| !phones.is_empty())
    }

    /// How the way in for phones stands, as its endpoint last said
    /// ([`Core::phone_connection_set`]).
    #[must_use]
    pub fn phone_connection(&self) -> PhoneConnection {
        lock(&self.remote_server.phone).clone()
    }

    /// Says how the way in for phones stands. For the endpoint alone.
    ///
    /// A change is published as [`Core::remote_problem_set`]'s is, and the same said again, as
    /// at every look, publishes nothing.
    pub fn phone_connection_set(&self, now: PhoneConnection) {
        let mut held = lock(&self.remote_server.phone);
        if *held == now {
            return;
        }
        *held = now;
        drop(held);
        self.remote_access_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unusable(read: Result<Option<PhoneHostKey>>) -> String {
        match read {
            Err(Error::HostKeyUnusable { reason, .. }) => reason,
            other => panic!("it was taken: {other:?}"),
        }
    }

    #[test]
    fn a_new_key_is_whole_the_users_alone_and_stays_the_one_there_is() {
        let dir = tempfile::tempdir().expect("temp dir");
        // Its folder is made with it: a data directory may not be there yet.
        let path = dir.path().join("data").join("phone-host.key");
        assert_eq!(host_key_read(&path).expect("reads"), None);
        let made = host_key_made(&path).expect("makes one");
        assert_eq!(host_key_read(&path).expect("reads"), Some(made.clone()));
        let file = std::fs::metadata(&path).expect("is there");
        assert_eq!(file.permissions().mode() & 0o777, 0o600);
        assert_eq!(file.len(), KEY_BYTES as u64);
        // Another process that found none and makes one now takes this one.
        assert_eq!(host_key_made(&path).expect("takes it"), made);
        // Nothing is left beside it.
        let beside = std::fs::read_dir(dir.path().join("data")).expect("lists");
        assert_eq!(beside.count(), 1);
    }

    #[test]
    fn a_key_that_others_can_read_is_the_users_alone_again_once_it_was_read() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("phone-host.key");
        let key = host_key_made(&path).expect("makes one");
        // The last is the user's alone already, and stays as the user set it.
        for (put_back, after) in [
            (0o644, 0o600),
            (0o640, 0o600),
            (0o604, 0o600),
            (0o400, 0o400),
        ] {
            let allowed = std::fs::Permissions::from_mode(put_back);
            std::fs::set_permissions(&path, allowed).expect("sets");
            assert_eq!(host_key_read(&path).expect("reads"), Some(key.clone()));
            let file = std::fs::metadata(&path).expect("is there");
            assert_eq!(file.permissions().mode() & 0o777, after, "{put_back:o}");
        }
    }

    #[test]
    fn of_many_that_make_a_key_at_once_all_have_the_same_one() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("phone-host.key");
        let start = std::sync::Barrier::new(8);
        let made = std::sync::Mutex::new(Vec::new());
        let making = || {
            start.wait();
            let key = host_key_made(&path).expect("has one");
            lock(&made).push(key);
        };
        std::thread::scope(|scope| (0..8).for_each(|_| drop(scope.spawn(making))));
        let there = host_key_read(&path).expect("reads").expect("is there");
        assert_eq!(*lock(&made), vec![there; 8]);
    }

    #[test]
    fn a_key_that_is_there_and_is_none_is_said_and_left_as_it_is() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("phone-host.key");
        for held in [&[][..], &[7; 31], &[7; 33], &[0; 32]] {
            std::fs::write(&path, held).expect("writes");
            let read = unusable(host_key_read(&path));
            assert_ne!(read, "");
            assert!(host_key_made(&path).is_err(), "{read}");
            assert_eq!(std::fs::read(&path).expect("reads"), held);
        }
        // Something there that cannot be read at all, whoever asks.
        std::fs::remove_file(&path).expect("removes");
        std::fs::create_dir(&path).expect("makes");
        let read = unusable(host_key_read(&path));
        assert!(read.contains("cannot be read"), "{read}");
        assert!(host_key_made(&path).is_err());
        assert!(path.is_dir());
        // A link that leads nowhere is not taken for no key without end.
        std::fs::remove_dir(&path).expect("removes");
        std::os::unix::fs::symlink(dir.path().join("nowhere"), &path).expect("links");
        assert!(host_key_made(&path).is_err());
    }

    #[test]
    fn a_note_of_a_phone_counts_for_ninety_seconds_and_none_from_further_ahead() {
        let read = |until, way| connected_at(1_000, Some(way), Some(until));
        for (until, counts) in [
            (999, false),
            (1_000, false),
            (1_001, true),
            (1_000 + CONNECTED_FOR, true),
            // The clock was set back since.
            (1_001 + CONNECTED_FOR, false),
            (9_000, false),
        ] {
            let direct = counts.then_some(PhoneWay::Direct);
            assert_eq!(read(until, "direct"), direct, "{until}");
            let relay = counts.then_some(PhoneWay::Relay);
            assert_eq!(read(until, "relay"), relay, "{until}");
        }
        for unknown in ["", "Direct", "carrier pigeon"] {
            assert_eq!(read(1_050, unknown), None, "{unknown}");
        }
        assert_eq!(connected_at(1_000, None, Some(1_050)), None);
        assert_eq!(connected_at(1_000, Some("direct"), None), None);
    }

    #[test]
    fn what_has_to_be_updated_goes_by_the_numbers_of_both_sides() {
        for (host, app, mark) in [
            (&[1][..], &[1][..], None),
            (&[2, 1], &[1], Some(PhoneAppMark::AppBehind)),
            (&[1], &[2, 1], Some(PhoneAppMark::HostBehind)),
            (&[2, 1], &[2, 1], None),
            (&[3, 2], &[2, 1], Some(PhoneAppMark::AppBehind)),
            (&[2, 1], &[3, 2], Some(PhoneAppMark::HostBehind)),
            (&[3, 2], &[1], Some(PhoneAppMark::AppTooOld)),
            (&[1], &[3, 2], Some(PhoneAppMark::HostTooOld)),
            // The host dropped the older one for a security hole.
            (&[3], &[2, 1], Some(PhoneAppMark::AppTooOld)),
            (&[3], &[3, 2], None),
            // The app named none.
            (&[1], &[], Some(PhoneAppMark::AppTooOld)),
        ] {
            let speaks = serde_json::to_string(app).expect("writes");
            let said = PhoneAppSaid::kept(host, Some("0.4.41".to_string()), Some(&speaks));
            let expected = PhoneAppSaid {
                version: "0.4.41".to_string(),
                mark,
            };
            assert_eq!(said, Some(expected), "host {host:?}, app {app:?}");
        }
    }

    #[test]
    fn an_app_whose_numbers_cannot_be_read_was_never_heard() {
        let version = || Some("0.4.41".to_string());
        for speaks in ["", "1", "[1", "[-1]", "[\"1\"]", "{\"speaks\":[1]}"] {
            let said = PhoneAppSaid::kept(&[1], version(), Some(speaks));
            assert_eq!(said, None, "{speaks}");
        }
        assert_eq!(PhoneAppSaid::kept(&[1], version(), None), None);
        assert_eq!(PhoneAppSaid::kept(&[1], None, Some("[1]")), None);
        assert_eq!(PhoneAppSaid::kept(&[1], None, None), None);
    }

    #[test]
    fn a_host_key_is_never_shown() {
        let shown = format!("{:?}", PhoneHostKey([0xab; KEY_BYTES]));
        assert_eq!(shown, "PhoneHostKey(..)");
    }
}
