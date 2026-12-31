//! How notices stand on this host for a phone whose app is closed or locked, judged as a real host
//! does (`crates/core/src/phone_push.rs`), whose words these are too.
//!
//! - **It sends nothing to anybody.** What comes of a sample is made up: a phone that hears that
//!   Google took it gets none all the same.
//! - **What a phone registers is a secret** (`push.rs` of `swarmed-protocol`). Only its address is kept, in
//!   memory, to tell whether another one comes, or a dead one comes back. Its key is looked at once,
//!   and its secret never.
//! - **Its own key is a real one,** as the phone's push service is given it. Nothing is ever signed
//!   with it, so its private half is gone as soon as it is made.
//! - **It finds out that an address is dead as the phone next asks.** A real host does so by a push,
//!   and this one sends none.

use std::collections::HashMap;
use std::mem;
use std::time::{Duration, Instant};

use ring::agreement::{ECDH_P256, EphemeralPrivateKey, UnparsedPublicKey, agree_ephemeral};
use ring::rand::SystemRandom;
use swarmed_protocol::{PushAddress, PushKey, PushRegistration, PushStanding, PushTried};

use crate::Key;
use crate::reply::Reply;

/// How much time there is between two samples for a phone.
pub(crate) const SAMPLE_EVERY: Duration = Duration::from_secs(10);

/// What every address of Google's push service begins with, and the longest that is taken, in bytes.
const SERVICE: &str = "https://fcm.googleapis.com/";
pub(crate) const LONGEST_ADDRESS: usize = 2048;

pub(crate) const OFF: &str = "notices on a locked phone are off";
pub(crate) const NO_ADDRESS: &str =
    "this phone cannot get notices: it is not an address of Google's push service";
pub(crate) const NO_KEY: &str = "this phone cannot get notices: its key is not one";
pub(crate) const ANOTHER_KEY: &str = "this phone's notices would go to an address that is for \
                                      another key than this Swarmed signs them with now";
pub(crate) const NOT_REGISTERED: &str = "this phone is not registered for notices";
pub(crate) const TOO_SOON: &str = "the sample before this one was only a moment ago";
pub(crate) const COULD_NOT: &str =
    "Swarmed could not do this. Look at the Mac, or try again in a moment.";

/// How notices stand, for as long as this runs. They are on as it starts.
#[derive(Default)]
pub(crate) struct Pushes {
    are_off: bool,
    /// The public half of the key, made as a phone first asks how they stand.
    signer: Option<PushKey>,
    phones: HashMap<Key, Phone>,
    /// Whether the next sample does not get to Google.
    misses_one: bool,
}

/// What this host knows of an address that a phone registers. A real host tells nobody.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Address {
    /// It is the one that the phone has, or its first.
    AsBefore,
    /// The phone had another one before.
    Another,
    /// It was dead before, so no notice would come there.
    WasDead,
}

#[derive(Default)]
struct Phone {
    /// Where it gets its pushes, as long as that works.
    address: Option<PushAddress>,
    /// Whether that address is dead by now, and the phone has not heard so.
    has_lost_it: bool,
    /// Those that no push reaches any more.
    dead: Vec<PushAddress>,
    tried: Option<Instant>,
}

impl Phone {
    /// What there is to say of `address` as the one that it gives now.
    fn knows(&self, address: &PushAddress) -> Address {
        let mut before = self.address.iter().chain(&self.dead);
        if self.dead.contains(address) {
            Address::WasDead
        } else if before.any(|before| before != address) {
            Address::Another
        } else {
            Address::AsBefore
        }
    }

    /// Has its address dead from now on. False if it has none.
    fn loses_it(&mut self) -> bool {
        let lost = self.address.take();
        let had_one = lost.is_some();
        self.dead.extend(lost);
        had_one
    }
}

