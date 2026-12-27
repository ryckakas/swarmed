//! Pairing the phone app with a one-time code and the user's yes (#858). The endpoint a phone calls
//! is `swarmed-serve`'s (`phone/`); it asks everything here and decides nothing itself. A front end
//! starts a pairing, looks at how it stands, and answers for the user.
//!
//! How one goes:
//!
//! 1. [`Core::phone_pairing_start`] makes the code: this host's ID, its relays, and 32 random bytes
//!    that are the seed of a one-time key. The phone reads it from the front end's QR code.
//! 2. The phone calls with the code's key and claims it ([`Core::phone_pairing_claim`]): its name,
//!    and the public half of its own key. That uses the code up.
//! 3. It calls again with its own key ([`Core::phone_pairing_called`]), which the connection
//!    proves. Only now a number is made, which both sides show.
//! 4. The user compares the two and says yes ([`Core::phone_pairing_answer`]). That is the one
//!    place that lets a phone in: the yes and the new device are one transaction.
//!
//! - **Strangers stay refused while a code waits.** Whoever has the code calls with the code's key,
//!   which this host knows, so nobody else has to be let near ([`Core::phone_caller`]).
//! - **The code's key lets nobody in.** It buys one claim. The seed is in the code alone: the store
//!   keeps its public half, so a copy of the store pairs nobody. A phone that names the code's key
//!   as its own is turned away, since everyone who saw the code has that one.
//! - **Everything goes through the store,** since the command that shows the code and the Swarmed
//!   that answers phones are two processes. The latter writes how its way in stands onto the
//!   pairing ([`Core::phone_pairing_stands`]), also when nothing changed since it was started.
//! - **A pairing nobody looks at any more is over soon,** whatever it waits for
//!   ([`PhonePairingTimes::lease`]): a front end that was killed leaves no code that can be used and
//!   no way in open. It has ended then as if the front end had ended it. That is so too when the
//!   computer slept, or the front end was paused, for longer than that. A look renews the lease only
//!   once half of it is gone, so that looking every second does not write every second.
//! - **The code's five minutes begin when a relay answers,** at the look that finds it. No phone can
//!   call before that. The yes has five minutes of its own, which begin with the claim. Looking moves
//!   neither.
//! - **One at a time** for each data directory: a new pairing ends the one before.
//! - **Other relays end it too** ([`Core::phone_pairing_relays_changed`]), whether a phone has used
//!   the code or not: the code names the relays from before. Who changes the list because no relay
//!   answers would else be shown a code that leads nowhere, as soon as a new one does. The front
//!   end hears why, and starts again. An older Swarmed that shows the code hears only that it is
//!   over.
//! - **None is started without a relay** ([`Error::PhoneRelaysUnusable`]), which is said before
//!   anything is written. The code gets the list as it is once the pairing is there: one that
//!   changes meanwhile is in the code, or ends the pairing.
//! - **The claim is one transaction.** The same phone claiming again, since it lost the answer, gets
//!   the same one. Another phone hears that the code was used. Only the claim that uses the code up
//!   writes: whoever has the code can claim as often as they like, and must not hold up what others
//!   write.
//! - **No claim hears that a phone is paired.** The key it names is not proven, so whoever has the
//!   code could ask for any. A phone that is in already, and claims while the code waits, hears only
//!   that it is to call again, and the code stays for another: called with its own key, it is let
//!   in. At any other time it hears what a phone nobody knows would.
//! - **Known for two minutes after its end** ([`PhonePairingTimes::known`]), and the way in stays
//!   open that long, so that a phone can hear why it was not paired, also where no other phone is.
//!   That is for the code's key and the phone that claimed it alone. Then the row goes, the phone's
//!   name and key with it. It goes at the next look of the Swarmed that keeps house, or as the next
//!   pairing starts; while the phone app is off, nothing looks. A code no relay was up for ends at
//!   once.
//! - **Off is off, also meanwhile.** With `remote_access` or `remote_phone` turned off, everything
//!   closes at the next look, whether a code waits or a phone waits for the yes. A yes pairs nobody
//!   then, nor while no Swarmed keeps house: the phone it is for cannot be there. The pairing stays
//!   as it is, so that the question can come again. A no counts always.
//! - **What a phone calls itself is a stranger's text:** made one short line, without what is not
//!   seen or turns the direction of text ([`shown_name`]), and never a reason to refuse the claim.
//! - **This host's own name** is the computer's, told with the number and nowhere else: a suggestion
//!   for what the app calls it. The system is asked for it, and each program that is gets
//!   [`NAME_WITHIN`]: quitting waits for a start that is under way.
//! - **Not reachable through `configure`**, not even as a proposal (`configure.rs`), and nothing of
//!   it is logged.

use std::fmt;
use std::process::Command;
use std::time::Duration;

use ed25519_dalek::SigningKey;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use serde::Serialize;
use swarmed_protocol::{PairingCode, PairingWord, shown_name};

use crate::account_usage::seconds_now;
use crate::error::{Error, Result};
use crate::pairing::{CODE_LIFETIME, PairedDevice, hashed, hex, qr_rows, random_bytes};
use crate::phone_app::{
    KEY_BYTES, PhoneConnection, PhoneHostKey, phone_app_by_key_on, phone_app_put_on,
};
use crate::phone_words::PATIENCE;
use crate::shellenv::output_within;
use crate::store::Store;
use crate::{Core, Settings};

