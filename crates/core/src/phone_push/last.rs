//! The last push to a phone: that it is not paired any more (#876).
//!
//! An app that is closed would hear of it only as its user next opens it, and until then it keeps its
//! notices, what was typed there, and its key. So whoever revokes a phone leaves behind what it takes to
//! tell it, and the Swarmed that keeps house sends that.
//!
//! - **What it takes moves as the phone is deleted,** in the same transaction, from the phone's row to
//!   where its key is kept as a revoked one ([`LastPush::kept_on`]). Only while notices are on, and only
//!   if the phone has an address that works. A phone that unpaired itself knows, and leaves nothing.
//! - **Nothing else can be sent with it.** A row is read as a [`Revoked`], which can do one thing: make
//!   this one push. What looks for phones to tell what waits never reads these rows.
//! - **It goes at once,** and after a failure by the same rules as any other push (`tries.rs`), one at a
//!   time for each phone. Nothing has to settle first, and it holds nothing up that waits for others.
//! - **It ends with an empty row,** which is then the key of a revoked phone and no more: once the push
//!   service took it, or does not know the address; after [`TOLD_WITHIN`]; once there is another signing
//!   key; and once a switch that notices need is off. A phone that is paired anew takes the whole row
//!   with it, and so does a new host key. What comes of a push that was under way then finds nothing.
//! - **Only a switch that is read as off counts as off.** Settings are at their default where they cannot
//!   be read, which would end it for good ([`turned_off`]). Until they can be read nothing is sent.
//! - **A clock that is wrong keeps nothing for ever.** An end that is further ahead than any that is
//!   written, by more than [`AHEAD_AT_MOST`], counts as over, as when the clock was years ahead while the
//!   phone was revoked.
//! - **Every Swarmed deletes what is over,** by its time or by a switch that is off, and by the same
//!   function as the one that sends ([`Core::phone_push_revoked`]): as it arrives, as a switch is turned
//!   off through it, and every [`CLEARED_EVERY`] while it does not keep house. So nothing stays behind
//!   while notices are off and nobody sends, nor beside a Swarmed from before all this that keeps house.
//! - **What ended here and could not be written** is not sent again by this process, and is written at a
//!   later look. After a restart it may go twice, which tells the phone nothing new.
//! - **While there is no such row,** as nearly always, a look reads one table and writes nothing.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rusqlite::{Row, Transaction, params};
use swarmed_protocol::Push;

use super::kept::each_known;
use super::message::{About, Content, PhonePushMessage, Recipient, made, number_for};
use super::sending::sooner;
use super::signing::SigningKey;
use super::tries::{Came, Tries};
use super::{PhonePushAnswer, PhonePushNext, PhonePushTime};
use crate::error::Result;
use crate::store::Store;
use crate::{Core, lenient, lock};

/// For how long, in seconds, it is tried to tell a phone. After that its user has most likely opened the
/// app, or will not.
const TOLD_WITHIN: i64 = 7 * 24 * 60 * 60;

/// By how many seconds the clock that an end was written by may be ahead of the one it is read by. A look
/// takes its time before it reads the store, and a phone can be revoked in between, by another process
/// too. A clock is also set right by a little now and then.
const AHEAD_AT_MOST: i64 = 60;

/// How often a Swarmed that does not keep house looks for what is over.
const CLEARED_EVERY: Duration = Duration::from_mins(5);

/// That a phone which is revoked now is to be told so.
pub(crate) struct LastPush {
    /// The mark of the signing key there is. An address for another one does not work.
    signer: String,
    /// Until when it is tried, in seconds since 1970.
    until: i64,
}

impl LastPush {
    /// Keeps what it takes to tell phone `id`, if its row has that. The phone's key is among the revoked
    /// ones by then, and its row still there.
    pub(crate) fn kept_on(&self, revoking: &Transaction<'_>, id: i64) -> Result<()> {
        let sql = "UPDATE phone_apps_revoked SET device_id = phone.id, \
                   push_address = phone.push_address, push_key = phone.push_key, \
                   push_secret = phone.push_secret, push_signer = phone.push_signer, \
                   app_speaks = phone.app_speaks, push_until = ?3 \
                   FROM phone_apps AS phone WHERE phone.id = ?1 AND phone.push_signer = ?2 \
                   AND phone.push_address IS NOT NULL \
                   AND phone_apps_revoked.phone_key = phone.phone_key \
                   AND phone_apps_revoked.host_key_hash = phone.host_key_hash";
        revoking.execute(sql, params![id, self.signer, self.until])?;
        Ok(())
    }
}

/// A phone that was revoked and is still to be told. It has no `Debug`, since that would print where the
/// phone gets its pushes and what they are encrypted with.
struct Revoked {
    /// The id that it had, which no other device ever has.
    id: i64,
    /// The hash of the host key that it was paired under.
    host: String,
    address: String,
    key: String,
    secret: String,
    signer: String,
    speaks: Vec<u32>,
    until: i64,
}

