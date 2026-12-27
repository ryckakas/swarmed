//! Pairing the phone app with a code (`phone_pairing.rs`): that nobody gets in without the user's
//! yes, what a phone hears, and how a front end sees it stand.

use std::sync::Arc;

use swarmed_core::agent::FakeBackend;
use swarmed_core::{
    Core, DEVICES_CHANGED, DeviceKind, KEY_BYTES, PhoneCaller, PhoneConnection, PhoneHostKey,
    PhonePairing, PhonePairingStage as Stage, PhonePairingTimes, PhoneUnserved,
};
use swarmed_protocol::{PairingCode, PairingWord as Word};

use crate::common::{Fixture, fixture};

type Key = [u8; KEY_BYTES];

/// The keys of phones that are not paired, made up.
const PHONE: Key = [1; KEY_BYTES];
const TABLET: Key = [2; KEY_BYTES];
const STRANGER: Key = [9; KEY_BYTES];

/// The key of a phone that is paired before a pairing starts.
const FOLD: Key = [3; KEY_BYTES];

/// How long a pairing stays open at most that nobody looks at.
const LEASE: i64 = 30;

/// A host that keeps house with everything on, and nobody paired.
struct Host {
    fx: Fixture,
    core: Core,
}

/// A core on the data of `fx`: called twice, two Swarmeds on one data directory.
fn core_on(fx: &Fixture) -> Core {
    Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens")
}

fn host() -> Host {
    let fx = fixture();
    let core = core_on(&fx);
    core.arrive().expect("arrives");
    set(&core, true, true);
    Host { fx, core }
}

/// Turns the settings that decide on to `access` and `phone`.
fn set(core: &Core, access: bool, phone: bool) {
    let mut settings = core.settings().expect("reads");
    settings.remote_access = access;
    settings.remote_phone = phone;
    core.set_settings(&settings).expect("saves");
}

/// How the way in stands once a relay has answered.
fn relay() -> PhoneConnection {
    PhoneConnection::Relay {
        relay: "https://relay.example./".to_string(),
    }
}

/// The public half of the key `pairing`'s code holds the seed of.
fn code_key(pairing: &PhonePairing) -> Key {
    public_half(&read(pairing).secret)
}

fn public_half(seed: &Key) -> Key {
    let key = ed25519_dalek::SigningKey::from_bytes(seed);
    key.verifying_key().to_bytes()
}

fn read(pairing: &PhonePairing) -> PairingCode {
    PairingCode::read(&pairing.code).expect("is a code")
}

impl Host {
    /// The host key, which is there once a pairing was started.
    fn key(&self) -> PhoneHostKey {
        self.core
            .phone_host_key()
            .expect("reads")
            .expect("is there")
    }

    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.fx.paths.db_file()).expect("opens")
    }

    /// Has `seconds` pass for every pairing, while nobody looks.
    fn pass(&self, seconds: i64) {
        let sql = "UPDATE phone_pairings SET lease_until = lease_until - ?1, \
                   time_until = time_until - ?1, known_until = known_until - ?1";
        self.db().execute(sql, [seconds]).expect("passes");
    }

    /// Has `seconds` pass, while a front end looks at `pairing` often enough.
    fn pass_looking(&self, pairing: &PhonePairing, seconds: i64) {
        for passed in (0..seconds).step_by(10) {
            self.pass((seconds - passed).min(10));
            self.look(pairing);
        }
    }

    fn pairings(&self) -> i64 {
        let sql = "SELECT COUNT(*) FROM phone_pairings";
        let count = self.db().query_row(sql, [], |row| row.get(0));
        count.expect("counts")
    }

    fn look(&self, pairing: &PhonePairing) -> Stage {
        self.core.phone_pairing_look(pairing.id).expect("looks")
    }

    /// Starts a pairing whose code waits for a phone.
    fn waiting(&self) -> PhonePairing {
        let pairing = self.core.phone_pairing_start().expect("starts");
        self.core.phone_pairing_stands(&relay()).expect("says");
        let stage = self.look(&pairing);
        assert!(matches!(stage, Stage::Waits { .. }), "{stage:?}");
        pairing
    }

    /// What a phone hears that claims the code of `pairing`.
    fn claim(&self, pairing: &PhonePairing, phone: &Key) -> Word {
        let code = code_key(pairing);
        let word = self
            .core
            .phone_pairing_claim(&self.key(), &code, "Pixel", phone);
        word.expect("can be told")
    }

    /// What a phone hears that calls with its own key.
    fn call(&self, phone: &Key) -> Word {
        let word = self.core.phone_pairing_called(&self.key(), phone);
        word.expect("can be told")
    }

    /// The number a phone hears that calls with its own key.
    fn number(&self, phone: &Key) -> String {
        match self.call(phone) {
            Word::Number { number, .. } => number,
            other => panic!("no number: {other:?}"),
        }
    }

    /// Starts a pairing in which the phone with this key asks.
    fn asking(&self, phone: &Key) -> PhonePairing {
        let pairing = self.waiting();
        assert_eq!(self.claim(&pairing, phone), Word::CallAgain);
        self.number(phone);
        pairing
    }

    /// Says yes, and whether that paired anybody.
    fn yes(&self, pairing: &PhonePairing) -> bool {
        let answered = self.core.phone_pairing_answer(pairing.id, true);
        answered.expect("answers").is_some()
    }

    fn no(&self, pairing: &PhonePairing) {
        let answered = self.core.phone_pairing_answer(pairing.id, false);
        assert_eq!(answered.expect("answers"), None);
    }

    fn caller(&self, key: &Key) -> PhoneCaller {
        self.core.phone_caller(&self.key(), key).expect("asks")
    }

    /// Whether the phone with this key would get in.
    fn gets_in(&self, key: &Key) -> bool {
        let found = self.core.phone_app(&self.key(), key);
        found.expect("asks").is_some()
    }

    /// Sees that nobody is paired, and that none of these gets in.
    fn nobody_is_in(&self, what: &str, keys: &[Key]) {
        let devices = self.core.paired_devices().expect("lists");
        assert_eq!(devices, [], "{what}");
        assert!(!keys.iter().any(|key| self.gets_in(key)), "{what}");
    }

    fn wanted(&self) -> bool {
        self.core.phone_endpoint_wanted().expect("asks")
    }
}