/// What a phone is called that gave no name one could show.
const PHONE: &str = "Phone";

/// What this host is called where its computer has no name.
const HOST: &str = "Swarmed";

/// How long a program that is asked for the computer's name may take. Either is done in a few
/// milliseconds.
const NAME_WITHIN: Duration = Duration::from_secs(1);

/// A pairing just started, with the code a phone reads.
///
/// Whoever has the code can claim it, so its `Debug` shows neither the code nor its QR code. It is
/// serialised for one reply alone, to the window that asked for the code.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct PhonePairing {
    /// Its id, for looking at it, answering and ending it.
    pub id: i64,
    /// The code, as text for the app to take.
    pub code: String,
    /// The QR code of `code`, as [`crate::PairingStart::qr`] holds one.
    pub qr: Vec<String>,
}

impl fmt::Debug for PhonePairing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PhonePairing")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// How a pairing stands ([`Core::phone_pairing_look`]).
///
/// The last seven are its end: it stays as it is from then on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhonePairingStage {
    /// No Swarmed answers phones now, so nobody can pair: why.
    NotServed(PhoneUnserved),
    /// The Swarmed that keeps house has said nothing of this pairing yet. It looks every few
    /// seconds; one that stays silent for longer is of a version that cannot pair phones.
    Unheard,
    /// The host has no relay now, so no phone can call: how its way in stands. Before the code's
    /// time has begun it begins only once a relay answers; after that it goes on.
    NoRelay(PhoneConnection),
    /// The code waits for a phone.
    Waits {
        /// Until when, in seconds since 1970.
        until: i64,
    },
    /// A phone used the code up, and has not called with its own key yet. It does so by itself.
    Scanned {
        /// What the phone calls itself, fit to show in one line.
        name: String,
        /// Until when the user can say yes, in seconds since 1970.
        until: i64,
    },
    /// A phone asks to be paired: the user has to compare the number and answer.
    Asks {
        /// What the phone calls itself, fit to show in one line.
        name: String,
        /// The four digits the phone shows too.
        number: String,
        /// Until when the user can say yes, in seconds since 1970.
        until: i64,
    },
    /// The user said yes, and the phone is on the list of paired devices.
    Paired(PairedDevice),
    /// The user said no.
    Refused,
    /// The code's time ran out before a phone used it.
    Expired,
    /// A phone used the code, and nobody said yes in time.
    Unanswered {
        /// What the phone called itself, fit to show in one line.
        name: String,
    },
    /// Another pairing was started after it.
    Replaced,
    /// The relays this host is found at were changed, and the code names those from before.
    RelaysChanged,
    /// It is over for another reason: it was ended ([`Core::phone_pairing_end`]), nobody looked at
    /// it for longer than [`PhonePairingTimes::lease`], as while the computer slept, the host key
    /// it was made under is gone, or it has been over for so long that nothing is kept of it.
    Ended,
}

/// Why no Swarmed answers phones, whoever is paired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhoneUnserved {
    /// Remote access is off (`remote_access`).
    RemoteAccessOff,
    /// The phone app is off (`remote_phone`).
    PhoneAppOff,
    /// Neither the app nor `swarmed serve` runs on this data.
    NoHouse,
}

/// How long the parts of a pairing last, in seconds, and how often one is looked at, as only a test
/// changes it: the default is what Swarmed does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhonePairingTimes {
    /// How long it stays open at most after a look, and half of that at least.
    pub lease: i64,
    /// How long the code can be used once a relay has answered.
    pub code: i64,
    /// How long the user has for the yes, once a phone used the code.
    pub answer: i64,
    /// How long it is known after its end, for the phone to hear why.
    pub known: i64,
    /// For how long no relay is nothing to speak of in Settings (`phone_settings.rs`).
    pub patience: i64,
    /// How often Settings looks at the one a window has open (`phone_settings.rs`).
    pub look_every: Duration,
}

impl Default for PhonePairingTimes {
    fn default() -> Self {
        Self {
            lease: 30,
            code: CODE_LIFETIME,
            answer: CODE_LIFETIME,
            known: 2 * 60,
            patience: PATIENCE,
            look_every: Duration::from_secs(1),
        }
    }
}

/// How a pairing ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Paired,
    Refused,
    Replaced,
    RelaysChanged,
    Ended,
    /// Its own time ran out. Never written: the row's times say it, to every process at once, as
    /// they do when nobody looked at it any more.
    Expired,
}

impl End {
    /// As the store has it.
    const fn written(self) -> &'static str {
        match self {
            Self::Paired => "paired",
            Self::Refused => "refused",
            Self::Replaced => "replaced",
            Self::RelaysChanged => "relays_changed",
            Self::Ended => "ended",
            Self::Expired => "expired",
        }
    }

    /// What the store has. A word of a newer Swarmed's says only that it is over.
    fn read(written: &str) -> Self {
        [
            Self::Paired,
            Self::Refused,
            Self::Replaced,
            Self::RelaysChanged,
            Self::Expired,
        ]
        .into_iter()
        .find(|end| end.written() == written)
        .unwrap_or(Self::Ended)
    }

    /// Whether the front end is to hear of it also where no relay was up for the pairing: it did
    /// not end it itself, and would take a row that is gone for another reason.
    const fn is_news(self) -> bool {
        matches!(self, Self::RelaysChanged)
    }

    /// What the phone hears of it.
    const fn word(self) -> PairingWord {
        match self {
            Self::Paired => PairingWord::Paired,
            Self::Refused => PairingWord::Refused,
            Self::Expired => PairingWord::Expired,
            Self::Replaced | Self::RelaysChanged | Self::Ended => PairingWord::Ended,
        }
    }
}