impl Revoked {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        let text = |at: usize| row.get::<_, Option<String>>(at);
        Ok(Self {
            id: row.get(0)?,
            host: row.get(1)?,
            address: row.get(2)?,
            // What is not there cannot be used, which is seen as the push is made.
            key: text(3)?.unwrap_or_default(),
            secret: text(4)?.unwrap_or_default(),
            signer: text(5)?.unwrap_or_default(),
            speaks: each_known(text(6)?.as_deref()),
            until: row.get::<_, Option<i64>>(7)?.unwrap_or_default(),
        })
    }

    /// Whether its time is up at `now`, or its end is one that nobody wrote by a clock that was right.
    const fn is_over(&self, now: i64) -> bool {
        let left = self.until.saturating_sub(now);
        left <= 0 || left > TOLD_WITHIN + AHEAD_AT_MOST
    }

    /// The push that tells this phone that it is not paired any more, or none if what is kept of it
    /// cannot be used.
    fn told(&self, signer: &SigningKey, now: i64) -> Result<Option<PhonePushMessage>> {
        let Some(to) = Recipient::of(&self.address, &self.key, &self.secret)? else {
            return Ok(None);
        };
        let content = Content {
            body: &Push::NotPaired.written(number_for(&self.speaks)),
            // It shows nothing, so there is nothing to wake the phone for.
            urgent: false,
            about: About::NotPaired,
        };
        made(self.id, to, content, signer, now).map(Some)
    }
}