#[test]
fn a_yes_pairs_nobody_before_a_phone_asks_with_a_number() {
    let host = host();
    let pairing = host.core.phone_pairing_start().expect("starts");
    let everybody = [PHONE, STRANGER, code_key(&pairing)];
    assert!(!host.yes(&pairing));
    host.nobody_is_in("started", &everybody);
    host.core.phone_pairing_stands(&relay()).expect("says");
    assert!(matches!(host.look(&pairing), Stage::Waits { .. }));
    assert!(!host.yes(&pairing));
    host.nobody_is_in("the code waits", &everybody);

    assert_eq!(host.claim(&pairing, &PHONE), Word::CallAgain);
    // Claimed is not called: its key is not proven, and no number was compared.
    assert!(!host.yes(&pairing));
    host.nobody_is_in("claimed", &everybody);
    let stage = host.look(&pairing);
    assert!(matches!(&stage, Stage::Scanned { name, .. } if name == "Pixel"));

    host.number(&PHONE);
    host.nobody_is_in("asks", &everybody);
}

#[test]
fn a_yes_pairs_the_phone_that_asks_and_no_other() {
    let host = host();
    let pairing = host.asking(&PHONE);
    let number = host.number(&PHONE);
    let stage = host.look(&pairing);
    let shown = matches!(&stage, Stage::Asks { name, number: shown, .. }
        if name == "Pixel" && *shown == number);
    assert!(shown, "{stage:?}");

    let mut bus = host.core.subscribe();
    let paired = host.core.phone_pairing_answer(pairing.id, true);
    let paired = paired.expect("answers").expect("pairs it");
    assert_eq!(
        (paired.name.as_str(), paired.kind),
        ("Pixel", DeviceKind::PhoneApp)
    );
    let told = bus.try_recv().expect("is told").event;
    assert!(format!("{told:?}").contains(DEVICES_CHANGED), "{told:?}");
    assert_eq!(
        host.core.paired_devices().expect("lists"),
        std::slice::from_ref(&paired)
    );
    assert_eq!(host.look(&pairing), Stage::Paired(paired));
    assert_eq!(host.call(&PHONE), Word::Paired);
    assert!(host.gets_in(&PHONE));
    assert!(!host.gets_in(&code_key(&pairing)));
    // It scans the same code once more, and is in as it calls again.
    assert_eq!(host.claim(&pairing, &PHONE), Word::CallAgain);

    // Said again, it pairs nobody else, and a no takes nothing back.
    assert!(!host.yes(&pairing));
    host.no(&pairing);
    assert!(host.gets_in(&PHONE));
}

/// What ends a pairing.
type Ending = fn(&Host, &PhonePairing);