/// The phone that used a code up.
struct Claimant {
    name: String,
    key: String,
}

/// A pairing as the store has it.
struct Held {
    id: i64,
    host_key_hash: String,
    host_name: String,
    way_in: Option<String>,
    phone: Option<Claimant>,
    number: Option<String>,
    ended: Option<End>,
    lease_until: i64,
    time_until: Option<i64>,
}

/// The columns of a pairing, as [`held_from_row`] reads them.
const COLUMNS: &str = "id, host_key_hash, host_name, way_in, phone_name, phone_key, number, \
                       ended, lease_until, time_until";

/// What makes a pairing open, at the time `?1`: that [`Held::end`] gives none.
const OPEN: &str = "ended IS NULL AND lease_until > ?1 AND IFNULL(time_until > ?1, TRUE)";

fn held_from_row(row: &Row<'_>) -> rusqlite::Result<Held> {
    let (name, key): (Option<String>, Option<String>) = (row.get(4)?, row.get(5)?);
    let ended: Option<String> = row.get(7)?;
    Ok(Held {
        id: row.get(0)?,
        host_key_hash: row.get(1)?,
        host_name: row.get(2)?,
        way_in: row.get(3)?,
        phone: name.zip(key).map(|(name, key)| Claimant { name, key }),
        number: row.get(6)?,
        ended: ended.map(|written| End::read(&written)),
        lease_until: row.get(8)?,
        time_until: row.get(9)?,
    })
}

impl Held {
    /// How it ended, if it has by `now`. Of its two times the one that ran out first says it, so
    /// that it stays the same end once the other has run out too.
    fn end(&self, now: i64) -> Option<End> {
        let ran_out = match self.time_until {
            Some(time) if time <= now && time <= self.lease_until => Some(End::Expired),
            _ => (self.lease_until <= now).then_some(End::Ended),
        };
        self.ended.or(ran_out)
    }

    /// The end of its own time, which the first look that finds a relay begins.
    fn time_at_look(&self, now: i64, times: &PhonePairingTimes) -> Option<i64> {
        let answers = matches!(self.way_in(), Some(PhoneConnection::Relay { .. }));
        let begun = answers.then_some(now + times.code);
        self.time_until.or(begun)
    }

    /// Whether a look at it has something to write down.
    fn moves_on(&self, now: i64, times: &PhonePairingTimes) -> bool {
        let renews = self.lease_until - now <= times.lease / 2;
        let begins = self.time_at_look(now, times) != self.time_until;
        self.end(now).is_none() && (renews || begins)
    }

    /// How the way in for phones stands, as the Swarmed that keeps house last said on it. What a
    /// newer one says that this one cannot read is no relay yet.
    fn way_in(&self) -> Option<PhoneConnection> {
        let written = self.way_in.as_deref()?;
        Some(serde_json::from_str(written).unwrap_or(PhoneConnection::Connecting))
    }

    /// How it stands while it is open.
    fn stage(self) -> PhonePairingStage {
        // Its own time has begun in every stage that shows this.
        let until = self.time_until.unwrap_or(self.lease_until);
        let way_in = self.way_in();
        match (self.phone, self.number) {
            (Some(Claimant { name, .. }), Some(number)) => PhonePairingStage::Asks {
                name,
                number,
                until,
            },
            (Some(Claimant { name, .. }), None) => PhonePairingStage::Scanned { name, until },
            (None, _) => match way_in {
                None => PhonePairingStage::Unheard,
                Some(PhoneConnection::Relay { .. }) => PhonePairingStage::Waits { until },
                Some(stands) => PhonePairingStage::NoRelay(stands),
            },
        }
    }
}

/// What somebody `said` they are called, as it can be shown ([`shown_name`]), or `otherwise` when
/// nothing is left of it.
fn name_or(said: &str, otherwise: &str) -> String {
    let name = shown_name(said);
    if name.is_empty() {
        otherwise.to_string()
    } else {
        name
    }
}

/// What this computer is called: its name in macOS, or its host name.
fn computer_name() -> String {
    let scutil = ("/usr/sbin/scutil", &["--get", "ComputerName"][..]);
    name_by(
        cfg!(target_os = "macos").then_some(scutil),
        ("uname", &["-n"]),
    )
}

/// A program and what it is started with.
type Asked<'a> = (&'a str, &'a [&'a str]);

/// What `named` says this computer is called, or else what `host` says is its host name, or
/// [`HOST`].
fn name_by(named: Option<Asked<'_>>, host: Asked<'_>) -> String {
    let named = named.and_then(printed).or_else(|| {
        let host = printed(host)?;
        // The network's part of it says nothing to a person.
        Some(host.trim_end().trim_end_matches(".local").to_string())
    });
    name_or(&named.unwrap_or_default(), HOST)
}

/// What `program` prints, or none if it fails, prints nothing or takes longer than [`NAME_WITHIN`].
fn printed((program, arguments): Asked<'_>) -> Option<String> {
    let ran = output_within(Command::new(program).args(arguments), NAME_WITHIN)
        .filter(|ran| ran.status.success())?;
    let said = String::from_utf8_lossy(&ran.stdout).into_owned();
    (!said.trim().is_empty()).then_some(said)
}