impl Store {
    /// The phones that were revoked and are still to be told, under any host key.
    fn push_revoked(&self) -> Result<Vec<Revoked>> {
        let sql = "SELECT device_id, host_key_hash, push_address, push_key, push_secret, \
                   push_signer, app_speaks, push_until FROM phone_apps_revoked \
                   WHERE device_id IS NOT NULL AND push_address IS NOT NULL ORDER BY device_id";
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map([], Revoked::from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Keeps of the revoked phone that had this id nothing but its key. One that is not there any more is
    /// no error.
    fn push_revoked_end(&self, id: i64) -> Result<()> {
        let sql = "UPDATE phone_apps_revoked SET device_id = NULL, push_address = NULL, \
                   push_key = NULL, push_secret = NULL, push_signer = NULL, app_speaks = NULL, \
                   push_until = NULL WHERE device_id = ?1";
        self.conn.execute(sql, params![id])?;
        Ok(())
    }
}

/// How it stands with the last push to one phone.
#[derive(Debug, Default)]
struct Last {
    tries: Tries,
    /// Whether it has ended, and its row is only to be emptied.
    ended: bool,
}

impl Last {
    /// From when on it may go, if that is later than `now`. Else it goes now.
    fn waits_until(&mut self, now: Instant) -> Option<Instant> {
        self.tries.give_up(now);
        let later = self.tries.free_at().filter(|at| *at > now);
        if later.is_none() {
            self.tries.handed_out(now);
        }
        later
    }

    fn came(&mut self, answer: PhonePushAnswer, now: Instant) -> Came {
        let came = self.tries.came(answer, now);
        self.ended = came != Came::Not;
        came
    }
}

/// How it stands with the last pushes.
#[derive(Debug, Default)]
pub(super) struct Lasts {
    /// Each by the id that the phone had.
    each: Mutex<HashMap<i64, Last>>,
    /// When this process, not keeping house, last looked for what is over.
    cleared: Mutex<Option<Instant>>,
}

impl Lasts {
    /// Forgets all but those of these phones.
    fn only(&self, phones: &[Revoked]) {
        let there = |id: i64| phones.iter().any(|phone| phone.id == id);
        lock(&self.each).retain(|id, _| there(*id));
    }

    fn with<T>(&self, id: i64, what: impl FnOnce(&mut Last) -> T) -> T {
        what(lock(&self.each).entry(id).or_default())
    }

    fn has_ended(&self, id: i64) -> bool {
        lock(&self.each).get(&id).is_some_and(|last| last.ended)
    }

    /// Whether it is time again `now` to look for what is over, which counts as done with that.
    fn clears(&self, now: Instant) -> bool {
        let mut cleared = lock(&self.cleared);
        let due = cleared.is_none_or(|at| now.saturating_duration_since(at) >= CLEARED_EVERY);
        if due {
            *cleared = Some(now);
        }
        due
    }
}

/// Whether the settings file at `path` says that a switch which notices need is off, as it does by not
/// naming it. A file or a switch that cannot be read says nothing.
fn turned_off(path: &Path) -> bool {
    let Ok(text) = lenient::read_if_there(path) else {
        return false;
    };
    let Ok(said) = text.unwrap_or_default().parse::<toml::Table>() else {
        return false;
    };
    let off = |switch: &str| {
        let on = said.get(switch).map_or(Some(false), toml::Value::as_bool);
        on == Some(false)
    };
    ["remote_access", "remote_phone", "remote_push"]
        .into_iter()
        .any(off)
}

impl Core {
    /// What is to be kept of a phone that is revoked at `now`, in seconds since 1970, so that it can be
    /// told: none unless notices are on and there is a key to sign with.
    pub(crate) fn phone_push_last_kept(&self, now: i64) -> Option<LastPush> {
        if !self.phone_pushes_on() {
            return None;
        }
        let signer = SigningKey::read(&self.paths.phone_push_key()).ok()??;
        Some(LastPush {
            signer: signer.mark(),
            until: now.saturating_add(TOLD_WITHIN),
        })
    }

    /// The next last push to send `now`, or when to ask again. For the Swarmed that keeps house, whatever
    /// the settings say: what is not to be sent any more is deleted here.
    pub(super) fn phone_push_last(&self, now: PhonePushTime) -> Result<PhonePushNext> {
        let mut next = PhonePushNext::default();
        let phones = self.phone_push_revoked(now)?;
        self.phone_push.last.only(&phones);
        if phones.is_empty() {
            return Ok(next);
        }
        let Some(from) = self.phone_push_sender()? else {
            return Ok(next);
        };
        let mut phones = phones.iter().filter(|phone| phone.host == from.host);
        while next.message.is_none()
            && let Some(phone) = phones.next()
        {
            let its_own = self.phone_push_last_to(phone, &from.signer, now)?;
            next.ask_again = sooner(next.ask_again, its_own.ask_again);
            next.message = its_own.message;
        }
        Ok(next)
    }

    /// The last push to `phone`, if it may go `now`, or when it may.
    fn phone_push_last_to(
        &self,
        phone: &Revoked,
        signer: &SigningKey,
        now: PhonePushTime,
    ) -> Result<PhonePushNext> {
        let waits = |last: &mut Last| last.waits_until(now.ticks);
        let ask_again = self.phone_push.last.with(phone.id, waits);
        let message = match ask_again {
            Some(_) => None,
            None => self.phone_push_last_message(phone, signer, now)?,
        };
        Ok(PhonePushNext { message, ask_again })
    }

    /// The revoked phones that are still to be told at `now`. What is kept of all others is deleted: the
    /// one place that decides that, whoever looks.
    fn phone_push_revoked(&self, now: PhonePushTime) -> Result<Vec<Revoked>> {
        let phones = self.store().push_revoked()?;
        if phones.is_empty() {
            return Ok(phones);
        }
        let off = turned_off(&self.paths.settings());
        let last = &self.phone_push.last;
        let over =
            |phone: &Revoked| off || phone.is_over(now.seconds()) || last.has_ended(phone.id);
        let (over, left): (Vec<_>, Vec<_>) = phones.into_iter().partition(over);
        for phone in over {
            self.store().push_revoked_end(phone.id)?;
        }
        Ok(left)
    }

    /// Deletes what is over `now` of what is kept of revoked phones, and sends nothing. For any Swarmed,
    /// as it arrives and as a switch is turned off here. What keeps it from that is no reason not to
    /// start or not to save: whoever looks next does it.
    pub(crate) fn phone_push_clear(&self, now: PhonePushTime) {
        self.phone_push_revoked(now).ok();
    }

    /// Does the same every few minutes for a Swarmed that does not keep house, at one of its looks for
    /// what others wrote. The one that does looks far more often (`phone_push_last`), unless it is from
    /// before there was anything to delete.
    pub(crate) fn phone_push_clear_beside(&self, now: PhonePushTime) {
        if !self.house_here() && self.phone_push.last.clears(now.ticks) {
            self.phone_push_clear(now);
        }
    }

    /// The push to `phone`, or none if it cannot be told, and then nothing is kept for it.
    fn phone_push_last_message(
        &self,
        phone: &Revoked,
        signer: &SigningKey,
        now: PhonePushTime,
    ) -> Result<Option<PhonePushMessage>> {
        // The push service takes at an address only what is signed with the key that it is for.
        let made = if phone.signer == signer.mark() {
            phone.told(signer, now.seconds())
        } else {
            Ok(None)
        };
        match &made {
            Ok(Some(_)) => {}
            Ok(None) => self.store().push_revoked_end(phone.id)?,
            Err(_) => {
                let back = |last: &mut Last| last.tries.taken_back();
                self.phone_push.last.with(phone.id, back);
            }
        }
        made
    }

    /// Hears what came `now` of the last push to the phone that had this id.
    pub(super) fn phone_push_last_came(
        &self,
        id: i64,
        answer: PhonePushAnswer,
        now: PhonePushTime,
    ) -> Result<Came> {
        let came = |last: &mut Last| last.came(answer, now.ticks);
        let came = self.phone_push.last.with(id, came);
        if came != Came::Not {
            self.store().push_revoked_end(id)?;
        }
        Ok(came)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_that_does_not_keep_house_looks_for_what_is_over_every_five_minutes() {
        let (lasts, now) = (Lasts::default(), Instant::now());
        let looks = (0..=900).filter(|second| lasts.clears(now + Duration::from_secs(*second)));
        assert_eq!(looks.collect::<Vec<_>>(), [0, 300, 600, 900]);
    }
}