/// Every way a pairing ends without a yes, with the stage a front end sees and what the phone hears.
fn endings() -> [(&'static str, Ending, Stage, Word); 5] {
    let name = "Pixel".to_string();
    [
        (
            "a no",
            |host, pairing| host.no(pairing),
            Stage::Refused,
            Word::Refused,
        ),
        (
            "no yes in time",
            |host, pairing| host.pass_looking(pairing, 301),
            Stage::Unanswered { name },
            Word::Expired,
        ),
        (
            "nobody looking any more",
            |host, _| host.pass(LEASE),
            Stage::Ended,
            Word::Ended,
        ),
        (
            "its end",
            |host, pairing| host.core.phone_pairing_end(pairing.id).expect("ends"),
            Stage::Ended,
            Word::Ended,
        ),
        (
            "a newer one",
            |host, _| drop(host.core.phone_pairing_start().expect("starts")),
            Stage::Replaced,
            Word::Ended,
        ),
    ]
}

#[test]
fn a_yes_after_the_end_pairs_nobody_and_the_phone_hears_which_end_it_was() {
    for (what, ending, stage, word) in endings() {
        let host = host();
        let pairing = host.asking(&PHONE);
        ending(&host, &pairing);
        assert_eq!(host.look(&pairing), stage, "{what}");
        assert!(!host.yes(&pairing), "{what}");
        host.nobody_is_in(what, &[PHONE, code_key(&pairing)]);
        assert_eq!(host.look(&pairing), stage, "{what}");
        // By either key, and at every call.
        for _ in 0..2 {
            assert_eq!(host.caller(&PHONE), PhoneCaller::Asking, "{what}");
            assert_eq!(host.call(&PHONE), word, "{what}");
            assert_eq!(host.claim(&pairing, &PHONE), word, "{what}");
            assert_eq!(host.claim(&pairing, &TABLET), Word::Used, "{what}");
        }
        // Nothing else ends it anew.
        host.no(&pairing);
        host.core.phone_pairing_end(pairing.id).expect("ends");
        assert_eq!(host.look(&pairing), stage, "{what}");
    }
}

/// `host` once nobody answers phones any more, for the reason `why`.
fn unserved(host: Host, why: PhoneUnserved) -> Host {
    match why {
        PhoneUnserved::RemoteAccessOff => set(&host.core, false, true),
        PhoneUnserved::PhoneAppOff => set(&host.core, true, false),
        PhoneUnserved::NoHouse => {
            let Host { fx, core } = host;
            drop(core);
            let core = core_on(&fx);
            return Host { fx, core };
        }
    }
    host
}

#[test]
fn while_nobody_answers_phones_a_yes_pairs_nobody_and_can_be_said_again_and_a_no_counts() {
    use PhoneUnserved::{NoHouse, PhoneAppOff, RemoteAccessOff};
    for why in [RemoteAccessOff, PhoneAppOff, NoHouse] {
        let host = host();
        let pairing = host.asking(&PHONE);
        let asked = host.look(&pairing);
        let host = unserved(host, why);
        assert!(!host.yes(&pairing), "{why:?}");
        host.nobody_is_in(&format!("{why:?}"), &[PHONE]);
        assert_eq!(host.look(&pairing), Stage::NotServed(why));

        set(&host.core, true, true);
        if why == NoHouse {
            host.core.arrive().expect("arrives");
        }
        assert_eq!(host.look(&pairing), asked, "{why:?}");
        assert!(host.yes(&pairing), "{why:?}");

        let host = self::host();
        let pairing = host.asking(&PHONE);
        let host = unserved(host, why);
        host.no(&pairing);
        assert_eq!(host.look(&pairing), Stage::Refused, "{why:?}");
    }
}

#[test]
fn a_yes_under_another_host_key_pairs_nobody() {
    let host = host();
    let pairing = host.asking(&PHONE);
    let file = host.fx.paths.phone_host_key();
    let kept = std::fs::read(&file).expect("reads");
    std::fs::remove_file(&file).expect("deletes");
    assert!(!host.yes(&pairing));
    assert_eq!(host.look(&pairing), Stage::Ended);
    // Another in its place, before that one's maker forgot the pairings.
    std::fs::write(&file, [7; KEY_BYTES]).expect("writes");
    assert!(!host.yes(&pairing));
    assert_eq!(host.look(&pairing), Stage::Ended);
    std::fs::write(&file, &kept[..12]).expect("cuts it short");
    assert!(host.core.phone_pairing_answer(pairing.id, true).is_err());
    // Put back, nothing was lost.
    std::fs::write(&file, &kept).expect("puts it back");
    host.nobody_is_in("until now", &[PHONE]);
    assert!(host.yes(&pairing));
}

#[test]
fn a_new_host_key_forgets_the_pairings_too() {
    let host = host();
    let pairing = host.asking(&PHONE);
    std::fs::remove_file(host.fx.paths.phone_host_key()).expect("deletes");
    host.core.phone_host_key_or_new().expect("makes one");
    assert_eq!(host.pairings(), 0);
    assert_eq!(host.look(&pairing), Stage::Ended);
    assert_eq!(host.caller(&PHONE), PhoneCaller::Unknown);
    assert_eq!(host.caller(&code_key(&pairing)), PhoneCaller::Unknown);
}

/// The one-time key is known to everyone who saw the code.
#[test]
fn a_phone_that_names_the_codes_key_as_its_own_is_turned_away_and_the_code_stays_usable() {
    let host = host();
    let pairing = host.waiting();
    let code = code_key(&pairing);
    assert_eq!(host.claim(&pairing, &code), Word::TryAgain);
    assert!(matches!(host.look(&pairing), Stage::Waits { .. }));
    assert_eq!(host.call(&code), Word::Ended);
    assert!(!host.yes(&pairing));
    host.nobody_is_in("claimed for itself", &[code]);
    assert_eq!(host.claim(&pairing, &PHONE), Word::CallAgain);
}

#[test]
fn the_first_phone_to_claim_a_code_has_it_and_hears_so_as_often_as_it_asks() {
    let host = host();
    let pairing = host.waiting();
    // The answer to the first claim may have been lost.
    for _ in 0..3 {
        assert_eq!(host.claim(&pairing, &PHONE), Word::CallAgain);
        assert_eq!(host.claim(&pairing, &TABLET), Word::Used);
    }
    let number = host.number(&PHONE);
    assert_eq!(host.claim(&pairing, &PHONE), Word::CallAgain);
    assert_eq!(host.number(&PHONE), number);
    // The second is nobody still.
    assert_eq!(host.caller(&TABLET), PhoneCaller::Unknown);
    assert_eq!(host.call(&TABLET), Word::Ended);
    assert!(host.yes(&pairing));
    assert_eq!(host.claim(&pairing, &TABLET), Word::Used);
    assert!(!host.gets_in(&TABLET));
}

#[test]
fn of_two_phones_that_claim_a_code_at_once_one_has_it() {
    for _ in 0..10 {
        let host = host();
        let pairing = host.waiting();
        let (code, under) = (code_key(&pairing), host.key());
        let beside = core_on(&host.fx);
        let start = std::sync::Barrier::new(2);
        let claim = |core: &Core, phone: Key| {
            start.wait();
            let word = core.phone_pairing_claim(&under, &code, "Pixel", &phone);
            word.expect("can be told")
        };
        let mut words = std::thread::scope(|scope| {
            let one = scope.spawn(|| claim(&host.core, PHONE));
            let other = scope.spawn(|| claim(&beside, TABLET));
            [one, other].map(|claims| claims.join().expect("claims"))
        });
        words.sort_by_key(|word| *word == Word::Used);
        assert_eq!(words, [Word::CallAgain, Word::Used]);
    }
}

/// The second has read that the code waits, and comes to write once the first has.
#[test]
fn a_phone_that_comes_to_a_code_just_as_another_uses_it_up_hears_that_it_was_used() {
    let host = host();
    let pairing = host.waiting();
    let (mut first, beside) = (host.db(), core_on(&host.fx));
    let writing = first.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate);
    let writing = writing.expect("writes alone");
    let sql = "UPDATE phone_pairings SET phone_name = 'First', phone_key = ?1";
    let changed = writing.execute(sql, ["02".repeat(KEY_BYTES)]);
    assert_eq!(changed.expect("uses it up"), 1);
    let (code, under) = (code_key(&pairing), host.key());
    let word = std::thread::scope(|scope| {
        let second = scope.spawn(|| beside.phone_pairing_claim(&under, &code, "Second", &PHONE));
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!second.is_finished(), "it did not wait for its turn");
        writing.commit().expect("commits");
        second.join().expect("claims")
    });
    assert_eq!(word.expect("can be told"), Word::Used);
    let stage = host.look(&pairing);
    assert!(
        matches!(&stage, Stage::Scanned { name, .. } if name == "First"),
        "{stage:?}"
    );
}