impl Pushes {
    /// Does what `word` says, if it is one for notices, and gives what there is to say of it.
    pub(crate) fn hears(&mut self, word: &str) -> Option<&'static str> {
        match word {
            "off" => {
                self.are_off = true;
                Some("Notices are off from now on. A phone hears so as it next asks.")
            }
            "on" => {
                self.are_off = false;
                Some("Notices are on from now on. A phone hears so as it next asks.")
            }
            "rekey" => Some(self.has_another_key()),
            "gone" => Some(self.loses_the_addresses()),
            "nosample" => {
                self.misses_one = true;
                Some("The next sample does not get to Google.")
            }
            _ => None,
        }
    }

    /// As where a host's user had the file of its key deleted.
    fn has_another_key(&mut self) -> &'static str {
        self.signer = None;
        for phone in self.phones.values_mut() {
            phone.loses_it();
            phone.has_lost_it = false;
        }
        "Notices are signed with another key from now on, so every phone needs another address."
    }

    fn loses_the_addresses(&mut self) -> &'static str {
        let mut any = false;
        for phone in self
            .phones
            .values_mut()
            .filter(|phone| phone.address.is_some())
        {
            phone.has_lost_it = phone.loses_it();
            any = true;
        }
        if any {
            "Google does not know the address of any phone any more. A phone hears so as it next asks."
        } else {
            "No phone is registered for notices."
        }
    }

    /// How they stand for `phone`.
    pub(crate) fn standing(&mut self, phone: &Key) -> Result<PushStanding, Reply> {
        let on = !self.are_off;
        let key = on.then(|| self.signer()).transpose()?;
        let phone = self.phones.get_mut(phone);
        let registered = phone.is_some_and(|phone| {
            phone.has_lost_it = false;
            phone.address.is_some()
        });
        Ok(PushStanding {
            on,
            key,
            registered,
        })
    }

    fn signer(&mut self) -> Result<PushKey, Reply> {
        if self.signer.is_none() {
            self.signer = made();
        }
        let fault = || Reply::refused(500, COULD_NOT, None);
        self.signer.clone().ok_or_else(fault)
    }

    /// Has `phone` get its pushes there, and gives what is known of that address. A real host cannot
    /// tell a dead one, and takes it too.
    pub(crate) fn registers(&mut self, phone: Key, to: PushRegistration) -> Result<Address, Reply> {
        if self.are_off {
            return Err(conflict(OFF));
        }
        if !is_googles(to.address.as_str()) {
            return Err(Reply::refused(400, NO_ADDRESS, None));
        }
        if !is_a_point(&to.key) {
            return Err(Reply::refused(400, NO_KEY, None));
        }
        if self.signer.as_ref() != Some(&to.signer) {
            return Err(conflict(ANOTHER_KEY));
        }
        let phone = self.phones.entry(phone).or_default();
        let known = phone.knows(&to.address);
        phone.address = Some(to.address);
        phone.has_lost_it = false;
        Ok(known)
    }

    /// Forgets where `phone` gets its pushes, as its user turned them off there.
    pub(crate) fn ends(&mut self, phone: &Key) {
        if let Some(phone) = self.phones.get_mut(phone) {
            phone.address = None;
            phone.has_lost_it = false;
        }
    }

    /// What came of a sample that `phone` asks for at `now`.
    pub(crate) fn sample(&mut self, phone: &Key, now: Instant) -> Result<PushTried, Reply> {
        if self.are_off {
            return Err(conflict(OFF));
        }
        let phone = self.phones.get_mut(phone);
        let phone = phone.filter(|phone| phone.address.is_some() || phone.has_lost_it);
        let phone = phone.ok_or_else(|| conflict(NOT_REGISTERED))?;
        let is_too_soon = |tried| now.duration_since(tried) < SAMPLE_EVERY;
        if phone.tried.is_some_and(is_too_soon) {
            return Err(Reply::refused(429, TOO_SOON, None));
        }
        phone.tried = Some(now);
        if mem::take(&mut self.misses_one) {
            return Ok(PushTried::NotReached);
        }
        if mem::take(&mut phone.has_lost_it) {
            return Ok(PushTried::Gone);
        }
        Ok(PushTried::Sent)
    }

    /// Forgets all of `phone`, which is not paired any more.
    pub(crate) fn forgets(&mut self, phone: &Key) {
        self.phones.remove(phone);
    }

    pub(crate) fn forgets_all(&mut self) {
        self.phones.clear();
    }
}

/// `409`: notices stand otherwise than the phone takes them to.
fn conflict(said: &str) -> Reply {
    Reply::refused(409, said, None)
}

/// The public half of a new key, or none if the system gives no random bytes.
fn made() -> Option<PushKey> {
    let own = EphemeralPrivateKey::generate(&ECDH_P256, &SystemRandom::new()).ok()?;
    let public = own.compute_public_key().ok()?;
    public.as_ref().try_into().ok().map(PushKey::new)
}