/// The public half of the key with this seed.
fn public_half(seed: &[u8; KEY_BYTES]) -> [u8; KEY_BYTES] {
    SigningKey::from_bytes(seed).verifying_key().to_bytes()
}

/// The seed of a new one-time key.
fn new_seed() -> Result<[u8; KEY_BYTES]> {
    <[u8; KEY_BYTES]>::try_from(random_bytes(KEY_BYTES)?).map_err(|_| {
        Error::Io(std::io::Error::other(
            "the system gave too few random bytes",
        ))
    })
}

/// Four random digits.
fn new_number() -> Result<String> {
    let random = random_bytes(size_of::<u64>())?;
    // Of 2⁶⁴ values, none of the 10,000 numbers has one more than another that anybody could notice.
    let number = random
        .iter()
        .fold(0_u64, |number, byte| (number << 8) | u64::from(*byte))
        % 10_000;
    Ok(format!("{number:04}"))
}

/// What a new pairing is written down with.
struct Started<'a> {
    code_key: &'a str,
    host_key_hash: &'a str,
    host_name: &'a str,
}

/// Who claims which code, and under which host key. Keys as they are written.
struct Claiming<'a> {
    code_key: &'a str,
    host_key_hash: &'a str,
    phone_name: &'a str,
    phone_key: &'a str,
}

/// What a claim comes to.
enum Claimed {
    /// The phone hears this, and nothing changes.
    Hears(PairingWord),
    /// It uses up the code of the pairing with this id.
    UsesUp(i64),
}

/// What `claim` comes to by what is in the store now. Changes nothing.
fn claimed_on(on: &Connection, claim: &Claiming<'_>, now: i64) -> Result<Claimed> {
    let which = "code_key = ?1 AND host_key_hash = ?2 AND known_until > ?3";
    let known = params![claim.code_key, claim.host_key_hash, now];
    let Some(held) = held_by(on, which, known)? else {
        return Ok(Claimed::Hears(PairingWord::Ended));
    };
    let paired = phone_app_by_key_on(on, claim.phone_key, claim.host_key_hash)?.is_some();
    let by_this_phone = held.phone.as_ref().map(|by| by.key == claim.phone_key);
    Ok(Claimed::Hears(match (held.end(now), by_this_phone) {
        // Everyone who saw the code has this key, so it is nobody's own.
        _ if claim.phone_key == claim.code_key => PairingWord::TryAgain,
        (_, Some(false)) => PairingWord::Used,
        // It is let in as it calls again. While the code waits, that leaves it for another. After
        // that only the phone hears this which the code has paired.
        (None | Some(End::Paired), _) if paired => PairingWord::CallAgain,
        // Revoked since.
        (Some(End::Paired), _) => PairingWord::Used,
        (Some(end), _) => end.word(),
        (None, Some(true)) => PairingWord::CallAgain,
        (None, None) => return Ok(Claimed::UsesUp(held.id)),
    }))
}

/// The pairing that `which` finds, by `values`.
fn held_by(
    on: &Connection,
    which: &str,
    values: impl rusqlite::Params,
) -> rusqlite::Result<Option<Held>> {
    let sql =
        format!("SELECT {COLUMNS} FROM phone_pairings WHERE {which} ORDER BY id DESC LIMIT 1");
    on.query_row(&sql, values, held_from_row).optional()
}

/// Ends as `end` the pairings that are open and that `which` finds by `?4`; says whether there was
/// one. One that no relay was up for is known to no phone, so nothing is kept of it unless its
/// front end is to hear of this ([`End::is_news`]).
fn ended_on(
    on: &Connection,
    which: &str,
    id: i64,
    end: End,
    now: i64,
    times: &PhonePairingTimes,
) -> rusqlite::Result<bool> {
    let sql = format!(
        "UPDATE phone_pairings SET ended = ?2, \
         known_until = CASE WHEN time_until IS NULL AND NOT ?5 THEN ?1 ELSE ?3 END \
         WHERE {OPEN} AND {which}"
    );
    let values = params![now, end.written(), now + times.known, id, end.is_news()];
    Ok(on.execute(&sql, values)? > 0)
}