/// Whoever has a code can claim many times a second.
#[test]
fn a_claim_that_changes_nothing_waits_for_nobody_who_writes() {
    let host = host();
    host.core.phone_app_add("Fold", &FOLD).expect("pairs");
    let earlier = host.waiting();
    let pairing = host.waiting();
    // Each would be an error if it had to write too.
    let while_another_writes = |claims: &[(&PhonePairing, Key, Word)]| {
        let mut other = host.db();
        let writing = other.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate);
        let _writing = writing.expect("writes alone");
        for (pairing, key, word) in claims {
            assert_eq!(host.claim(pairing, key), *word);
        }
    };
    while_another_writes(&[
        (&pairing, FOLD, Word::CallAgain),
        (&pairing, code_key(&pairing), Word::TryAgain),
        (&earlier, TABLET, Word::Ended),
    ]);
    assert_eq!(host.claim(&pairing, &PHONE), Word::CallAgain);
    while_another_writes(&[
        (&pairing, PHONE, Word::CallAgain),
        (&pairing, TABLET, Word::Used),
        (&pairing, FOLD, Word::Used),
    ]);
}

#[test]
fn a_phone_that_calls_twice_at_once_has_one_number() {
    for _ in 0..10 {
        let host = host();
        let pairing = host.waiting();
        host.claim(&pairing, &PHONE);
        let (beside, under) = (core_on(&host.fx), host.key());
        let start = std::sync::Barrier::new(2);
        let call = |core: &Core| {
            start.wait();
            let word = core.phone_pairing_called(&under, &PHONE);
            word.expect("can be told")
        };
        let words = std::thread::scope(|scope| {
            let one = scope.spawn(|| call(&host.core));
            let other = scope.spawn(|| call(&beside));
            [one, other].map(|calls| calls.join().expect("calls"))
        });
        assert!(matches!(words[0], Word::Number { .. }), "{words:?}");
        assert_eq!(words[0], words[1]);
    }
}

#[test]
fn a_phone_that_is_paired_already_changes_nothing() {
    let host = host();
    let paired = host.core.phone_app_add("Fold", &FOLD).expect("pairs");
    let pairing = host.waiting();
    let before = host.look(&pairing);
    assert_eq!(host.claim(&pairing, &FOLD), Word::CallAgain);
    assert_eq!(host.look(&pairing), before);
    assert_eq!(host.caller(&FOLD), PhoneCaller::Paired);
    let devices = host.core.paired_devices().expect("lists");
    assert_eq!(
        (devices[0].id, devices[0].name.as_str()),
        (paired.id, "Fold")
    );
    // The code is there for another still.
    assert_eq!(host.claim(&pairing, &TABLET), Word::CallAgain);
}

/// A claim proves nothing of the key it names, so whoever has the code can name any.
#[test]
fn whoever_names_the_key_of_a_paired_phone_hears_what_a_key_nobody_knows_would() {
    let same = |host: &Host, pairing: &PhonePairing, what: &str| {
        let heard = host.claim(pairing, &FOLD);
        assert_eq!(heard, host.claim(pairing, &STRANGER), "{what}");
        heard
    };
    for (what, ending, _, word) in endings() {
        let begun: [(Waiting, Word); 2] = [
            (Host::waiting, word),
            (|host| host.asking(&PHONE), Word::Used),
        ];
        for (begin, hears) in begun {
            let host = host();
            host.core.phone_app_add("Fold", &FOLD).expect("pairs");
            let pairing = begin(&host);
            ending(&host, &pairing);
            assert_eq!(same(&host, &pairing, what), hears, "{what}");
            host.pass(121);
            assert_eq!(same(&host, &pairing, "forgotten"), Word::Ended, "{what}");
        }
    }
    let host = host();
    host.core.phone_app_add("Fold", &FOLD).expect("pairs");
    let pairing = host.asking(&PHONE);
    assert_eq!(same(&host, &pairing, "it was used"), Word::Used);
    assert!(host.yes(&pairing));
    assert_eq!(same(&host, &pairing, "a yes"), Word::Used);
}

