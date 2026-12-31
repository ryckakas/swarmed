//! Handing a push out to whoever sends it, `swarmed-serve`, and hearing what came of it.
//!
//! - **Everything is asked anew right before a push is sent** ([`Core::phone_push_next`]): this
//!   Swarmed keeps house and is not leaving, the three settings are on, and the phone is paired,
//!   registered under the signing key there is, and not connected. A sample
//!   ([`Core::phone_push_sample`]) is asked for by a phone that is connected, and is the one
//!   exception to the last.
//! - **What is new to a phone is held back while somebody uses this Mac** and sees it here
//!   ([`Core::phone_push_held`]): a Swarmed has a window, the user has not turned that off
//!   (`remote_push_always`), and `at_mac.rs` says that somebody is there. Asking that starts a program,
//!   so it comes last, and only once a look finds a push due that would tell something new. Then all is
//!   read anew and looked at again with the answer, which counts for every phone. The phones and the
//!   store may have changed meanwhile.
//! - **An answer counts for some seconds,** and a look within them takes it from the start, so that it
//!   reads all once. By it something is held back, and nothing counts as seen here: whoever was there
//!   may have locked the Mac since.
//! - **While something is held back, what is over is still told,** by a push that has only what the phone
//!   knows already. So it makes no sound, and what is held back stays new to the phone.
//! - **The last push and a sample are never held back.** The one shows nothing, and the user is waiting
//!   for the other.
//! - **One push at a time is handed out,** for one phone. Whoever sends asks again until there is
//!   none, and need not wait for one phone's answer before the next phone's push.
//! - **A phone that was revoked comes first,** with the last push to it (`last.rs`). It is among no
//!   phones that are told what waits, so neither kind waits for the other.
//! - **What a phone was told is stored once the push service has taken it,** and not before, so that
//!   what never went out is told later.
//! - **Two locks are never held at once:** how it stands with the phones, and the store. Neither is
//!   while the Mac is asked.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use swarmed_protocol::{Push, PushTried, Waiting, WaitingKind, Waits};

use super::due::{Differs, Phone};
use super::kept::{Leads, Registered};
use super::last::Lasts;
use super::message::{About, Content, PhonePushMessage, Recipient, made, number_for};
use super::signing::SigningKey;
use super::tries::Came;
use super::waiting::{NowWaiting, Told};
use super::{PhonePushAnswer, PhonePushNext, PhonePushTime};
use crate::error::{Error, Result};
use crate::pairing::hex;
use crate::{Core, KEY_BYTES, PhoneHostKey, lock};

/// How it stands with the pushes for each phone.
#[derive(Debug, Default)]
pub(crate) struct Phones {
    /// Of those that are paired, by their ids.
    paired: Mutex<HashMap<i64, Phone>>,
    /// Of those that were revoked.
    pub(super) last: Lasts,
}

/// Whom this Swarmed sends pushes for: the host that phones know, and the key it signs with.
pub(super) struct Sender {
    /// The hash of the host key, under which the phones are paired.
    pub(super) host: String,
    pub(super) signer: SigningKey,
}

/// Whether what is new to a phone is held back, as somebody uses this Mac and sees it here.
#[derive(Debug, Clone, Copy)]
enum Held {
    /// That was not asked yet.
    NotAsked,
    /// It is, and that is asked again then. Somebody is there for sure only if that was `said_now`, and
    /// not for a look before.
    Until { again: Instant, said_now: bool },
    /// Nobody is there, or nothing is shown here, or the user wants it on the phone all the same.
    Not,
}

/// By what the phones are looked at.
struct By<'a> {
    waits: &'a NowWaiting,
    held: Held,
    now: PhonePushTime,
}

/// What a look at the phones found.
#[derive(Default)]
struct Look<'a> {
    /// The phone that is told now, and what.
    due: Option<(&'a Registered, Vec<Waiting>)>,
    /// Whether a phone would be told now if it were known that nobody is at the Mac.
    asks: bool,
    ask_again: Option<Instant>,
}