impl Store {
    /// A transaction no other process writes beside, from its first look on.
    fn alone(&self) -> rusqlite::Result<Transaction<'_>> {
        Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)
    }

    /// Writes a new pairing down, as one just looked at, and ends the one before.
    fn phone_pairing_put(
        &self,
        started: &Started<'_>,
        now: i64,
        times: &PhonePairingTimes,
    ) -> Result<i64> {
        self.phone_pairings_forget(now)?;
        let starting = self.alone()?;
        ended_on(&starting, "id <> ?4", 0, End::Replaced, now, times)?;
        let sql = "INSERT INTO phone_pairings \
                   (code_key, host_key_hash, host_name, lease_until, known_until) \
                   VALUES (?1, ?2, ?3, ?4, ?4) RETURNING id";
        let Started {
            code_key,
            host_key_hash,
            host_name,
        } = started;
        let row = params![code_key, host_key_hash, host_name, now + times.lease];
        let id = starting.query_row(sql, row, |row| row.get(0))?;
        starting.commit()?;
        Ok(id)
    }

    /// Deletes the pairings that have been over for so long that no phone is told of them any more.
    /// Looks first: this is asked every few seconds, and a write would hold up others.
    pub(crate) fn phone_pairings_forget(&self, now: i64) -> Result<()> {
        let sql = "SELECT EXISTS (SELECT 1 FROM phone_pairings WHERE known_until <= ?1)";
        if self.conn.query_row(sql, params![now], |row| row.get(0))? {
            let sql = "DELETE FROM phone_pairings WHERE known_until <= ?1";
            self.conn.execute(sql, params![now])?;
        }
        Ok(())
    }

    /// Whether a pairing is known under the host key with this hash: it is open, or was a moment
    /// ago.
    pub(crate) fn phone_pairing_known(&self, host_key_hash: &str, now: i64) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM phone_pairings \
                   WHERE host_key_hash = ?1 AND known_until > ?2)";
        let known = params![host_key_hash, now];
        Ok(self.conn.query_row(sql, known, |row| row.get(0))?)
    }

    /// Pairing `id`, after moving on what a look moves on: its lease, and the code's time, which
    /// begins once a relay has answered.
    fn phone_pairing_looked(
        &self,
        id: i64,
        now: i64,
        times: &PhonePairingTimes,
    ) -> Result<Option<Held>> {
        let look = || held_by(&self.conn, "id = ?1", params![id]);
        // The time a claim has begun in between stays. While there is none, the pairing is known to
        // nobody once it is over.
        let sql = format!(
            "UPDATE phone_pairings SET lease_until = ?3, time_until = IFNULL(time_until, ?4), \
             known_until = IFNULL(MIN(?3, IFNULL(time_until, ?4)) + ?5, ?3) \
             WHERE {OPEN} AND id = ?2"
        );
        let mut held = look()?;
        // Until there is nothing to write: a relay may have answered in between, or a phone come.
        while let Some(seen) = held.as_ref().filter(|held| held.moves_on(now, times)) {
            let time = seen.time_at_look(now, times);
            let moved = params![now, id, now + times.lease, time, times.known];
            self.conn.execute(&sql, moved)?;
            held = look()?;
        }
        Ok(held)
    }

    /// Writes how the way in for phones stands onto the pairing that is open, unless it says so
    /// already.
    fn phone_pairing_way_in(&self, stands: &str, now: i64) -> Result<()> {
        let which = format!("{OPEN} AND way_in IS NOT ?2");
        let anew = params![now, stands];
        if held_by(&self.conn, &which, anew)?.is_some() {
            let sql = format!("UPDATE phone_pairings SET way_in = ?2 WHERE {which}");
            self.conn.execute(&sql, anew)?;
        }
        Ok(())
    }

    /// Uses a code up for a phone, and gives what the phone hears.
    fn phone_pairing_claimed(
        &self,
        claim: &Claiming<'_>,
        now: i64,
        times: &PhonePairingTimes,
    ) -> Result<PairingWord> {
        if let Claimed::Hears(word) = claimed_on(&self.conn, claim, now)? {
            return Ok(word);
        }
        let claiming = self.alone()?;
        // Asked again, now that nobody writes beside: another phone may have been first.
        let id = match claimed_on(&claiming, claim, now)? {
            Claimed::Hears(word) => return Ok(word),
            Claimed::UsesUp(id) => id,
        };
        // The time for the yes begins. The lease is the looks' to renew.
        let sql = "UPDATE phone_pairings SET phone_name = ?2, phone_key = ?3, time_until = ?4, \
                   known_until = MIN(lease_until, ?4) + ?5 WHERE id = ?1";
        let phone = params![
            id,
            claim.phone_name,
            claim.phone_key,
            now + times.answer,
            times.known
        ];
        claiming.execute(sql, phone)?;
        claiming.commit()?;
        Ok(PairingWord::CallAgain)
    }

    /// The latest pairing this phone claimed, under the host key with this hash.
    fn phone_pairing_of(
        &self,
        phone_key: &str,
        host_key_hash: &str,
        now: i64,
    ) -> Result<Option<Held>> {
        let which = "phone_key = ?1 AND host_key_hash = ?2 AND known_until > ?3";
        let found = held_by(&self.conn, which, params![phone_key, host_key_hash, now])?;
        Ok(found)
    }

    /// Gives pairing `id` its number, if it is open and has none.
    fn phone_pairing_numbered(&self, id: i64, number: &str, now: i64) -> Result<()> {
        let sql = format!(
            "UPDATE phone_pairings SET number = ?3 WHERE {OPEN} AND id = ?2 AND number IS NULL \
             AND phone_key IS NOT NULL"
        );
        self.conn.execute(&sql, params![now, id, number])?;
        Ok(())
    }

    /// Pairs the phone that asks in pairing `id`, if one does: the phone has called with its own
    /// key, both sides show the number, the pairing is open, and it was started under the host key
    /// with this hash. All or nothing, so that no yes pairs a phone for a pairing that has ended.
    fn phone_pairing_paired(
        &self,
        id: i64,
        host_key_hash: &str,
        now: i64,
        times: &PhonePairingTimes,
    ) -> Result<Option<PairedDevice>> {
        let pairing = self.alone()?;
        let which = format!("{OPEN} AND id = ?2 AND host_key_hash = ?3 AND number IS NOT NULL");
        let asking = held_by(&pairing, &which, params![now, id, host_key_hash])?;
        let Some(phone) = asking.and_then(|held| held.phone) else {
            return Ok(None);
        };
        let device = phone_app_put_on(&pairing, &phone.name, &phone.key, host_key_hash, now)?;
        ended_on(&pairing, "id = ?4", id, End::Paired, now, times)?;
        pairing.commit()?;
        Ok(Some(device))
    }

    /// Ends pairing `id` as `end`, if it is open.
    fn phone_pairing_over(
        &self,
        id: i64,
        end: End,
        now: i64,
        times: &PhonePairingTimes,
    ) -> Result<bool> {
        Ok(ended_on(&self.conn, "id = ?4", id, end, now, times)?)
    }
}