#[test]
fn a_revoked_phone_is_asked_for_again_and_not_told_meanwhile_that_it_is_not_paired() {
    let host = host();
    let id = host.core.phone_app_add("Pixel", &PHONE).expect("pairs").id;
    host.core.pairing_revoke(id).expect("revokes");
    let pairing = host.waiting();
    assert_eq!(host.caller(&PHONE), PhoneCaller::Revoked);
    assert_eq!(host.claim(&pairing, &PHONE), Word::CallAgain);
    assert_eq!(host.caller(&PHONE), PhoneCaller::Asking);
    host.number(&PHONE);
    assert!(!host.gets_in(&PHONE));
    host.no(&pairing);
    assert_eq!(host.caller(&PHONE), PhoneCaller::Asking);
    assert!(!host.gets_in(&PHONE));
    // Once the pairing is forgotten, it is what it was before.
    host.pass(121);
    assert_eq!(host.caller(&PHONE), PhoneCaller::Revoked);

    let pairing = host.asking(&PHONE);
    assert!(host.yes(&pairing));
    assert_eq!(host.caller(&PHONE), PhoneCaller::Paired);
    assert!(host.gets_in(&PHONE));
}

/// While the pairing is still known, it has to hear that it was revoked all the same.
#[test]
fn a_phone_revoked_right_after_it_was_paired_is_a_revoked_one_at_once() {
    let host = host();
    let pairing = host.asking(&PHONE);
    assert!(host.yes(&pairing));
    let id = host.core.paired_devices().expect("lists")[0].id;
    host.core.pairing_revoke(id).expect("revokes");
    assert_eq!(host.caller(&PHONE), PhoneCaller::Revoked);
    assert_eq!(host.call(&PHONE), Word::Ended);
    assert_eq!(host.claim(&pairing, &PHONE), Word::Used);
    assert_eq!(host.look(&pairing), Stage::Ended);
    assert!(!host.yes(&pairing));
    host.nobody_is_in("revoked", &[PHONE]);
}

/// The first pairing is known still when the second one is over.
#[test]
fn a_phone_refused_then_paired_and_then_revoked_is_a_revoked_one_at_once() {
    let host = host();
    host.no(&host.asking(&PHONE));
    assert_eq!(host.caller(&PHONE), PhoneCaller::Asking);
    assert!(host.yes(&host.asking(&PHONE)));
    assert_eq!(host.caller(&PHONE), PhoneCaller::Paired);
    let id = host.core.paired_devices().expect("lists")[0].id;
    host.core.pairing_revoke(id).expect("revokes");
    assert_eq!(host.caller(&PHONE), PhoneCaller::Revoked);
}

#[test]
fn a_stranger_stays_unknown_while_a_code_waits() {
    let host = host();
    // A code for browsers is none for phones.
    host.core.pairing_start().expect("starts");
    host.core.phone_app_add("Tablet", &TABLET).expect("pairs");
    let stranger = |what: &str| {
        assert_eq!(host.caller(&STRANGER), PhoneCaller::Unknown, "{what}");
    };
    stranger("nothing waits");
    let pairing = host.waiting();
    stranger("a code waits");
    assert_eq!(host.caller(&code_key(&pairing)), PhoneCaller::Code);
    assert_eq!(host.caller(&PHONE), PhoneCaller::Unknown);
    host.claim(&pairing, &PHONE);
    assert_eq!(host.caller(&PHONE), PhoneCaller::Asking);
    host.number(&PHONE);
    stranger("a phone asks");
    host.yes(&pairing);
    stranger("a phone was paired");
    assert_eq!(host.caller(&TABLET), PhoneCaller::Paired);
}

#[test]
fn a_stranger_stays_unknown_while_a_pairing_that_has_ended_is_still_known() {
    for (begun, begin) in WAITING {
        for (what, ending, ..) in endings() {
            let host = host();
            let pairing = begin(&host);
            ending(&host, &pairing);
            let what = format!("{begun}, then {what}");
            assert_eq!(host.caller(&STRANGER), PhoneCaller::Unknown, "{what}");
            // So that is not because its time is over.
            let of_code = host.caller(&code_key(&pairing));
            assert_eq!(of_code, PhoneCaller::Code, "{what}");
        }
    }
}

#[test]
fn a_front_end_hears_what_is_in_the_way_and_the_codes_time_begins_once_a_relay_answers() {
    let host = host();
    let other = core_on(&host.fx);
    let pairing = other.phone_pairing_start().expect("starts");
    // Shown by another process than the one that answers phones.
    let look = || other.phone_pairing_look(pairing.id).expect("looks");
    let stands = |now: &PhoneConnection| host.core.phone_pairing_stands(now).expect("says");
    assert_eq!(look(), Stage::Unheard);
    stands(&PhoneConnection::Off);
    assert_eq!(look(), Stage::Unheard);
    let none = PhoneConnection::NoRelay {
        since: 5,
        why: "no answer".to_string(),
    };
    for way_in in [PhoneConnection::Connecting, none.clone()] {
        stands(&way_in);
        assert_eq!(look(), Stage::NoRelay(way_in));
    }
    host.pass(20);
    // Not from its start on, and once only.
    stands(&relay());
    let Stage::Waits { until } = look() else {
        panic!("it does not wait: {:?}", look());
    };
    host.pass_looking(&pairing, 100);
    assert_eq!(look(), Stage::Waits { until: until - 100 });
    stands(&none);
    assert_eq!(look(), Stage::NoRelay(none));
    stands(&relay());
    assert_eq!(look(), Stage::Waits { until: until - 100 });
    let from_now = until - 100 - now();
    assert!((195..=200).contains(&from_now), "{from_now}");
    host.pass_looking(&pairing, 200);
    assert_eq!(look(), Stage::Expired);
    assert_eq!(host.claim(&pairing, &PHONE), Word::Expired);
}

