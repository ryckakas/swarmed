//! What the store has of a phone's pushes, in the phone's own row (`phone_apps`), so that it goes with
//! the phone: as it is revoked, unpairs itself, or a new host key is made. Of a phone that is revoked
//! some of it is kept elsewhere for a while (`last.rs`), and nothing here reads that.
//!
//! - **The address, the key and the secret of a phone are read here and handed to what encrypts and
//!   sends,** and are in no `Debug`: a row that holds them has none.
//! - **A change is made only while the address is still the one it is about.** An answer of the push
//!   service comes seconds after it was asked, and the phone may have registered another meanwhile.
//! - **The number is given out by the store,** in one statement, before a push is made. So no two
//!   pushes have the same, and a later one has a higher, whichever Swarmed sends it. It goes by the
//!   clock too, for a database that was put back from a backup.

use std::collections::{BTreeSet, HashMap, HashSet};

use rusqlite::{OptionalExtension, Row, params};
use serde::de::DeserializeOwned;
use serde_json::Value;
use swarmed_protocol::{PushRegistration, WaitingKind};

use super::PhonePush;
use super::waiting::Told;
use crate::error::Result;
use crate::phone_app::connected_until;
use crate::store::Store;

/// A phone that is registered, as its row has it. It has no `Debug`, since that would print where the
/// phone gets its pushes and what they are encrypted with.
pub(super) struct Registered {
    pub(super) id: i64,
    pub(super) address: String,
    pub(super) key: String,
    pub(super) secret: String,
    /// The kinds that are off on it.
    pub(super) off: BTreeSet<WaitingKind>,
    /// What it was last told.
    pub(super) told: HashSet<Told>,
    /// The protocol numbers that its app speaks.
    pub(super) speaks: Vec<u32>,
    /// Until when it counts as connected, in seconds since 1970, if it is.
    pub(super) connected_until: Option<i64>,
}

/// How one phone's pushes stand by its row, before that is held against the signing key there is.
struct Kept {
    address: Option<String>,
    signer: Option<String>,
    lost: bool,
}

impl Kept {
    /// How they stand with `signer` as the signing key's mark, or none for a phone that never
    /// registered, or does not want any more.
    fn standing(&self, signer: Option<&str>) -> Option<PhonePush> {
        let registered = self.address.is_some();
        if registered && self.signer.as_deref() == signer {
            return Some(PhonePush::On);
        }
        (registered || self.lost).then_some(PhonePush::Lost)
    }
}

/// Those of a list in JSON that this version knows. One of a newer Swarmed costs only itself.
pub(super) fn each_known<Known: DeserializeOwned, All: FromIterator<Known>>(
    listed: Option<&str>,
) -> All {
    let listed: Vec<Value> = listed
        .and_then(|listed| serde_json::from_str(listed).ok())
        .unwrap_or_default();
    listed
        .into_iter()
        .filter_map(|one| serde_json::from_value(one).ok())
        .collect()
}

fn registered_from_row(row: &Row<'_>, now: i64) -> rusqlite::Result<Registered> {
    let text = |at: usize| row.get::<_, Option<String>>(at);
    Ok(Registered {
        id: row.get(0)?,
        address: row.get(1)?,
        key: row.get(2)?,
        secret: row.get(3)?,
        off: each_known(text(4)?.as_deref()),
        told: each_known(text(5)?.as_deref()),
        speaks: each_known(text(6)?.as_deref()),
        connected_until: connected_until(now, text(7)?.as_deref(), row.get(8)?),
    })
}

fn kept_from_row(row: &Row<'_>) -> rusqlite::Result<Kept> {
    Ok(Kept {
        address: row.get(1)?,
        signer: row.get(2)?,
        lost: row.get(3)?,
    })
}

/// Where a registration leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Leads {
    /// To where the one before did, encrypted and signed the same.
    WhereItDid,
    /// Somewhere else than the one before, which may have led nowhere by the end.
    Elsewhere,
    /// Somewhere, for a phone that had none, or had ended it.
    Somewhere,
}