impl Core {
    /// Starts pairing a phone app, and ends the pairing before, if one is open. Made whether phones
    /// can reach this host or not: [`Core::phone_pairing_look`] says what is in the way. Makes the
    /// host key if there is none, and gives an error as [`Core::phone_host_key_or_new`] does, or
    /// [`Error::PhoneRelaysUnusable`] when the user names relays and none can be used.
    ///
    /// The code is for the user's eyes: whoever has it can use it up, and nobody gets in without
    /// the user's yes.
    pub fn phone_pairing_start(&self) -> Result<PhonePairing> {
        // Before anything is written, the host key among it.
        self.phone_relays_for_a_code()?;
        let host = self.phone_host_key_or_new()?;
        let secret = new_seed()?;
        let started = Started {
            code_key: &hex(&public_half(&secret)),
            host_key_hash: &hashed(host.bytes()),
            host_name: &computer_name(),
        };
        let id =
            self.store()
                .phone_pairing_put(&started, seconds_now(), &self.phone_pairing_times)?;
        // Read only now that the pairing is there: a list that changes from here on ends it.
        let relays = self
            .phone_relays_for_a_code()
            .inspect_err(|_| drop(self.phone_pairing_end(id)))?;
        // So that the way in opens at once where it is this process that opens it.
        self.remote_access_changed();
        let code = PairingCode {
            host: public_half(host.bytes()),
            secret,
            relays,
        };
        let code = code.written();
        let qr = qr_rows(&code);
        Ok(PhonePairing { id, code, qr })
    }

    /// How pairing `id` stands. For a front end to ask about every second, for as long as it shows
    /// the pairing: that is what keeps it open. Not looked at for longer than half of
    /// [`PhonePairingTimes::lease`], it may be over, and for longer than all of it, it is, as
    /// [`PhonePairingStage::Ended`]. That can be the first a front end hears after the computer
    /// slept. The look that finds a relay is what the code's time begins at.
    pub fn phone_pairing_look(&self, id: i64) -> Result<PhonePairingStage> {
        let now = seconds_now();
        let looked = self
            .store()
            .phone_pairing_looked(id, now, &self.phone_pairing_times)?;
        let Some(held) = looked else {
            return Ok(PhonePairingStage::Ended);
        };
        if let Some(end) = held.end(now) {
            return self.phone_pairing_ended(held, end);
        }
        // One that cannot be read is said by the Swarmed that keeps house.
        let under = self.phone_host_key().map(|key| key.map(|key| key.hashed()));
        if under.is_ok_and(|under| under.as_ref() != Some(&held.host_key_hash)) {
            return Ok(PhonePairingStage::Ended);
        }
        let unserved = self.phone_unserved()?;
        Ok(unserved.map_or_else(|| held.stage(), PhonePairingStage::NotServed))
    }

    /// The stage of a pairing that has ended.
    fn phone_pairing_ended(&self, held: Held, end: End) -> Result<PhonePairingStage> {
        Ok(match (end, held.phone) {
            (End::Paired, Some(phone)) => {
                let store = self.store();
                let device = phone_app_by_key_on(&store.conn, &phone.key, &held.host_key_hash)?;
                // Revoked again since, there is none to show.
                device.map_or(PhonePairingStage::Ended, PhonePairingStage::Paired)
            }
            (End::Refused, _) => PhonePairingStage::Refused,
            (End::Expired, Some(phone)) => PhonePairingStage::Unanswered { name: phone.name },
            (End::Expired, None) => PhonePairingStage::Expired,
            (End::Replaced, _) => PhonePairingStage::Replaced,
            (End::RelaysChanged, _) => PhonePairingStage::RelaysChanged,
            (End::Ended | End::Paired, _) => PhonePairingStage::Ended,
        })
    }

    /// Why no Swarmed answers phones now, or none if one does.
    fn phone_unserved(&self) -> Result<Option<PhoneUnserved>> {
        let Settings {
            remote_access,
            remote_phone,
            ..
        } = self.settings()?;
        Ok(if !remote_access {
            Some(PhoneUnserved::RemoteAccessOff)
        } else if !remote_phone {
            Some(PhoneUnserved::PhoneAppOff)
        } else if !self.house_kept() {
            Some(PhoneUnserved::NoHouse)
        } else {
            None
        })
    }