impl<'a> Look<'a> {
    /// Looks at `phone`, which is told now if it is due and no other is.
    fn at(&mut self, phone: &'a Registered, state: &mut Phone, by: &By<'_>) {
        let now = by.now.ticks;
        if let Some(until) = phone.connected_until {
            state.rest();
            return self.ask_again(moment(until, by.now));
        }
        state.still_waits(&by.waits.all);
        let waits = seen_marked(by.waits.without(&phone.off), state);
        let differs = Differs::between(&waits, &phone.told);
        let Some(at) = state.due(&differs, now) else {
            return;
        };
        match by.held {
            _ if at > now => self.ask_again(at),
            Held::NotAsked if !differs.new.is_empty() => self.asks = true,
            Held::Until { again, said_now } if !differs.new.is_empty() => {
                state.held_back(now, said_now);
                self.ask_again(again);
                self.tell_over(phone, state, waits, now);
            }
            _ => self.tell(phone, state, waits, now),
        }
    }

    /// Tells `phone` alone what is over of what it was told, once that is due: of what `waits`, only
    /// what it knows.
    fn tell_over(
        &mut self,
        phone: &'a Registered,
        state: &mut Phone,
        mut waits: Vec<Waiting>,
        now: Instant,
    ) {
        let Some(at) = state.over_due() else {
            return;
        };
        if at > now {
            return self.ask_again(at);
        }
        waits.retain(|one| phone.told.contains(&Told::of(one)));
        self.tell(phone, state, waits, now);
    }

    /// Tells `phone` that this `waits` and nothing else, or at the next look if another is told now.
    fn tell(
        &mut self,
        phone: &'a Registered,
        state: &mut Phone,
        waits: Vec<Waiting>,
        now: Instant,
    ) {
        // Also for the one that is told now: whoever sends it asks until there is none.
        self.ask_again(now);
        if self.due.is_none() {
            state.handed_out(now);
            self.due = Some((phone, waits));
        }
    }

    /// Asks again at `at`, unless that is due earlier anyway.
    fn ask_again(&mut self, at: Instant) {
        self.ask_again = sooner(self.ask_again, Some(at));
    }
}

/// Whether a phone is to be woken by `waits`: something in it that it was not `told`, and that its
/// user has not seen, needs them or failed. What is finished can wait until the phone wakes by
/// itself.
fn wakes(waits: &[Waiting], phone: &Registered) -> bool {
    waits.iter().any(|one| {
        let pressing = matches!(one.kind, WaitingKind::NeedsYou | WaitingKind::Failed);
        pressing && !one.quiet && !phone.told.contains(&Told::of(one))
    })
}

/// The sooner of two moments, either of which may not come.
pub(super) fn sooner(one: Option<Instant>, other: Option<Instant>) -> Option<Instant> {
    [one, other].into_iter().flatten().min()
}

/// The moment that is `at`, in seconds since 1970, as seen from `now`.
fn moment(at: i64, now: PhonePushTime) -> Instant {
    let ahead = u64::try_from(at - now.seconds()).unwrap_or_default();
    // Nothing is asked for further ahead than that, and a time that is damaged could be.
    now.ticks + Duration::from_secs(ahead.min(60 * 60))
}

impl Phones {
    /// Nothing is to be told to anybody for now.
    fn rest(&self) {
        lock(&self.paired).values_mut().for_each(Phone::rest);
    }

    /// Which phone is told what waits now, if one is due, and when to ask again.
    fn look<'a>(&self, phones: &'a [Registered], by: &By<'_>) -> Look<'a> {
        let mut states = lock(&self.paired);
        states.retain(|id, _| phones.iter().any(|phone| phone.id == *id));
        let mut look = Look::default();
        for phone in phones {
            look.at(phone, states.entry(phone.id).or_default(), by);
        }
        if let Some(wakes_at) = by.waits.wakes_at {
            look.ask_again(moment(wakes_at, by.now));
        }
        look
    }

    /// With what holds the state of phone `id`.
    fn with<T>(&self, id: i64, what: impl FnOnce(&mut Phone) -> T) -> T {
        what(lock(&self.paired).entry(id).or_default())
    }
}

/// `waits` with those marked that the phone's user has seen, in the app or at the Mac.
fn seen_marked(mut waits: Vec<Waiting>, state: &Phone) -> Vec<Waiting> {
    for one in &mut waits {
        one.quiet = state.saw(Told::of(one));
    }
    waits
}