fn now() -> i64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    i64::try_from(since.expect("after 1970").as_secs()).expect("fits")
}

#[test]
fn a_front_end_hears_that_nobody_answers_phones() {
    let host = host();
    let pairing = host.waiting();
    let unserved = |why| assert_eq!(host.look(&pairing), Stage::NotServed(why));
    set(&host.core, false, true);
    unserved(PhoneUnserved::RemoteAccessOff);
    assert!(!host.wanted());
    set(&host.core, true, false);
    unserved(PhoneUnserved::PhoneAppOff);
    assert!(!host.wanted());
    // Also while a phone waits for the yes.
    host.claim(&pairing, &PHONE);
    host.number(&PHONE);
    unserved(PhoneUnserved::PhoneAppOff);
    assert!(!host.wanted());
    set(&host.core, true, true);
    assert!(matches!(host.look(&pairing), Stage::Asks { .. }));
    assert!(host.wanted());

    let Host { fx, core } = host;
    drop(core);
    let left = core_on(&fx);
    let stage = left.phone_pairing_look(pairing.id).expect("looks");
    assert_eq!(stage, Stage::NotServed(PhoneUnserved::NoHouse));
}

#[test]
fn a_pairing_nobody_looks_at_is_over_soon_while_no_relay_answers() {
    let host = host();
    assert_eq!(PhonePairingTimes::default().lease, LEASE);
    let pairing = host.core.phone_pairing_start().expect("starts");
    // Looked at, it lasts.
    for _ in 0..5 {
        host.pass(LEASE - 5);
        assert_eq!(host.look(&pairing), Stage::Unheard);
        assert!(host.wanted());
    }
    host.pass(LEASE);
    assert!(!host.wanted());
    assert_eq!(host.pairings(), 0);
    // No phone could have seen a relay with it, so none is told.
    assert_eq!(host.caller(&code_key(&pairing)), PhoneCaller::Unknown);
    assert_eq!(host.look(&pairing), Stage::Ended);

    // As when it is ended by the user.
    let pairing = host.core.phone_pairing_start().expect("starts");
    host.core.phone_pairing_end(pairing.id).expect("ends");
    assert!(!host.wanted());
}

/// The five minutes of its code never begin there, so that nothing else would end it.
#[test]
fn a_pairing_nobody_looks_at_is_over_soon_while_a_switch_is_off() {
    for (access, phone, why) in [
        (false, true, PhoneUnserved::RemoteAccessOff),
        (true, false, PhoneUnserved::PhoneAppOff),
    ] {
        let host = host();
        set(&host.core, access, phone);
        let pairing = host.core.phone_pairing_start().expect("starts");
        // Looked at, it lasts, for longer than its code would.
        for _ in 0..13 {
            host.pass(LEASE - 5);
            assert_eq!(host.look(&pairing), Stage::NotServed(why));
        }
        host.pass(LEASE);
        assert_eq!(host.look(&pairing), Stage::Ended, "{why:?}");
        // The switch comes too late for it.
        set(&host.core, true, true);
        assert_eq!(host.look(&pairing), Stage::Ended, "{why:?}");
        assert!(!host.wanted(), "{why:?}");
    }
}

/// Brings a pairing to where it waits for something.
type Waiting = fn(&Host) -> PhonePairing;

/// All a pairing waits for once a relay has answered.
const WAITING: [(&str, Waiting); 3] = [
    ("the code waits", Host::waiting),
    ("claimed", |host| {
        let pairing = host.waiting();
        assert_eq!(host.claim(&pairing, &PHONE), Word::CallAgain);
        pairing
    }),
    ("the question stands", |host| host.asking(&PHONE)),
];

/// Until when the stage says that the pairing can go on.
fn shown_until(stage: &Stage) -> i64 {
    match stage {
        Stage::Waits { until } | Stage::Scanned { until, .. } | Stage::Asks { until, .. } => *until,
        other => panic!("it does not wait: {other:?}"),
    }
}

/// As when the command that showed the code was killed.
#[test]
fn a_pairing_nobody_looks_at_any_more_is_over_soon_whatever_it_waits_for() {
    for (what, begin) in WAITING {
        let host = host();
        let pairing = begin(&host);
        let code = code_key(&pairing);
        host.look(&pairing);
        host.pass(LEASE);
        assert_eq!(host.call(&PHONE), Word::Ended, "{what}");
        assert_eq!(host.claim(&pairing, &PHONE), Word::Ended, "{what}");
        assert!(!host.yes(&pairing), "{what}");
        assert_eq!(host.look(&pairing), Stage::Ended, "{what}");
        host.nobody_is_in(what, &[PHONE, code]);
        // Looking again brings it back as little as anything else does.
        host.pass(110);
        assert_eq!(host.look(&pairing), Stage::Ended, "{what}");
        assert!(host.wanted(), "{what}");
        host.pass(10);
        assert!(!host.wanted(), "{what}");
        assert_eq!(host.pairings(), 0, "{what}");
        assert_eq!(host.caller(&code), PhoneCaller::Unknown, "{what}");
    }
}