    /// The user's answer to the phone that asks in pairing `id`: the one place that lets a phone
    /// in. Gives the device a yes paired. None after a no, and after a yes that does not count: no
    /// phone has asked with a number yet, the pairing is over, or no Swarmed answers phones now,
    /// which changes nothing of the pairing. [`Core::phone_pairing_look`] says which.
    ///
    /// Whoever calls it with a yes has it from the user, who compared the number on both sides.
    pub fn phone_pairing_answer(&self, id: i64, yes: bool) -> Result<Option<PairedDevice>> {
        let (now, times) = (seconds_now(), self.phone_pairing_times);
        if !yes {
            self.store()
                .phone_pairing_over(id, End::Refused, now, &times)?;
            return Ok(None);
        }
        if self.phone_unserved()?.is_some() {
            return Ok(None);
        }
        let Some(host) = self.phone_host_key()? else {
            return Ok(None);
        };
        let paired = self
            .store()
            .phone_pairing_paired(id, &host.hashed(), now, &times)?;
        if paired.is_some() {
            self.paired_devices_changed();
        }
        Ok(paired)
    }

    /// Ends pairing `id`: its code pairs nobody from now on, and a phone that waits hears that it is
    /// over. One that is over already stays as it ended.
    pub fn phone_pairing_end(&self, id: i64) -> Result<()> {
        let times = self.phone_pairing_times;
        self.store()
            .phone_pairing_over(id, End::Ended, seconds_now(), &times)?;
        Ok(())
    }

    /// Ends the pairing that is open, if one is, since its code names other relays than those this
    /// host is found at from now on. For the endpoint alone, as it begins to go by a new list, and
    /// whether a phone has used the code or not. The front end hears it as
    /// [`PhonePairingStage::RelaysChanged`], and a phone that waits hears that the pairing is over.
    pub fn phone_pairing_relays_changed(&self) -> Result<()> {
        let (now, times) = (seconds_now(), self.phone_pairing_times);
        let end = End::RelaysChanged;
        ended_on(&self.store().conn, "id <> ?4", 0, end, now, &times)?;
        Ok(())
    }

    /// What a phone hears that called with the key of a code, `code_key`, and claims it for its own
    /// key, `phone_key`, which it has not proven here. For the endpoint alone, which is open with
    /// the host key `under`. An error when it cannot be told, as in [`Core::phone_app`].
    ///
    /// This lets nobody in and shows no number: the phone has to call with its own key.
    pub fn phone_pairing_claim(
        &self,
        under: &PhoneHostKey,
        code_key: &[u8; KEY_BYTES],
        name: &str,
        phone_key: &[u8; KEY_BYTES],
    ) -> Result<PairingWord> {
        let claim = Claiming {
            code_key: &hex(code_key),
            host_key_hash: &under.hashed(),
            phone_name: &name_or(name, PHONE),
            phone_key: &hex(phone_key),
        };
        let word =
            self.store()
                .phone_pairing_claimed(&claim, seconds_now(), &self.phone_pairing_times)?;
        self.phone_host_key_still(under)?;
        Ok(word)
    }

    /// What a phone hears that called with its own key, `phone_key`, which it has proven, and that
    /// claimed a code before: the number while it waits for the user's yes, which is made at the
    /// first call, and then how it ended. For the endpoint alone, which asks again until it has
    /// ended; `under` and errors as in [`Core::phone_pairing_claim`].
    pub fn phone_pairing_called(
        &self,
        under: &PhoneHostKey,
        phone_key: &[u8; KEY_BYTES],
    ) -> Result<PairingWord> {
        let (phone, host) = (hex(phone_key), under.hashed());
        let word = self.phone_pairing_word(&phone, &host)?;
        self.phone_host_key_still(under)?;
        Ok(word)
    }

    /// As [`Core::phone_pairing_called`], with both keys as they are written.
    fn phone_pairing_word(&self, phone_key: &str, host_key_hash: &str) -> Result<PairingWord> {
        let now = seconds_now();
        let store = self.store();
        let look = || store.phone_pairing_of(phone_key, host_key_hash, now);
        let mut found = look()?;
        if let Some(held) = &found
            && held.end(now).is_none()
            && held.number.is_none()
        {
            store.phone_pairing_numbered(held.id, &new_number()?, now)?;
            found = look()?;
        }
        let Some(held) = found else {
            return Ok(PairingWord::Ended);
        };
        Ok(match (held.end(now), held.number) {
            // Not for a phone the user revoked again right after.
            (Some(End::Paired), _)
                if phone_app_by_key_on(&store.conn, phone_key, host_key_hash)?.is_none() =>
            {
                PairingWord::Ended
            }
            (Some(end), _) => end.word(),
            (None, Some(number)) => PairingWord::Number {
                number,
                host: held.host_name,
            },
            (None, None) => PairingWord::TryAgain,
        })
    }

    /// Says how the way in for phones stands to the pairing that is open, for the process that shows
    /// its code. For the endpoint alone, at each of its looks: a pairing that was just started has
    /// heard nothing yet. While the way in is off, nothing is read or written.
    pub fn phone_pairing_stands(&self, now: &PhoneConnection) -> Result<()> {
        if *now == PhoneConnection::Off {
            return Ok(());
        }
        let stands = serde_json::to_string(now)?;
        self.store().phone_pairing_way_in(&stands, seconds_now())
    }

    /// Makes the parts of a pairing last otherwise. For tests, which cannot wait for minutes.
    pub fn set_phone_pairing_times(&mut self, times: PhonePairingTimes) {
        self.phone_pairing_times = times;
    }
}

#[cfg(test)]
mod tests {
    use swarmed_protocol::{MOST_RELAYS, RELAY_LENGTH};

    use super::*;
    use crate::pairing::{MAX_NAME_CHARS, name_kept};