impl Core {
    /// The next push to send, if a phone is to be told `now` what waits, or that it was revoked, and
    /// when to ask again though nothing changes. For `swarmed-serve` alone, which sends it at once and
    /// says what came of it ([`Core::phone_push_came`]), and asks again until there is none, and once
    /// more after each answer.
    ///
    /// To be asked too whenever what waits could have changed ([`changes_inbox`](crate::changes_inbox)),
    /// the list of devices did ([`DEVICES_CHANGED`](crate::DEVICES_CHANGED)), and every few seconds,
    /// since another Swarmed, or the user by hand, changes the settings or revokes a phone without an
    /// event here. While nothing can be sent it reads no more than the settings, the phones and those
    /// that were revoked, and writes nothing.
    ///
    /// An error is for a key or a store that cannot be read, and then nothing is sent.
    ///
    /// Blocks on files and the store, and for two seconds at most on a program of macOS's: call it off
    /// an async runtime's threads.
    pub fn phone_push_next(&self, now: PhonePushTime) -> Result<PhonePushNext> {
        let last = if self.phone_pushes_are_ours() {
            self.phone_push_last(now)?
        } else {
            PhonePushNext::default()
        };
        if last.message.is_some() {
            return Ok(last);
        }
        let next = self.phone_push_waits(now)?;
        Ok(PhonePushNext {
            message: next.message,
            ask_again: sooner(last.ask_again, next.ask_again),
        })
    }

    /// The next push that tells a paired phone what waits.
    fn phone_push_waits(&self, now: PhonePushTime) -> Result<PhonePushNext> {
        let known = self.phone_push_still_held(now.ticks);
        if let Some(next) = self.phone_push_looked(known, now)? {
            return Ok(next);
        }
        let held = self.phone_push_held(now.ticks);
        let next = self.phone_push_looked(held, now)?;
        Ok(next.unwrap_or_default())
    }

    /// Whether what is new to the phones is held back by what was said at a look before, if that still
    /// counts `now`. Starts nothing.
    fn phone_push_still_held(&self, now: Instant) -> Held {
        let again = self.at_mac.known_until(now);
        let again = again.filter(|_| self.phone_push_may_be_held());
        again.map_or(Held::NotAsked, |again| Held::Until {
            again,
            said_now: false,
        })
    }

    /// Whether what is new to the phones is held back `now`. The program that says whether somebody is
    /// at the Mac is started only if nothing else says that already.
    fn phone_push_held(&self, now: Instant) -> Held {
        if !self.phone_push_may_be_held() {
            return Held::Not;
        }
        self.at_mac
            .asked(now)
            .map_or(Held::Not, |again| Held::Until {
                again,
                said_now: true,
            })
    }

    /// Whether what is new to the phones is held back while somebody is at the Mac: it is shown here,
    /// and the user does not want it on the phone all the same.
    fn phone_push_may_be_held(&self) -> bool {
        let settings = self.settings();
        settings.is_ok_and(|settings| !settings.remote_push_always) && self.window_open()
    }

    /// The next push that tells a paired phone what waits, or none if it has to be asked first whether
    /// what is new is `held` back.
    fn phone_push_looked(&self, held: Held, now: PhonePushTime) -> Result<Option<PhonePushNext>> {
        let Some(from) = self.phone_push_sender()? else {
            self.phone_push.rest();
            return Ok(Some(PhonePushNext::default()));
        };
        let phones = self
            .store()
            .push_phones(&from.host, &from.signer.mark(), now.seconds())?;
        let waits = if phones.iter().any(|phone| phone.connected_until.is_none()) {
            self.waiting_for_phones(now.seconds())?
        } else {
            NowWaiting::default()
        };
        let waits = &waits;
        let look = self.phone_push.look(&phones, &By { waits, held, now });
        let message = match look.due {
            Some((phone, waits)) => self.waits_message(&from.signer, phone, waits, now)?,
            None if look.asks => return Ok(None),
            None => None,
        };
        Ok(Some(PhonePushNext {
            message,
            ask_again: look.ask_again,
        }))
    }

    /// Whom pushes are sent for, or none while none may be sent from here.
    pub(super) fn phone_push_sender(&self) -> Result<Option<Sender>> {
        if !self.phone_pushes_from_here() {
            return Ok(None);
        }
        let Some(host) = self.phone_host_key()? else {
            return Ok(None);
        };
        let signer = SigningKey::read(&self.paths.phone_push_key())?;
        Ok(signer.map(|signer| Sender {
            host: host.hashed(),
            signer,
        }))
    }