/// Whether `address` leads to Google. A real host, which goes there, looks closer.
fn is_googles(address: &str) -> bool {
    address.len() <= LONGEST_ADDRESS && address.starts_with(SERVICE)
}

/// Whether `key` is a point on the curve, so that a push could be encrypted for it.
fn is_a_point(key: &PushKey) -> bool {
    let theirs = UnparsedPublicKey::new(&ECDH_P256, key.bytes());
    EphemeralPrivateKey::generate(&ECDH_P256, &SystemRandom::new())
        .is_ok_and(|own| agree_ephemeral(own, &theirs, |_| ()).is_ok())
}

/// What a phone registers with for the key `signer`, at an address of its own that ends in `at`.
#[cfg(test)]
pub(crate) fn registration(signer: &PushKey, at: &str) -> PushRegistration {
    PushRegistration {
        address: PushAddress::new(format!("{SERVICE}wp/{at}")),
        signer: signer.clone(),
        key: made().expect("a key"),
        secret: swarmed_protocol::PushSecret::new([9; 16]),
        off: [].into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE: Key = [1; 32];
    const ANOTHER: Key = [2; 32];

    /// Those of a host at which `PHONE` is registered, and its key.
    fn registered() -> (Pushes, PushKey) {
        let mut pushes = Pushes::default();
        let signer = signer_of(&mut pushes);
        assert_eq!(
            registers(&mut pushes, registration(&signer, "a")),
            Ok(Address::AsBefore)
        );
        (pushes, signer)
    }

    fn stand(pushes: &mut Pushes) -> PushStanding {
        pushes.standing(&PHONE).ok().expect("how they stand")
    }

    fn signer_of(pushes: &mut Pushes) -> PushKey {
        stand(pushes).key.expect("a key while they are on")
    }

    fn registers(pushes: &mut Pushes, to: PushRegistration) -> Result<Address, (u16, String)> {
        pushes.registers(PHONE, to).map_err(|reply| told(&reply))
    }

    fn sample(pushes: &mut Pushes, now: Instant) -> Result<PushTried, (u16, String)> {
        pushes.sample(&PHONE, now).map_err(|reply| told(&reply))
    }

    fn told(reply: &Reply) -> (u16, String) {
        let error = reply.said()["error"].as_str().map(str::to_owned);
        (reply.status(), error.expect("why"))
    }

    fn refused<T>(status: u16, said: &str) -> Result<T, (u16, String)> {
        Err((status, said.to_owned()))
    }

    #[test]
    fn its_key_is_one_on_the_curve_and_another_in_each_run() {
        let [one, two] = [(); 2].map(|()| signer_of(&mut Pushes::default()));
        assert!(is_a_point(&one) && is_a_point(&two));
        assert_ne!(one, two);
        let (mut pushes, signer) = registered();
        assert_eq!(signer_of(&mut pushes), signer, "it stays for the whole run");
    }

    #[test]
    fn while_they_are_off_no_key_is_told_and_nothing_is_taken_but_an_end() {
        let (mut pushes, signer) = registered();
        assert!(pushes.hears("off").is_some());
        let off = PushStanding {
            on: false,
            key: None,
            registered: true,
        };
        assert_eq!(stand(&mut pushes), off);
        let again = registers(&mut pushes, registration(&signer, "a"));
        assert_eq!(again, refused(409, OFF));
        assert_eq!(sample(&mut pushes, Instant::now()), refused(409, OFF));

        pushes.hears("on");
        let standing = stand(&mut pushes);
        assert!(standing.on && standing.registered);
        assert_eq!(standing.key, Some(signer));
        pushes.hears("off");
        pushes.ends(&PHONE);
        assert!(!stand(&mut pushes).registered);
    }

    #[test]
    fn with_another_key_no_address_from_before_counts() {
        let (mut pushes, before) = registered();
        assert!(pushes.hears("rekey").is_some());
        let old = registers(&mut pushes, registration(&before, "b"));
        assert_eq!(old, refused(409, ANOTHER_KEY), "before it is asked for");
        let standing = stand(&mut pushes);
        assert!(standing.on && !standing.registered);
        let now = standing.key.expect("a key");
        assert_ne!(now, before);
        let old = registers(&mut pushes, registration(&before, "b"));
        assert_eq!(old, refused(409, ANOTHER_KEY));
        let same_address = registers(&mut pushes, registration(&now, "a"));
        assert_eq!(
            same_address,
            Ok(Address::WasDead),
            "it was for the key before"
        );
        let another = registers(&mut pushes, registration(&now, "b"));
        assert_eq!(another, Ok(Address::Another));
    }

    /// As Google gives the phone another while its app is closed or locked (#876).
    #[test]
    fn an_address_that_is_another_than_before_is_told_from_the_same_one() {
        let (mut pushes, signer) = registered();
        for (at, what) in [
            ("a", Address::AsBefore),
            ("b", Address::Another),
            ("b", Address::AsBefore),
            ("a", Address::Another),
        ] {
            let again = registers(&mut pushes, registration(&signer, at));
            assert_eq!(again, Ok(what), "{at}");
        }
        // Whatever is new by then is so to one phone alone.
        let theirs = pushes.registers(ANOTHER, registration(&signer, "b"));
        assert_eq!(theirs.ok(), Some(Address::AsBefore));
    }

    #[test]
    fn that_an_address_is_gone_is_heard_by_a_sample_or_by_asking_how_they_stand() {
        let (mut pushes, signer) = registered();
        let start = Instant::now();
        pushes.hears("gone");
        assert_eq!(sample(&mut pushes, start), Ok(PushTried::Gone));
        let next = start + SAMPLE_EVERY;
        assert_eq!(sample(&mut pushes, next), refused(409, NOT_REGISTERED));
        assert!(!stand(&mut pushes).registered);

        assert_eq!(
            registers(&mut pushes, registration(&signer, "b")),
            Ok(Address::Another)
        );
        assert!(stand(&mut pushes).registered);
        pushes.hears("gone");
        assert!(!stand(&mut pushes).registered);
        assert_eq!(sample(&mut pushes, next), refused(409, NOT_REGISTERED));
        for dead in ["a", "b"] {
            assert_eq!(
                registers(&mut pushes, registration(&signer, dead)),
                Ok(Address::WasDead)
            );
        }
    }

    #[test]
    fn one_sample_does_not_get_to_google_and_they_are_ten_seconds_apart() {
        let (mut pushes, _) = registered();
        let start = Instant::now();
        pushes.hears("nosample");
        assert_eq!(sample(&mut pushes, start), Ok(PushTried::NotReached));
        let soon = start + SAMPLE_EVERY.saturating_sub(Duration::from_millis(1));
        assert_eq!(sample(&mut pushes, soon), refused(429, TOO_SOON));
        assert_eq!(
            sample(&mut pushes, start + SAMPLE_EVERY),
            Ok(PushTried::Sent)
        );
    }

    #[test]
    fn what_could_get_no_push_is_never_taken() {
        let (mut pushes, signer) = registered();
        let longest = "a".repeat(LONGEST_ADDRESS);
        for address in [
            "https://example.com/wp/a",
            "http://fcm.googleapis.com/wp/a",
            &longest,
        ] {
            let to = PushRegistration {
                address: PushAddress::new(address),
                ..registration(&signer, "a")
            };
            assert_eq!(registers(&mut pushes, to), refused(400, NO_ADDRESS));
        }
        let to = PushRegistration {
            address: PushAddress::new(format!("{SERVICE}{longest}")),
            ..registration(&signer, "a")
        };
        assert_eq!(registers(&mut pushes, to), refused(400, NO_ADDRESS));
        let mut beside_the_curve = [7; 65];
        beside_the_curve[0] = 4;
        let to = PushRegistration {
            key: PushKey::new(beside_the_curve),
            ..registration(&signer, "a")
        };
        assert_eq!(registers(&mut pushes, to), refused(400, NO_KEY));
    }

    #[test]
    fn a_phone_is_told_of_its_own_alone_and_one_that_ended_or_went_has_none() {
        let (mut pushes, signer) = registered();
        let another = pushes.standing(&ANOTHER).ok().expect("how they stand");
        assert!(!another.registered);
        pushes.ends(&ANOTHER);
        assert!(stand(&mut pushes).registered);
        pushes.ends(&PHONE);
        assert!(!stand(&mut pushes).registered);
        assert_eq!(
            sample(&mut pushes, Instant::now()),
            refused(409, NOT_REGISTERED)
        );
        let again = registers(&mut pushes, registration(&signer, "a"));
        assert_eq!(
            again,
            Ok(Address::AsBefore),
            "one that was ended is not dead"
        );
        pushes.forgets(&PHONE);
        assert!(!stand(&mut pushes).registered);
    }
}