#[test]
fn a_pairing_nobody_looked_at_ended_so_also_once_its_own_time_is_over() {
    for (what, begin) in WAITING {
        let host = host();
        let pairing = begin(&host);
        host.pass_looking(&pairing, 250);
        host.pass(LEASE);
        assert_eq!(host.look(&pairing), Stage::Ended, "{what}");
        host.pass(60);
        assert_eq!(host.look(&pairing), Stage::Ended, "{what}");
        assert_eq!(host.claim(&pairing, &PHONE), Word::Ended, "{what}");
        assert_eq!(
            host.caller(&code_key(&pairing)),
            PhoneCaller::Code,
            "{what}"
        );
    }
}

#[test]
fn a_pairing_somebody_looks_at_goes_on_to_the_end_of_its_own_time_and_no_longer() {
    for (what, begin) in WAITING {
        let host = host();
        let pairing = begin(&host);
        let until = shown_until(&host.look(&pairing));
        assert!((295..=300).contains(&(until - now())), "{what}");
        host.pass_looking(&pairing, 290);
        assert_eq!(shown_until(&host.look(&pairing)), until - 290, "{what}");
        host.pass_looking(&pairing, 10);
        let ended = host.look(&pairing);
        let ran_out = matches!(ended, Stage::Expired | Stage::Unanswered { .. });
        assert!(ran_out, "{what}: {ended:?}");
        // The lease that runs out after it changes nothing of that.
        host.pass(LEASE);
        assert_eq!(host.look(&pairing), ended, "{what}");
        assert_eq!(host.claim(&pairing, &PHONE), Word::Expired, "{what}");
        host.pass(90);
        assert!(!host.wanted(), "{what}");
    }
}

#[test]
fn a_code_claimed_in_its_last_moment_leaves_the_whole_time_for_the_yes() {
    let host = host();
    let pairing = host.waiting();
    host.pass_looking(&pairing, 295);
    assert_eq!(host.claim(&pairing, &PHONE), Word::CallAgain);
    // Before the next look comes, the code's own time is over.
    host.pass(6);
    host.number(&PHONE);
    let until = shown_until(&host.look(&pairing));
    assert!((289..=294).contains(&(until - now())), "{until}");
    assert!(host.yes(&pairing));
}

#[test]
fn after_its_end_a_pairing_is_known_for_two_minutes_and_then_nothing_of_it_is_kept() {
    for (what, ending, _, _) in endings()
        .into_iter()
        .filter(|(what, ..)| *what != "a newer one")
    {
        let host = host();
        let pairing = host.asking(&PHONE);
        let code = code_key(&pairing);
        ending(&host, &pairing);
        host.pass(110);
        assert!(host.wanted(), "{what}");
        assert_eq!(host.caller(&code), PhoneCaller::Code, "{what}");
        assert_eq!(host.caller(&PHONE), PhoneCaller::Asking, "{what}");
        host.pass(11);
        assert_eq!(host.caller(&code), PhoneCaller::Unknown, "{what}");
        assert_eq!(host.caller(&PHONE), PhoneCaller::Unknown, "{what}");
        assert_eq!(host.pairings(), 1, "{what}");
        assert!(!host.wanted(), "{what}");
        assert_eq!(host.pairings(), 0, "{what}");
        assert_eq!(host.look(&pairing), Stage::Ended, "{what}");
    }
}

#[test]
fn a_new_pairing_ends_the_one_before_whichever_process_started_it() {
    let host = host();
    let first = host.waiting();
    let second = core_on(&host.fx).phone_pairing_start().expect("starts");
    assert_eq!(host.look(&first), Stage::Replaced);
    assert_eq!(host.claim(&first, &PHONE), Word::Ended);
    assert_eq!(host.claim(&second, &PHONE), Word::CallAgain);
    // One ended by hand before is not said to be replaced.
    host.core.phone_pairing_end(second.id).expect("ends");
    host.core.phone_pairing_start().expect("starts");
    assert_eq!(host.look(&second), Stage::Ended);
}

/// Names `relays` in the settings, as the user does in the file.
fn name_relays(core: &Core, relays: &[&str]) {
    let mut settings = core.settings().expect("reads");
    settings.remote_relays = relays.iter().map(ToString::to_string).collect();
    core.set_settings(&settings).expect("saves");
}

#[test]
fn other_relays_end_the_pairing_wherever_it_stands_and_the_next_code_names_them() {
    // Nobody has used the code, a phone has, and it asks.
    let stands: [fn(&Host) -> PhonePairing; 3] = [
        Host::waiting,
        |host| {
            let pairing = host.waiting();
            assert_eq!(host.claim(&pairing, &PHONE), Word::CallAgain);
            pairing
        },
        |host| host.asking(&PHONE),
    ];
    for open in stands {
        let host = host();
        let pairing = open(&host);
        name_relays(&host.core, &["https://relay.example"]);
        assert_eq!(read(&pairing).relays, swarmed_core::PHONE_RELAYS);
        host.core.phone_pairing_relays_changed().expect("ends");
        assert_eq!(host.look(&pairing), Stage::RelaysChanged);
        // The phone hears that it is over, and no yes counts any more.
        assert_eq!(host.claim(&pairing, &PHONE), Word::Ended);
        assert_eq!(host.call(&PHONE), Word::Ended);
        assert!(!host.yes(&pairing));
        host.nobody_is_in("after other relays", &[PHONE]);
        assert_eq!(host.look(&pairing), Stage::RelaysChanged);

        let next = host.waiting();
        assert_eq!(read(&next).relays, ["https://relay.example/"]);
        assert_eq!(host.claim(&next, &PHONE), Word::CallAgain);
    }
}