    /// The push that tells `phone` what `waits`, or none if the phone is gone meanwhile, or cannot be
    /// told by what its row holds.
    fn waits_message(
        &self,
        signer: &SigningKey,
        phone: &Registered,
        waits: Vec<Waiting>,
        now: PhonePushTime,
    ) -> Result<Option<PhonePushMessage>> {
        let made = self.waits_made(signer, phone, waits, now);
        if !matches!(made, Ok(Some(_))) {
            self.phone_push.with(phone.id, Phone::taken_back);
        }
        made
    }

    fn waits_made(
        &self,
        signer: &SigningKey,
        phone: &Registered,
        waits: Vec<Waiting>,
        now: PhonePushTime,
    ) -> Result<Option<PhonePushMessage>> {
        let Some(to) = self.phone_push_recipient(phone)? else {
            return Ok(None);
        };
        let number = self
            .store()
            .push_number(phone.id, &phone.address, now.millis)?;
        let Some(number) = number else {
            return Ok(None);
        };
        let (urgent, told) = (wakes(&waits, phone), waits.iter().map(Told::of).collect());
        let push = Push::Waits(Waits {
            number,
            waits,
            more: 0,
        });
        let content = Content {
            body: &push.written(number_for(&phone.speaks)),
            urgent,
            about: About::Waits(told),
        };
        made(phone.id, to, content, signer, now.seconds()).map(Some)
    }

    /// Whom a push to `phone` is for, or none if what its row holds cannot be used. Then it is taken
    /// out, and the phone registers again once it is opened.
    fn phone_push_recipient(&self, phone: &Registered) -> Result<Option<Recipient>> {
        let to = Recipient::of(&phone.address, &phone.key, &phone.secret)?;
        if to.is_none() {
            self.phone_push_lost(phone.id, &phone.address)?;
        }
        Ok(to)
    }

    /// Forgets `address` of phone `id`, and has front ends say that its notices stopped.
    fn phone_push_lost(&self, id: i64, address: &str) -> Result<()> {
        let news = self.store().push_lost(id, address)?;
        if news {
            self.paired_devices_changed();
        }
        Ok(())
    }

    /// A sample for the phone with this key, paired under the host key `under`, which its user asked
    /// for: to be sent at once, also while the phone is connected, with what came of it said to
    /// [`Core::phone_push_came`], whose answer is the phone's.
    ///
    /// Refused with [`Error::PhonePushOff`] while no push may be sent from here, with
    /// [`Error::PhonePushNotRegistered`] for a phone that has no address that works, and with
    /// [`Error::PhonePushTooSoon`] while one is under way or went out less than ten seconds ago.
    pub fn phone_push_sample(
        &self,
        under: &PhoneHostKey,
        key: &[u8; KEY_BYTES],
        now: PhonePushTime,
    ) -> Result<PhonePushMessage> {
        if !self.phone_pushes_from_here() {
            return Err(Error::PhonePushOff);
        }
        let signer = SigningKey::read(&self.paths.phone_push_key())?;
        let signer = signer.ok_or(Error::PhonePushNotRegistered)?;
        let phone = self.phone_push_registered(under, key, &signer, now)?;
        let phone = phone.ok_or(Error::PhonePushNotRegistered)?;
        let to = self.phone_push_recipient(&phone)?;
        let to = to.ok_or(Error::PhonePushNotRegistered)?;
        if !self
            .phone_push
            .with(phone.id, |state| state.sample(now.ticks))
        {
            return Err(Error::PhonePushTooSoon);
        }
        let content = Content {
            body: &Push::Sample.written(number_for(&phone.speaks)),
            urgent: true,
            about: About::Sample,
        };
        made(phone.id, to, content, &signer, now.seconds())
    }

    /// The phone with this key, if it is registered for pushes signed with `signer`.
    fn phone_push_registered(
        &self,
        under: &PhoneHostKey,
        key: &[u8; KEY_BYTES],
        signer: &SigningKey,
        now: PhonePushTime,
    ) -> Result<Option<Registered>> {
        let (host, store) = (under.hashed(), self.store());
        let Some(id) = store.push_phone(&hex(key), &host)? else {
            return Ok(None);
        };
        let mut phones = store
            .push_phones(&host, &signer.mark(), now.seconds())?
            .into_iter();
        Ok(phones.find(|phone| phone.id == id))
    }