impl Store {
    /// The phones paired under the host key with this hash that are registered for pushes signed with
    /// the key with this mark.
    pub(super) fn push_phones(
        &self,
        host_key_hash: &str,
        signer: &str,
        now: i64,
    ) -> Result<Vec<Registered>> {
        let sql = "SELECT id, push_address, push_key, push_secret, push_off, push_told, app_speaks, \
                   connected_way, connected_until FROM phone_apps \
                   WHERE host_key_hash = ?1 AND push_signer = ?2 AND push_address IS NOT NULL \
                   AND push_key IS NOT NULL AND push_secret IS NOT NULL ORDER BY id";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map(params![host_key_hash, signer], |row| {
            registered_from_row(row, now)
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// How the pushes of every phone stand that has something said of them, by its id, with this mark
    /// of the signing key there is.
    pub(super) fn pushes_standing(&self, signer: Option<&str>) -> Result<HashMap<i64, PhonePush>> {
        let sql = "SELECT id, push_address, push_signer, push_lost FROM phone_apps";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, kept_from_row(row)?)))?;
        let rows: Vec<(i64, Kept)> = rows.collect::<rusqlite::Result<_>>()?;
        let standing = |(id, kept): (i64, Kept)| Some((id, kept.standing(signer)?));
        Ok(rows.into_iter().filter_map(standing).collect())
    }

    /// The id of the phone with this key, paired under the host key with this hash.
    pub(super) fn push_phone(&self, phone_key: &str, host_key_hash: &str) -> Result<Option<i64>> {
        let sql = "SELECT id FROM phone_apps WHERE phone_key = ?1 AND host_key_hash = ?2";
        let found = params![phone_key, host_key_hash];
        let id = self.conn.query_row(sql, found, |row| row.get(0));
        Ok(id.optional()?)
    }

    /// Keeps where and how phone `id` gets its pushes, in place of what it said before. If that leads
    /// elsewhere, what the phone was told is forgotten: nobody knows whether it came.
    pub(super) fn push_register(
        &self,
        id: i64,
        to: &PushRegistration,
        signer: &str,
    ) -> Result<Leads> {
        let (address, key, secret) = (to.address.as_str(), to.key.written(), to.secret.written());
        let sql = "SELECT push_address = ?2 AND push_key = ?3 AND push_secret = ?4 \
                   AND push_signer = ?5 FROM phone_apps \
                   WHERE id = ?1 AND (push_address IS NOT NULL OR push_lost = 1)";
        let as_before = params![id, address, key, secret, signer];
        let as_before = self.conn.query_row(sql, as_before, |row| row.get(0));
        let leads = match as_before.optional()? {
            Some(Some(true)) => Leads::WhereItDid,
            Some(Some(false) | None) => Leads::Elsewhere,
            None => Leads::Somewhere,
        };
        let sql = "UPDATE phone_apps SET push_address = ?2, push_key = ?3, push_secret = ?4, \
                   push_signer = ?5, push_off = ?6, push_lost = 0, \
                   push_told = CASE WHEN ?7 THEN push_told END WHERE id = ?1";
        let off = serde_json::to_string(&to.off)?;
        let still_told = leads == Leads::WhereItDid;
        let kept = params![id, address, key, secret, signer, off, still_told];
        self.conn.execute(sql, kept)?;
        Ok(leads)
    }

    /// Forgets where phone `id` gets its pushes, and what it was told, as its user wants none.
    pub(super) fn push_end(&self, id: i64) -> Result<()> {
        let sql = "UPDATE phone_apps SET push_address = NULL, push_key = NULL, push_secret = NULL, \
                   push_signer = NULL, push_off = NULL, push_told = NULL, push_lost = 0 \
                   WHERE id = ?1";
        self.conn.execute(sql, params![id])?;
        Ok(())
    }

    /// Forgets `address` of phone `id`, which is of no use any more. Says whether it had that address.
    pub(super) fn push_lost(&self, id: i64, address: &str) -> Result<bool> {
        let sql = "UPDATE phone_apps SET push_address = NULL, push_key = NULL, push_secret = NULL, \
                   push_signer = NULL, push_lost = 1 WHERE id = ?1 AND push_address = ?2";
        Ok(self.conn.execute(sql, params![id, address])? > 0)
    }

    /// The number of the next push to phone `id` at `address`, higher than any before it, or none if
    /// the phone is not there any more. `millis` is the time in milliseconds since 1970.
    pub(super) fn push_number(&self, id: i64, address: &str, millis: i64) -> Result<Option<i64>> {
        let sql = "UPDATE phone_apps SET push_number = MAX(COALESCE(push_number, 0) + 1, ?3) \
                   WHERE id = ?1 AND push_address = ?2 RETURNING push_number";
        let asked = params![id, address, millis];
        let number = self.conn.query_row(sql, asked, |row| row.get(0));
        Ok(number.optional()?)
    }

    /// Keeps what phone `id` was told at `address`. Says whether it has that address still.
    pub(super) fn push_told(&self, id: i64, address: &str, told: &[Told]) -> Result<bool> {
        let sql = "UPDATE phone_apps SET push_told = ?3 WHERE id = ?1 AND push_address = ?2";
        let told = serde_json::to_string(told)?;
        Ok(self.conn.execute(sql, params![id, address, told])? > 0)
    }
}