    /// The rule itself is the protocol's, and tested there.
    #[test]
    fn what_a_phone_calls_itself_can_always_be_kept_as_a_devices_name() {
        assert_eq!(name_or(" Pixel\n9 ", PHONE), "Pixel 9");
        for nothing in ["", "\n", "\u{202E}\u{3164}"] {
            assert_eq!(name_or(nothing, PHONE), PHONE, "{nothing:?}");
        }
        // The two limits are one number: a longer name is cut to just what is kept.
        let long = "é".repeat(500);
        assert_eq!(name_or(&long, PHONE), "é".repeat(MAX_NAME_CHARS));
        for said in ["Pixel", "\n", "a\u{202E}\u{1b}b", &long] {
            let shown = name_or(said, PHONE);
            let kept = name_kept(&shown);
            assert_eq!(kept.expect("is kept"), shown);
        }
    }

    #[test]
    fn the_computer_has_a_name_of_one_line() {
        let name = computer_name();
        assert_eq!(shown_name(&name), name);
    }

    /// Quitting waits for a start under way, and with it for both of these.
    #[test]
    fn a_program_that_hangs_is_ended_and_the_next_is_asked_for_the_name() {
        let hangs = ("/bin/sh", &["-c", "exec sleep 60"][..]);
        let began = std::time::Instant::now();
        assert_eq!(name_by(Some(hangs), ("echo", &["studio.local"])), "studio");
        assert_eq!(name_by(Some(hangs), hangs), HOST);
        let took = began.elapsed();
        // Three of them, with room for a computer that is busy.
        assert!(took >= 3 * NAME_WITHIN, "{took:?}");
        assert!(took < Duration::from_secs(30), "{took:?}");
    }

    /// A user may name as many relays as a phone takes, each as long as it may be.
    #[test]
    fn a_code_with_the_most_and_the_longest_relays_still_has_a_qr_code() {
        let relay = |at: usize| format!("https://{at}{}/", "a".repeat(RELAY_LENGTH - 10));
        let code = PairingCode {
            host: [0xa5; KEY_BYTES],
            secret: [0x5a; KEY_BYTES],
            relays: (0..MOST_RELAYS).map(relay).collect(),
        };
        assert!(code.relays.iter().all(|relay| relay.len() == RELAY_LENGTH));
        assert_ne!(qr_rows(&code.written()), Vec::<String>::new());
    }

    #[test]
    fn a_number_is_four_digits_and_seldom_the_same() {
        let numbers: std::collections::HashSet<String> =
            std::iter::repeat_with(|| new_number().expect("makes one"))
                .take(200)
                .collect();
        let digits =
            |number: &String| number.len() == 4 && number.bytes().all(|byte| byte.is_ascii_digit());
        assert!(numbers.iter().all(digits), "{numbers:?}");
        assert!(numbers.len() > 150, "{}", numbers.len());
    }

    /// The first test vector of RFC 8032: the store's public half is the one iroh proves.
    #[test]
    fn the_public_half_is_ed25519s() {
        let seed = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
        let public = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
        let bytes = |text: &str| {
            let byte = |at: usize| u8::from_str_radix(&text[2 * at..2 * at + 2], 16);
            std::array::from_fn(|at| byte(at).expect("hex"))
        };
        assert_eq!(hex(&public_half(&bytes(seed))), public);
    }

    #[test]
    fn a_pairing_shows_nothing_of_its_code() {
        let pairing = PhonePairing {
            id: 7,
            code: "SWARMED1-SECRET".to_string(),
            qr: vec!["10101".to_string()],
        };
        assert_eq!(format!("{pairing:?}"), "PhonePairing { id: 7, .. }");
    }

    /// What an earlier version wrote onto a pairing, which the command of another may read.
    #[test]
    fn how_the_way_in_stands_is_written_the_same_for_good() {
        let relay = "https://relay.example./".to_string();
        let why = || "no answer".to_string();
        for (stands, written) in [
            (PhoneConnection::Connecting, r#""connecting""#),
            (
                PhoneConnection::Relay {
                    relay: relay.clone(),
                },
                r#"{"relay":{"relay":"https://relay.example./"}}"#,
            ),
            (
                PhoneConnection::NoRelay {
                    since: 5,
                    why: why(),
                },
                r#"{"no_relay":{"since":5,"why":"no answer"}}"#,
            ),
            (
                PhoneConnection::RelayRefuses { since: 5, relay },
                r#"{"relay_refuses":{"since":5,"relay":"https://relay.example./"}}"#,
            ),
            (
                PhoneConnection::HostKey(why()),
                r#"{"host_key":"no answer"}"#,
            ),
            (
                PhoneConnection::CouldNotOpen(why()),
                r#"{"could_not_open":"no answer"}"#,
            ),
        ] {
            assert_eq!(serde_json::to_string(&stands).expect("writes"), written);
            let read: PhoneConnection = serde_json::from_str(written).expect("reads");
            assert_eq!(read, stands);
        }
    }

    #[test]
    fn an_end_is_read_as_it_was_written_and_an_unknown_one_is_only_an_end() {
        for end in [
            End::Paired,
            End::Refused,
            End::Replaced,
            End::RelaysChanged,
            End::Ended,
        ] {
            assert_eq!(End::read(end.written()), end);
        }
        assert_eq!(End::read("eaten"), End::Ended);
    }
}