    /// Hears what came of `message`: the push service's `answer`, `now`. What the phone was told is
    /// kept if it was taken, and an address that is of no use any more is forgotten, which publishes
    /// [`DEVICES_CHANGED`](crate::DEVICES_CHANGED).
    ///
    /// Says what a phone is answered that asked for a sample.
    pub fn phone_push_came(
        &self,
        message: PhonePushMessage,
        answer: PhonePushAnswer,
        now: PhonePushTime,
    ) -> Result<PushTried> {
        let (id, address, about) = message.sent();
        let came = |told: Option<&[Told]>| {
            let came = |state: &mut Phone| state.came(told, answer, now.ticks);
            self.phone_push.with(id, came)
        };
        let came = match &about {
            About::Waits(told) => came(Some(told)),
            About::Sample => came(None),
            About::NotPaired => self.phone_push_last_came(id, answer, now)?,
        };
        let address = address.as_str();
        match (came, about) {
            (Came::Taken, About::Waits(told)) => self.phone_push_told(id, address, &told)?,
            (Came::Gone, About::Waits(_) | About::Sample) => self.phone_push_lost(id, address)?,
            _ => {}
        }
        Ok(match came {
            Came::Taken => PushTried::Sent,
            Came::Gone => PushTried::Gone,
            Came::Not => PushTried::NotReached,
        })
    }

    /// Keeps what phone `id` was `told` at `address`. If it has another one by now, that says nothing of
    /// what it knows there.
    fn phone_push_told(&self, id: i64, address: &str, told: &[Told]) -> Result<()> {
        let there = self.store().push_told(id, address, told)?;
        if !there {
            self.phone_push.with(id, Phone::moved);
        }
        Ok(())
    }

    /// Hears that the phone with this key, paired under the host key `under`, is put away `now` by
    /// its user, who has looked at the app: what waits at this moment they have seen. The phone is
    /// told of it without a sound for as long as it waits. For the endpoint alone, and never for a
    /// connection that ended in any other way: then what waits and was not told is new.
    ///
    /// In memory only: after a restart it counts as new.
    pub fn phone_push_seen(
        &self,
        under: &PhoneHostKey,
        key: &[u8; KEY_BYTES],
        now: PhonePushTime,
    ) -> Result<()> {
        if !self.phone_pushes_from_here() {
            return Ok(());
        }
        let phone = self.store().push_phone(&hex(key), &under.hashed())?;
        let Some(phone) = phone else {
            return Ok(());
        };
        let waits = self.waiting_for_phones(now.seconds())?;
        self.phone_push
            .with(phone, |state| state.has_seen(waits.all));
        Ok(())
    }