/// The likeliest case: the list is changed because no relay answers.
#[test]
fn a_front_end_hears_of_other_relays_also_where_none_was_up_for_its_code() {
    let host = host();
    let pairing = host.core.phone_pairing_start().expect("starts");
    host.core.phone_pairing_relays_changed().expect("ends");
    // The endpoint looks in between, and forgets what nobody has to hear of.
    host.wanted();
    assert_eq!(host.look(&pairing), Stage::RelaysChanged);
    // One that has ended stays as it ended, and none that is open is no error.
    let next = host.waiting();
    host.no(&next);
    host.core
        .phone_pairing_relays_changed()
        .expect("does nothing");
    assert_eq!(host.look(&next), Stage::Refused);
}

#[test]
fn no_pairing_starts_while_no_relay_can_be_used_and_nothing_is_written() {
    let host = host();
    name_relays(&host.core, &["http://relay.example"]);
    let refused = host.core.phone_pairing_start().expect_err("is refused");
    let said = refused.to_string();
    assert!(said.contains("remote_relays") && said.contains("settings.toml"));
    assert_eq!(host.core.phone_host_key().expect("reads"), None);
    assert_eq!(host.pairings(), 0);
    // One that is open is not ended by such a start.
    name_relays(&host.core, &[]);
    let open = host.waiting();
    name_relays(&host.core, &["http://relay.example"]);
    host.core.phone_pairing_start().expect_err("is refused");
    assert!(matches!(host.look(&open), Stage::Waits { .. }));
}

/// The phone that lost one pairing asks in another: it hears of the later.
#[test]
fn a_phone_in_two_pairings_hears_of_the_later_one() {
    let host = host();
    let first = host.asking(&PHONE);
    let second = host.waiting();
    assert_eq!(host.call(&PHONE), Word::Ended);
    assert_eq!(host.claim(&second, &PHONE), Word::CallAgain);
    host.number(&PHONE);
    assert!(!host.yes(&first));
    assert!(host.yes(&second));
    assert_eq!(host.call(&PHONE), Word::Paired);
}

#[test]
fn a_code_names_this_host_its_relays_and_a_key_the_store_has_only_the_public_half_of() {
    let host = host();
    let pairing = host.waiting();
    let code = read(&pairing);
    assert_eq!(code.host, public_half(host.key().bytes()));
    assert_eq!(code.relays, host.core.phone_relays());
    assert_eq!(pairing.qr.len(), 61);
    assert!(pairing.qr.iter().all(|row| row.len() == 61));
    let next = host.core.phone_pairing_start().expect("starts");
    assert_ne!(read(&next).secret, code.secret);

    let kept: String = host
        .db()
        .query_row(
            "SELECT group_concat(code_key) FROM phone_pairings",
            [],
            |row| row.get(0),
        )
        .expect("reads");
    let hex = |key: &Key| {
        let (halves, _) = key.as_chunks::<16>();
        let [one, two] = [halves[0], halves[1]].map(u128::from_be_bytes);
        format!("{one:032x}{two:032x}")
    };
    assert!(kept.contains(&hex(&code_key(&pairing))));
    assert!(!kept.contains(&hex(&code.secret)));
}

#[test]
fn whatever_a_phone_calls_itself_its_claim_counts() {
    for (said, shown) in [
        ("\u{202E}lexiP\n\u{1b}[2J", "lexiP [2J"),
        ("", "Phone"),
        ("\u{200B}\n", "Phone"),
    ] {
        let host = host();
        let pairing = host.waiting();
        let code = code_key(&pairing);
        let word = host
            .core
            .phone_pairing_claim(&host.key(), &code, said, &PHONE);
        assert_eq!(word.expect("can be told"), Word::CallAgain);
        host.number(&PHONE);
        let stage = host.look(&pairing);
        assert!(
            matches!(&stage, Stage::Asks { name, .. } if name == shown),
            "{stage:?}"
        );
        assert!(host.yes(&pairing));
        assert_eq!(host.core.paired_devices().expect("lists")[0].name, shown);
    }
}

/// The phone then hears "try again", and keeps what it holds.
#[test]
fn what_a_phone_hears_cannot_be_told_under_a_host_key_that_is_not_there() {
    let host = host();
    let pairing = host.asking(&PHONE);
    let (under, one_time) = (host.key(), code_key(&pairing));
    std::fs::remove_file(host.fx.paths.phone_host_key()).expect("deletes");
    let core = &host.core;
    assert!(core.phone_pairing_called(&under, &PHONE).is_err());
    assert!(
        core.phone_pairing_claim(&under, &one_time, "Pixel", &PHONE)
            .is_err()
    );
    assert!(core.phone_caller(&under, &one_time).is_err());
    assert!(!host.wanted());
}