    /// Hears where the registration `leads` that phone `id` sent.
    pub(super) fn phone_push_leads(&self, id: i64, leads: Leads) {
        self.phone_push.with(id, |state| match leads {
            Leads::WhereItDid => {}
            Leads::Elsewhere => state.moved(),
            Leads::Somewhere => state.starts_over(),
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;
    use std::process::Command;
    use std::sync::Arc;

    use ring::agreement::{ECDH_P256, EphemeralPrivateKey};
    use ring::rand::SystemRandom;
    use rusqlite::trace::{TraceEvent, TraceEventCodes};
    use swarmed_protocol::{PushAddress, PushKey, PushRegistration, PushSecret};

    use super::*;
    use crate::SessionOptions;
    use crate::agent::FakeBackend;
    use crate::own_config::tests::paths_in;
    use crate::store::NewTask;

    const PHONE: [u8; KEY_BYTES] = [1; KEY_BYTES];

    /// Says to all that it is asked that somebody is at the Mac.
    const SOMEBODY: &str = "#!/bin/sh\n\
        echo '\"HIDIdleTime\" = 0'\n\
        echo '\"IOConsoleLocked\" = No'\n";

    /// Has `core` ask a program in `dir` that says so. Written by a child process: one this process held
    /// open would be "Text file busy" to a test starting it on Linux.
    fn somebody_is_at_the_mac(core: &mut Core, dir: &Path) {
        let (source, program) = (dir.join("source"), dir.join("ioreg"));
        std::fs::write(&source, SOMEBODY).expect("written");
        let mut install = Command::new("install");
        let installed = install.args(["-m", "755"]).args([&source, &program]);
        assert!(installed.status().expect("installs").success());
        core.set_ioreg_program(program, Duration::from_secs(60));
    }

    /// Turns notices on and registers [`PHONE`].
    fn registers_a_phone(core: &Core) {
        let mut settings = core.settings().expect("reads");
        settings.remote_access = true;
        settings.remote_phone = true;
        settings.remote_push = true;
        core.set_settings(&settings).expect("saves");
        core.phone_app_add("Phone", &PHONE).expect("pairs");
        let under = core.phone_host_key_or_new().expect("has one");
        let standing = core.phone_push_standing(&under, &PHONE).expect("tells");
        let random = SystemRandom::new();
        let key = EphemeralPrivateKey::generate(&ECDH_P256, &random).expect("makes one");
        let key = key.compute_public_key().expect("has one");
        let registration = PushRegistration {
            address: PushAddress::new("https://fcm.googleapis.com/wp/phone:APA91b"),
            signer: standing.key.expect("is on"),
            key: PushKey::new(key.as_ref().try_into().expect("is a point")),
            secret: PushSecret::new([2; 16]),
            off: BTreeSet::new(),
        };
        core.phone_push_register(&under, &PHONE, &registration)
            .expect("registers");
    }

    /// Makes a session that needs the user.
    fn a_session_waits(core: &Core, dir: &Path) {
        let project = core.store().project_insert("demo", dir).expect("adds");
        let task = NewTask {
            project_id: project.id,
            name: "one",
            branch: "one",
            base_ref: "main",
            worktree_path: dir,
            slot: 1,
            environment: None,
            branch_made: true,
            issue: None,
            tracker_issue: None,
            fetched_head: None,
            account: None,
            group_task: None,
        };
        core.store().task_insert(&task).expect("adds");
        core.session_new("demo", "one", &SessionOptions::default())
            .expect("creates");
        let sql = "UPDATE sessions SET status = 'waiting', status_changed_at = 100";
        core.store().conn.execute(sql, []).expect("writes");
    }

    /// The statement that begins with this.
    fn begun(event: &TraceEvent<'_>) -> Option<String> {
        match event {
            TraceEvent::Stmt(_, sql) => Some((*sql).to_owned()),
            _ => None,
        }
    }

    /// What `core` asks its store for from now on, each time that it does.
    fn reads(core: &Core) -> Arc<Mutex<Vec<String>>> {
        let reads = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&reads);
        let hears = move |event: TraceEvent<'_>| lock(&kept).extend(begun(&event));
        let begins = TraceEventCodes::SQLITE_TRACE_STMT;
        let traced = core.store().conn.trace_v2(begins, Some(hears));
        traced.expect("is told");
        reads
    }

    /// Something can be held back all day, with a look every five seconds.
    #[test]
    fn while_an_answer_counts_a_look_reads_the_store_once() {
        let dir = tempfile::tempdir().expect("temp dir");
        let paths = paths_in(dir.path());
        let mut core = Core::with_backend(paths, Arc::new(FakeBackend::default())).expect("opens");
        somebody_is_at_the_mac(&mut core, dir.path());
        core.arrive().expect("arrives");
        registers_a_phone(&core);
        a_session_waits(&core, dir.path());

        let reads = reads(&core);
        let start = PhonePushTime::now();
        let looks = |second| {
            let now = start.after(Duration::from_secs(second));
            let looked = core.phone_push_next(now).expect("looks");
            assert!(looked.message.is_none(), "it is held back at {second}");
            let mut read = std::mem::take(&mut *lock(&reads));
            read.sort_unstable();
            read
        };
        let once = looks(0);
        assert!(once.iter().any(|sql| sql.contains("sessions")));
        // The Mac has to be asked, and all may be another by the time it has answered.
        assert!(looks(5).len() > once.len());
        for second in [6, 11, 19] {
            assert_eq!(looks(second), once, "at {second}");
        }
        assert!(looks(20).len() > once.len());
    }
}
