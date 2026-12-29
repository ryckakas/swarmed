//! The phone app as the host knows it (`phone_app.rs`): the host key, the phones paired under
//! it, how each is connected, when the way in for them is wanted, and how it stands.

use std::sync::Arc;
use std::time::{Duration, Instant};

use swarmed_core::agent::{AgentEvent, FakeBackend};
use swarmed_core::{
    CONNECTED_FOR, Core, DEVICES_CHANGED, DeviceKind, Error, KEY_BYTES, PHONE_RELAYS, PairedDevice,
    PhoneAppMark, PhoneAppSaid, PhoneCaller, PhoneConnection, PhoneHostKey, PhoneWay, SEEN_EVERY,
};
use swarmed_protocol::SPOKEN;

use crate::common::{Fixture, fixture};

/// The keys of three phones, made up.
const PHONE: [u8; KEY_BYTES] = [1; KEY_BYTES];
const TABLET: [u8; KEY_BYTES] = [2; KEY_BYTES];
const STRANGER: [u8; KEY_BYTES] = [9; KEY_BYTES];

/// A core on the data of `fx`: called twice, two Swarmeds on one data directory.
fn core_on(fx: &Fixture) -> Core {
    Core::with_backend(fx.paths.clone(), Arc::new(FakeBackend::default())).expect("opens")
}

/// The store, opened beside the core's own connection.
fn db(fx: &Fixture) -> rusqlite::Connection {
    rusqlite::Connection::open(fx.paths.db_file()).expect("opens")
}

/// A browser paired as one pairs, with its token.
fn browser(core: &Core, name: &str) -> (String, PairedDevice) {
    let start = core.pairing_start().expect("starts");
    core.pairing_redeem(&start.code, name).expect("pairs")
}

/// The host key that is there, made if there is none: what the endpoint would be open with.
fn host_key(core: &Core) -> PhoneHostKey {
    core.phone_host_key_or_new().expect("has one")
}

fn ids(core: &Core) -> Vec<i64> {
    let devices = core.paired_devices().expect("lists");
    devices.iter().map(|device| device.id).collect()
}

/// Turns the settings that decide on to `access` and `phone`.
fn set(core: &Core, access: bool, phone: bool) {
    let mut settings = core.settings().expect("reads");
    settings.remote_access = access;
    settings.remote_phone = phone;
    core.set_settings(&settings).expect("saves");
}

/// Makes the phones' table unreadable, as a damaged store is.
fn break_store(fx: &Fixture) {
    let sql = "ALTER TABLE phone_apps RENAME TO phone_apps_gone";
    db(fx).execute_batch(sql).expect("renames");
}

/// How many keys are kept as revoked ones, under any host key.
fn revoked(fx: &Fixture) -> i64 {
    let sql = "SELECT COUNT(*) FROM phone_apps_revoked";
    db(fx).query_row(sql, [], |row| row.get(0)).expect("counts")
}

/// The kinds of configuration change `bus` holds by now.
fn told(bus: &mut tokio::sync::broadcast::Receiver<swarmed_core::SessionEvent>) -> Vec<String> {
    std::iter::from_fn(|| bus.try_recv().ok())
        .filter_map(|published| match published.event {
            AgentEvent::ConfigChanged { kind } => Some(kind),
            _ => None,
        })
        .collect()
}

#[test]
fn a_paired_phone_is_known_by_its_key_and_revoked_by_its_id() {
    let fx = fixture();
    let core = core_on(&fx);
    let host = host_key(&core);
    assert_eq!(core.phone_app(&host, &PHONE).expect("asks"), None);
    let mut bus = core.subscribe();
    let paired = core.phone_app_add("  Pixel ", &PHONE).expect("pairs");
    assert_eq!(
        (paired.name.as_str(), paired.kind, paired.last_seen_at),
        ("Pixel", DeviceKind::PhoneApp, None)
    );
    assert_eq!(told(&mut bus), [DEVICES_CHANGED]);

    let found = core.phone_app(&host, &PHONE).expect("asks");
    let found = found.expect("knows it");
    assert_eq!(found.id, paired.id);
    assert!(found.last_seen_at.is_some());
    assert_eq!(core.phone_app(&host, &STRANGER).expect("asks"), None);
    // A key is no token, however it is written.
    assert_eq!(core.paired_device(&"01".repeat(KEY_BYTES)), None);

    // Paired again, it stays the same device: one row for one key, so that revoking it leaves
    // no other way in.
    let again = core.phone_app_add("Fold", &PHONE).expect("pairs");
    assert_eq!((again.id, again.name.as_str()), (paired.id, "Fold"));
    assert_eq!(ids(&core), [paired.id]);

    let beside = core_on(&fx);
    core.pairing_revoke(paired.id).expect("revokes");
    assert_eq!(told(&mut bus), [DEVICES_CHANGED, DEVICES_CHANGED]);
    assert_eq!(core.phone_app(&host, &PHONE).expect("asks"), None);
    assert_eq!(beside.phone_app(&host, &PHONE).expect("asks"), None);
    let gone = core.pairing_revoke(paired.id);
    assert!(matches!(gone, Err(Error::DeviceNotPaired(_))), "{gone:?}");
}

#[test]
fn the_keys_places_are_kept_for_are_the_paired_phones_and_asking_marks_none_as_seen() {
    let fx = fixture();
    let core = core_on(&fx);
    let host = host_key(&core);
    let keys = || core.phone_app_keys(&host);
    assert!(keys().expect("asks").is_empty());
    let id = core.phone_app_add("Pixel", &PHONE).expect("pairs").id;
    core.phone_app_add("Tablet", &TABLET).expect("pairs");
    assert_eq!(keys().expect("asks"), [PHONE, TABLET].into());
    let devices = core.paired_devices().expect("lists");
    assert!(devices.iter().all(|device| device.last_seen_at.is_none()));

    core.pairing_revoke(id).expect("revokes");
    assert_eq!(keys().expect("asks"), [TABLET].into());
    // Nothing is said of them while the host key is not there.
    let (file, away) = (fx.paths.phone_host_key(), fx.paths.data_dir.join("away"));
    std::fs::rename(&file, &away).expect("takes it away");
    assert!(matches!(keys(), Err(Error::HostKeyGone(_))));
    std::fs::rename(&away, &file).expect("puts it back");
    assert_eq!(keys().expect("asks"), [TABLET].into());
    break_store(&fx);
    assert!(keys().is_err());
}

#[test]
fn a_revoked_phone_is_told_from_one_nobody_knows_until_it_is_paired_again() {
    let fx = fixture();
    let core = core_on(&fx);
    let host = host_key(&core);
    let who = |key: &[u8; KEY_BYTES]| core.phone_caller(&host, key).expect("asks");
    let id = core.phone_app_add("Pixel", &PHONE).expect("pairs").id;
    core.phone_app_add("Tablet", &TABLET).expect("pairs");
    let all = || [PHONE, TABLET, STRANGER].map(|key| who(&key));
    let (paired, unknown) = (PhoneCaller::Paired, PhoneCaller::Unknown);
    assert_eq!(all(), [paired, paired, unknown]);
    let devices = core.paired_devices().expect("lists");
    assert!(devices.iter().all(|device| device.last_seen_at.is_none()));

    core.pairing_revoke(id).expect("revokes");
    assert_eq!(all(), [PhoneCaller::Revoked, paired, unknown]);
    assert_eq!(core.phone_app(&host, &PHONE).expect("asks"), None);
    assert_eq!(revoked(&fx), 1);
    // Another Swarmed on the data, as after a start, says the same.
    let beside = core_on(&fx).phone_caller(&host, &PHONE);
    assert_eq!(beside.expect("asks"), PhoneCaller::Revoked);

    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    assert_eq!(all(), [paired, paired, unknown]);
    assert_eq!(revoked(&fx), 0);
    break_store(&fx);
    assert!(core.phone_caller(&host, &STRANGER).is_err());
}

/// With the host key away nobody is unknown for sure, and the right key is the one the phone was
/// paired under.
#[test]
fn a_phone_revoked_while_the_host_key_cannot_be_read_is_a_revoked_one_once_it_can() {
    let fx = fixture();
    let core = core_on(&fx);
    let id = core.phone_app_add("Pixel", &PHONE).expect("pairs").id;
    let host = host_key(&core);
    let file = fx.paths.phone_host_key();
    let kept = std::fs::read(&file).expect("reads");
    std::fs::write(&file, &kept[..12]).expect("cuts it short");
    core.pairing_revoke(id).expect("revokes");
    let asked = core.phone_caller(&host, &PHONE);
    assert!(matches!(asked, Err(Error::HostKeyUnusable { .. })));

    std::fs::write(&file, &kept).expect("puts it back");
    let asked = core.phone_caller(&host, &PHONE);
    assert_eq!(asked.expect("asks"), PhoneCaller::Revoked);
}

#[test]
fn a_new_host_key_forgets_the_revoked_phones_too() {
    let fx = fixture();
    let core = core_on(&fx);
    let id = core.phone_app_add("Pixel", &PHONE).expect("pairs").id;
    core.pairing_revoke(id).expect("revokes");
    let old = host_key(&core);
    std::fs::remove_file(fx.paths.phone_host_key()).expect("deletes");
    let asked = core.phone_caller(&old, &PHONE);
    assert!(matches!(asked, Err(Error::HostKeyGone(_))), "{asked:?}");
    assert_eq!(revoked(&fx), 1);

    let new = host_key(&core);
    let asked = core.phone_caller(&new, &PHONE);
    assert_eq!(asked.expect("asks"), PhoneCaller::Unknown);
    assert_eq!(revoked(&fx), 0);
}

#[test]
fn a_phone_that_unpairs_itself_is_a_stranger_at_once_and_leaves_no_row_and_every_other_phone() {
    let fx = fixture();
    let core = core_on(&fx);
    let host = host_key(&core);
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    // By the same name, as a phone that was paired anew has it.
    let anew = core.phone_app_add("Pixel", &TABLET).expect("pairs").id;
    let (_, by_token) = browser(&core, "Pixel");
    let mut bus = core.subscribe();

    core.phone_app_unpair(&host, &PHONE).expect("unpairs");
    assert_eq!(told(&mut bus), [DEVICES_CHANGED]);
    assert_eq!(ids(&core), [anew, by_token.id]);
    assert_eq!(revoked(&fx), 0);
    for core in [&core, &core_on(&fx)] {
        assert_eq!(core.phone_app(&host, &PHONE).expect("asks"), None);
        let caller = core.phone_caller(&host, &PHONE).expect("asks");
        assert_eq!(caller, PhoneCaller::Unknown);
        let anew = core.phone_caller(&host, &TABLET).expect("asks");
        assert_eq!(anew, PhoneCaller::Paired);
    }

    // It is off the list whichever way it went, and only a change is told.
    core.phone_app_unpair(&host, &PHONE).expect("it is off");
    assert_eq!(told(&mut bus), Vec::<String>::new());
}

/// A phone that hears that it is off the list forgets the host, and would be back on it as soon as
/// the file is.
#[test]
fn no_phone_is_unpaired_under_a_host_key_that_is_gone_or_from_a_store_that_cannot_be_written() {
    let fx = fixture();
    let core = core_on(&fx);
    let host = host_key(&core);
    let id = core.phone_app_add("Pixel", &PHONE).expect("pairs").id;
    let mut bus = core.subscribe();
    let (file, away) = (fx.paths.phone_host_key(), fx.paths.data_dir.join("away"));
    std::fs::rename(&file, &away).expect("takes it away");
    let gone = core.phone_app_unpair(&host, &PHONE);
    assert!(matches!(gone, Err(Error::HostKeyGone(_))), "{gone:?}");
    std::fs::write(&file, [7; KEY_BYTES]).expect("puts another there");
    let another = core.phone_app_unpair(&host, &PHONE);
    assert!(matches!(another, Err(Error::HostKeyGone(_))), "{another:?}");

    std::fs::rename(&away, &file).expect("puts it back");
    assert_eq!(ids(&core), [id]);
    break_store(&fx);
    assert!(core.phone_app_unpair(&host, &PHONE).is_err());
    assert_eq!(told(&mut bus), Vec::<String>::new());
}

#[test]
fn a_name_that_cannot_be_kept_pairs_no_phone_and_makes_no_key() {
    let fx = fixture();
    let core = core_on(&fx);
    let refused = core.phone_app_add(" ", &PHONE);
    assert!(matches!(refused, Err(Error::DeviceNameInvalid(_))));
    assert!(!fx.paths.phone_host_key().exists());
}

#[test]
fn a_phone_is_seen_at_most_once_a_minute() {
    let fx = fixture();
    let core = core_on(&fx);
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    let host = host_key(&core);
    let seen = || {
        let found = core.phone_app(&host, &PHONE).expect("asks");
        found.expect("knows it").last_seen_at.expect("seen")
    };
    let first = seen();
    let seen_at = |at: i64| {
        let sql = "UPDATE phone_apps SET last_seen_at = ?1";
        db(&fx).execute(sql, [at]).expect("sets");
    };
    seen_at(first - SEEN_EVERY / 2);
    assert_eq!(seen(), first - SEEN_EVERY / 2);
    seen_at(first - SEEN_EVERY - 1);
    assert!(seen() >= first);
}

/// How each device on the list of `core` is connected.
fn ways(core: &Core) -> Vec<Option<PhoneWay>> {
    let devices = core.paired_devices().expect("lists");
    devices.iter().map(|device| device.connected).collect()
}

/// When the only phone was last seen and until when its connection counts, as the store has them.
fn noted(fx: &Fixture) -> (Option<i64>, Option<i64>) {
    let sql = "SELECT last_seen_at, connected_until FROM phone_apps";
    let both = |row: &rusqlite::Row<'_>| Ok((row.get(0)?, row.get(1)?));
    db(fx).query_row(sql, [], both).expect("reads")
}

/// Has `seconds` pass since the only phone was noted, or the clock set back by as many below zero.
fn passed(fx: &Fixture, seconds: i64) {
    let sql = "UPDATE phone_apps SET last_seen_at = last_seen_at - ?1, \
               connected_until = connected_until - ?1";
    db(fx).execute(sql, [seconds]).expect("sets");
}

#[test]
fn how_a_phone_is_connected_is_on_the_list_of_every_swarmed_and_each_change_is_told_once() {
    let fx = fixture();
    let (core, beside) = (core_on(&fx), core_on(&fx));
    browser(&core, "Laptop");
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    core.phone_app_add("Tablet", &TABLET).expect("pairs");
    let host = host_key(&core);
    let (mut bus, mut elsewhere) = (core.subscribe(), beside.subscribe());
    assert_eq!(ways(&core), [None; 3]);
    let nobody: [&str; 0] = [];

    for way in [PhoneWay::Relay, PhoneWay::Direct, PhoneWay::Relay] {
        core.phone_app_connected(&host, &PHONE, way).expect("notes");
        assert_eq!(told(&mut bus), [DEVICES_CHANGED], "{way:?}");
        // As the host says it once a minute.
        core.phone_app_connected(&host, &PHONE, way).expect("notes");
        assert_eq!(told(&mut bus), nobody, "{way:?}");
        assert_eq!(ways(&core), [None, Some(way), None]);
        assert_eq!(ways(&beside), [None, Some(way), None]);
    }
    let asked = core.phone_app(&host, &PHONE).expect("asks");
    assert_eq!(asked.expect("knows it").connected, Some(PhoneWay::Relay));

    core.phone_app_disconnected(&host, &PHONE).expect("notes");
    assert_eq!(told(&mut bus), [DEVICES_CHANGED]);
    core.phone_app_disconnected(&host, &PHONE).expect("notes");
    assert_eq!(told(&mut bus), nobody);
    assert_eq!(ways(&core), [None; 3]);
    assert_eq!(ways(&beside), [None; 3]);
    // Each process publishes only what it did itself.
    assert_eq!(told(&mut elsewhere), nobody);
}

#[test]
fn a_connected_phone_is_seen_by_the_note_of_it_and_written_once_a_minute() {
    let fx = fixture();
    let core = core_on(&fx);
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    let host = host_key(&core);
    let note = || {
        let noting = core.phone_app_connected(&host, &PHONE, PhoneWay::Direct);
        noting.expect("notes");
    };
    let ask = || {
        let asked = core.phone_app(&host, &PHONE).expect("asks");
        asked.expect("knows it");
    };
    note();
    let (seen, until) = noted(&fx);
    let (seen, until) = (seen.expect("seen"), until.expect("connected"));
    assert_eq!(until, seen + CONNECTED_FOR);

    // Before the minute is over a note leaves alone when the phone was seen.
    passed(&fx, SEEN_EVERY / 2);
    note();
    let (left, moved) = noted(&fx);
    assert_eq!(left, Some(seen - SEEN_EVERY / 2));
    assert!(moved >= Some(until), "{moved:?}");

    // Once it is over, what the phone asks writes nothing, and the note writes both.
    passed(&fx, SEEN_EVERY);
    let before = noted(&fx);
    ask();
    assert_eq!(noted(&fx), before);
    note();
    let (again, moved) = noted(&fx);
    assert!(again >= Some(seen), "{again:?}");
    assert!(moved >= Some(until), "{moved:?}");

    // Connected no more, it is seen by what it asks again.
    core.phone_app_disconnected(&host, &PHONE).expect("notes");
    passed(&fx, SEEN_EVERY);
    ask();
    let (asked, connected) = noted(&fx);
    assert!(asked >= Some(seen), "{asked:?}");
    assert_eq!(connected, None);
}

/// A host that crashed never says that the phone has gone, and one that slept says it late.
#[test]
fn a_connection_nobody_notes_any_more_lapses_and_its_end_or_the_next_note_is_told() {
    let fx = fixture();
    let core = core_on(&fx);
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    let host = host_key(&core);
    let note = || {
        let noting = core.phone_app_connected(&host, &PHONE, PhoneWay::Relay);
        noting.expect("notes");
    };
    note();
    let mut bus = core.subscribe();
    passed(&fx, SEEN_EVERY);
    assert_eq!(ways(&core), [Some(PhoneWay::Relay)]);
    passed(&fx, CONNECTED_FOR - SEEN_EVERY);
    assert_eq!(ways(&core), [None]);
    assert_eq!(told(&mut bus), Vec::<String>::new());

    note();
    assert_eq!(ways(&core), [Some(PhoneWay::Relay)]);
    assert_eq!(told(&mut bus), [DEVICES_CHANGED]);
    passed(&fx, CONNECTED_FOR);
    core.phone_app_disconnected(&host, &PHONE).expect("notes");
    assert_eq!(told(&mut bus), [DEVICES_CHANGED]);
    assert_eq!(noted(&fx).1, None);
}

#[test]
fn a_clock_that_was_set_back_leaves_no_phone_connected_until_the_next_note() {
    let fx = fixture();
    let core = core_on(&fx);
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    let host = host_key(&core);
    let note = || {
        let noting = core.phone_app_connected(&host, &PHONE, PhoneWay::Direct);
        noting.expect("notes");
    };
    note();
    passed(&fx, -3 * 60 * 60);
    assert_eq!(ways(&core), [None]);
    let mut bus = core.subscribe();
    note();
    assert_eq!(ways(&core), [Some(PhoneWay::Direct)]);
    assert_eq!(told(&mut bus), [DEVICES_CHANGED]);
}

#[test]
fn a_way_of_a_newer_swarmed_reads_as_not_connected() {
    let fx = fixture();
    let core = core_on(&fx);
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    let host = host_key(&core);
    let noting = core.phone_app_connected(&host, &PHONE, PhoneWay::Direct);
    noting.expect("notes");
    let sql = "UPDATE phone_apps SET connected_way = 'satellite'";
    db(&fx).execute(sql, []).expect("sets");
    assert_eq!(ways(&core), [None]);
    let asked = core.phone_app(&host, &PHONE).expect("asks");
    assert_eq!(asked.expect("knows it").connected, None);
}

#[test]
fn a_phone_that_is_not_paired_is_noted_nowhere_and_that_is_no_error() {
    let fx = fixture();
    let (core, beside) = (core_on(&fx), core_on(&fx));
    let id = core.phone_app_add("Pixel", &PHONE).expect("pairs").id;
    core.phone_app_add("Tablet", &TABLET).expect("pairs");
    let host = host_key(&core);
    let direct = |key| core.phone_app_connected(&host, key, PhoneWay::Direct);
    direct(&PHONE).expect("notes");
    // By another Swarmed, so that the host goes on noting it until it finds out.
    beside.pairing_revoke(id).expect("revokes");
    let mut bus = core.subscribe();
    for key in [&PHONE, &STRANGER] {
        direct(key).expect("is no error");
        core.phone_app_disconnected(&host, key)
            .expect("is no error");
        core.phone_app_said(&host, key, "0.4.41", SPOKEN)
            .expect("is no error");
    }
    assert_eq!(told(&mut bus), Vec::<String>::new());
    assert_eq!(ways(&core), [None]);
    assert_eq!(said(&core), [None]);
    let asked = core.phone_caller(&host, &PHONE);
    assert_eq!(asked.expect("asks"), PhoneCaller::Revoked);

    // Paired again, it is a new device, and not connected until it is noted.
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    assert_eq!(ways(&core), [None; 2]);
}

/// What the app of each device on the list of `core` said of itself.
fn said(core: &Core) -> Vec<Option<PhoneAppSaid>> {
    let devices = core.paired_devices().expect("lists");
    devices.into_iter().map(|device| device.app).collect()
}

/// An app that said it is this `version`, with what has to be updated by its numbers.
fn app(version: &str, mark: Option<PhoneAppMark>) -> PhoneAppSaid {
    let version = version.to_string();
    PhoneAppSaid { version, mark }
}

#[test]
fn what_a_phone_app_says_it_is_stands_on_every_swarmeds_list_and_a_change_is_told_once() {
    let fx = fixture();
    let (core, beside) = (core_on(&fx), core_on(&fx));
    browser(&core, "Laptop");
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    core.phone_app_add("Tablet", &TABLET).expect("pairs");
    let host = host_key(&core);
    assert_eq!(said(&core), [None, None, None]);

    let mut bus = core.subscribe();
    let newest = SPOKEN[0];
    let nobody: [&str; 0] = [];
    for (version, speaks, mark) in [
        ("0.4.41", SPOKEN, None),
        ("0.4.42", SPOKEN, None),
        // Of today's numbers the next one and the one before are made up here.
        (
            "0.4.42",
            &[newest + 1, newest],
            Some(PhoneAppMark::HostBehind),
        ),
        ("0.4.40", &[0], Some(PhoneAppMark::AppTooOld)),
        ("0.9.0", &[newest + 2], Some(PhoneAppMark::HostTooOld)),
        // An app that names neither.
        ("", &[], Some(PhoneAppMark::AppTooOld)),
    ] {
        for heard in [&[DEVICES_CHANGED][..], &nobody] {
            core.phone_app_said(&host, &PHONE, version, speaks)
                .expect("notes");
            assert_eq!(told(&mut bus), heard, "{version} {speaks:?}");
            assert_eq!(said(&core), [None, Some(app(version, mark)), None]);
            assert_eq!(said(&beside), [None, Some(app(version, mark)), None]);
        }
    }

    // It stays once the phone has gone, and as it is paired again.
    core.phone_app_disconnected(&host, &PHONE).expect("notes");
    core.phone_app_add("Fold", &PHONE).expect("pairs");
    assert_eq!(said(&core)[1], Some(app("", Some(PhoneAppMark::AppTooOld))));
}

#[test]
fn of_what_a_phone_app_speaks_a_few_numbers_are_kept_and_never_what_follows_from_them() {
    let fx = fixture();
    let core = core_on(&fx);
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    let host = host_key(&core);
    let kept = |speaks: &[u32]| -> String {
        core.phone_app_said(&host, &PHONE, "0.4.41", speaks)
            .expect("notes");
        let sql = "SELECT app_speaks FROM phone_apps";
        db(&fx).query_row(sql, [], |row| row.get(0)).expect("reads")
    };
    assert_eq!(kept(&[]), "[]");
    assert_eq!(kept(&[1, 3, 2, 3]), "[3,2,1]");
    let many: Vec<u32> = (0..500).collect();
    assert_eq!(kept(&many), "[499,498,497,496,495,494,493,492]");
}

#[test]
fn numbers_that_cannot_be_read_count_as_never_heard_until_the_app_says_them_again() {
    let fx = fixture();
    let core = core_on(&fx);
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    let host = host_key(&core);
    let says = || {
        core.phone_app_said(&host, &PHONE, "0.4.41", SPOKEN)
            .expect("notes");
    };
    says();
    let sql = "UPDATE phone_apps SET app_speaks = 'one'";
    db(&fx).execute(sql, []).expect("sets");
    assert_eq!(said(&core), [None]);
    // The phone gets in all the same.
    assert!(core.phone_app(&host, &PHONE).expect("asks").is_some());
    says();
    assert_eq!(said(&core), [Some(app("0.4.41", None))]);
}

#[test]
fn no_two_devices_of_either_kind_ever_have_one_id() {
    let fx = fixture();
    let core = core_on(&fx);
    // The first of all is a phone, before `paired_devices` ever held a row.
    let phone = core.phone_app_add("Pixel", &PHONE).expect("pairs").id;
    let (token, laptop) = browser(&core, "Laptop");
    let tablet = core.phone_app_add("Tablet", &TABLET).expect("pairs").id;
    // The last one is revoked, and its id is not given again, by either kind.
    core.pairing_revoke(tablet).expect("revokes");
    // An older Swarmed on the same data, which knows nothing of phones, pairs a browser.
    db(&fx)
        .execute(
            "INSERT INTO paired_devices (name, token_hash, paired_at) VALUES ('Old', 'x', 1)",
            [],
        )
        .expect("pairs");
    let last = core.phone_app_add("Tablet", &TABLET).expect("pairs").id;

    let all = ids(&core);
    assert_eq!(all.len(), 4);
    assert!(all.is_sorted_by(|one, next| one < next), "{all:?}");
    assert!(!all.contains(&tablet), "{all:?}");
    assert_eq!((all[0], all[1], all[3]), (phone, laptop.id, last));
    // What an older Swarmed lists as browsers holds no phone.
    let browsers: i64 = db(&fx)
        .query_row("SELECT COUNT(*) FROM paired_devices", [], |row| row.get(0))
        .expect("counts");
    assert_eq!(browsers, 2);
    // Revoking one kind by its id leaves the other.
    core.pairing_revoke(phone).expect("revokes");
    assert!(core.paired_device(&token).is_some());
}

#[test]
fn deleting_the_host_key_takes_every_phone_off_the_list_and_leaves_browsers() {
    let fx = fixture();
    let core = core_on(&fx);
    let (token, laptop) = browser(&core, "Laptop");
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    let key = core.phone_host_key().expect("reads").expect("was made");
    let file = fx.paths.phone_host_key();
    let kept = std::fs::read(&file).expect("reads");

    std::fs::remove_file(&file).expect("deletes");
    // At once, before anything made a new one.
    assert_eq!(ids(&core), [laptop.id]);
    assert!(core.paired_device(&token).is_some());
    // Looking makes none.
    assert_eq!(core.phone_host_key().expect("reads"), None);

    // Put back before a new one was made, nothing was lost.
    std::fs::write(&file, &kept).expect("writes");
    assert_eq!(ids(&core).len(), 2);
    assert!(core.phone_app(&key, &PHONE).expect("asks").is_some());
    std::fs::remove_file(&file).expect("deletes");

    // A new one is another, and brings none of them back, in the store either.
    let new = core.phone_host_key_or_new().expect("makes one");
    assert_ne!(new, key);
    assert_eq!(ids(&core), [laptop.id]);
    assert_eq!(core.phone_app(&new, &PHONE).expect("asks"), None);
    let rows: i64 = db(&fx)
        .query_row("SELECT COUNT(*) FROM phone_apps", [], |row| row.get(0))
        .expect("counts");
    assert_eq!(rows, 0);
    let again = core.phone_app_add("Pixel", &PHONE).expect("pairs");
    assert_eq!(ids(&core), [laptop.id, again.id]);
}

/// "Not paired" is for good, so it is said only under the key that is there.
#[test]
fn whether_a_phone_is_paired_cannot_be_told_under_a_host_key_that_is_not_there() {
    let fx = fixture();
    let core = core_on(&fx);
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    let old = host_key(&core);
    let gone = |phone: &[u8; KEY_BYTES]| {
        let asked = core.phone_app(&old, phone);
        assert!(matches!(asked, Err(Error::HostKeyGone(_))), "{asked:?}");
    };
    let file = fx.paths.phone_host_key();
    let kept = std::fs::read(&file).expect("reads");

    std::fs::remove_file(&file).expect("deletes");
    gone(&PHONE);
    gone(&STRANGER);
    // Nor is it seen meanwhile.
    std::fs::write(&file, &kept).expect("puts it back");
    let devices = core.paired_devices().expect("lists");
    assert_eq!(devices[0].last_seen_at, None);
    assert!(core.phone_app(&old, &PHONE).expect("asks").is_some());
    assert_eq!(core.phone_app(&old, &STRANGER).expect("asks"), None);

    // Another in its place, with the phone paired under that one or not.
    std::fs::remove_file(&file).expect("deletes");
    let new = host_key(&core);
    gone(&PHONE);
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    gone(&PHONE);
    assert!(core.phone_app(&new, &PHONE).expect("asks").is_some());
}

#[test]
fn a_host_key_that_cannot_be_used_is_said_and_changes_nothing() {
    let fx = fixture();
    let core = core_on(&fx);
    core.arrive().expect("arrives");
    set(&core, true, true);
    let (_, laptop) = browser(&core, "Laptop");
    let phone = core.phone_app_add("Pixel", &PHONE).expect("pairs");
    let host = host_key(&core);
    let file = fx.paths.phone_host_key();
    let kept = std::fs::read(&file).expect("reads");
    std::fs::write(&file, &kept[..12]).expect("cuts it short");

    let unusable = |error: Error| {
        assert!(matches!(error, Error::HostKeyUnusable { .. }), "{error}");
        error.to_string()
    };
    let said = unusable(core.phone_host_key().expect_err("is said"));
    assert!(said.contains("32 bytes"), "{said}");
    // Never "not paired", no new key, and no phone paired under one.
    unusable(core.phone_app(&host, &PHONE).expect_err("cannot tell"));
    unusable(core.phone_host_key_or_new().expect_err("makes none"));
    unusable(core.phone_app_add("Tablet", &TABLET).expect_err("none"));
    unusable(core.phone_endpoint_wanted().expect_err("cannot tell"));
    assert_eq!(std::fs::read(&file).expect("reads"), kept[..12]);
    // The list stays as it was, so that browsers and phones can still be revoked.
    assert_eq!(ids(&core), [laptop.id, phone.id]);
    assert!(core.phone_app_shown());

    std::fs::write(&file, &kept).expect("puts it back");
    assert!(core.phone_app(&host, &PHONE).expect("asks").is_some());
    assert!(core.phone_endpoint_wanted().expect("asks"));
}

#[test]
fn of_two_swarmeds_that_need_a_host_key_at_once_both_have_the_same_one() {
    let fx = fixture();
    let cores = [core_on(&fx), core_on(&fx)];
    let start = std::sync::Barrier::new(2);
    let pair = |(core, key): (&Core, [u8; KEY_BYTES])| {
        start.wait();
        core.phone_app_add("Phone", &key).expect("pairs");
    };
    std::thread::scope(|scope| {
        let both = cores.iter().zip([PHONE, TABLET]);
        both.for_each(|one| drop(scope.spawn(move || pair(one))));
    });
    // Neither phone was paired under a key that lost.
    let host = host_key(&cores[0]);
    for core in &cores {
        assert!(core.phone_app(&host, &PHONE).expect("asks").is_some());
        assert!(core.phone_app(&host, &TABLET).expect("asks").is_some());
        assert_eq!(ids(core).len(), 2);
    }
}

#[test]
fn a_store_that_cannot_be_read_is_an_error_and_never_not_paired() {
    let fx = fixture();
    let core = core_on(&fx);
    core.arrive().expect("arrives");
    set(&core, true, true);
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    let host = host_key(&core);
    break_store(&fx);
    assert!(core.phone_app(&host, &PHONE).is_err());
    assert!(core.phone_app(&host, &STRANGER).is_err());
    assert!(core.phone_endpoint_wanted().is_err());
    assert!(core.paired_devices().is_err());
}

#[test]
fn the_way_in_is_wanted_only_with_both_settings_the_house_and_a_phone_or_a_code_that_waits() {
    for combination in 0..32_u8 {
        let on = |bit: u8| combination & (1 << bit) != 0;
        let (access, phone, house, paired, waits) = (on(0), on(1), on(2), on(3), on(4));
        let fx = fixture();
        let core = core_on(&fx);
        if house {
            core.arrive().expect("arrives");
        }
        set(&core, access, phone);
        // A browser is no phone.
        browser(&core, "Laptop");
        if paired {
            core.phone_app_add("Pixel", &PHONE).expect("pairs");
        }
        if waits {
            core.phone_pairing_start().expect("starts");
        }
        let said = format!(
            "access {access}, phone {phone}, house {house}, paired {paired}, a code waits {waits}"
        );
        let wanted = core.phone_endpoint_wanted().expect("asks");
        let somebody = paired || waits;
        assert_eq!(wanted, access && phone && house && somebody, "{said}");
        assert_eq!(core.phone_app_shown(), phone || paired, "{said}");
        // Asked, it makes no host key: only pairing a phone does.
        assert_eq!(fx.paths.phone_host_key().exists(), somebody, "{said}");
    }
}

#[test]
fn while_it_is_off_nothing_of_it_is_read() {
    let fx = fixture();
    let core = core_on(&fx);
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    core.phone_pairing_start().expect("starts");
    std::fs::write(fx.paths.phone_host_key(), "short").expect("cuts it short");
    break_store(&fx);
    set(&core, true, true);
    assert!(!core.phone_endpoint_wanted().expect("not the house"));
    core.arrive().expect("arrives");
    for (access, phone) in [(false, false), (true, false), (false, true)] {
        set(&core, access, phone);
        assert!(!core.phone_endpoint_wanted().expect("off"));
    }
    set(&core, true, true);
    assert!(core.phone_endpoint_wanted().is_err());
}

/// As for browsers: nobody can say that the user has it on.
#[test]
fn settings_that_cannot_be_read_are_off() {
    let fx = fixture();
    let core = core_on(&fx);
    core.arrive().expect("arrives");
    set(&core, true, true);
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    let file = fx.paths.settings();
    let kept = std::fs::read(&file).expect("reads");

    std::fs::write(&file, [0xff, 0xfe]).expect("writes");
    assert!(core.settings().is_err());
    assert!(!core.phone_endpoint_wanted().expect("is no error"));
    std::fs::write(&file, &kept).expect("puts it back");
    assert!(core.phone_endpoint_wanted().expect("asks"));
}

#[test]
fn the_phone_app_is_shown_while_it_is_on_or_paired_and_to_nobody_else() {
    let fx = fixture();
    let core = core_on(&fx);
    assert!(!core.phone_app_shown());
    // Remote access and its browsers are for everyone, and show nothing of it.
    set(&core, true, false);
    browser(&core, "Laptop");
    assert!(!core.phone_app_shown());
    set(&core, false, true);
    assert!(core.phone_app_shown());
    set(&core, false, false);
    let phone = core.phone_app_add("Pixel", &PHONE).expect("pairs");
    assert!(core.phone_app_shown());
    core.pairing_revoke(phone.id).expect("revokes");
    assert!(!core.phone_app_shown());
}

#[test]
fn how_the_way_in_stands_is_told_once_for_each_change() {
    let fx = fixture();
    let core = core_on(&fx);
    let mut bus = core.subscribe();
    assert_eq!(core.phone_connection(), PhoneConnection::Off);
    core.phone_connection_set(PhoneConnection::Off);
    assert_eq!(told(&mut bus), Vec::<String>::new());
    let none = |since: i64| PhoneConnection::NoRelay {
        since,
        why: "no answer".to_string(),
    };
    for now in [PhoneConnection::Connecting, none(5), none(6)] {
        core.phone_connection_set(now.clone());
        core.phone_connection_set(now.clone());
        assert_eq!(told(&mut bus), ["remote_access"], "{now:?}");
        assert_eq!(core.phone_connection(), now);
    }
    // The other server's problem is its own.
    assert_eq!(core.remote_serving(), swarmed_core::RemoteServing::Idle);
}

#[test]
fn the_relays_are_irohs_own_four_unless_the_user_names_others() {
    let fx = fixture();
    let core = core_on(&fx);
    let relays = core.phone_relays();
    assert_eq!(relays, PHONE_RELAYS);
    assert!(relays.iter().all(|relay| relay.starts_with("https://")));

    let named = |written: &str| {
        let file = fx.paths.settings();
        std::fs::write(file, format!("remote_relays = {written}\n")).expect("writes");
        (
            core.phone_relays(),
            core.config_problems().expect("reads").len(),
        )
    };
    // The one that cannot be used leaves the others in use.
    let (relays, problems) = named(
        r#"["https://b.example", "http://c.example", "https://A.example/", "https://b.example/"]"#,
    );
    assert_eq!(relays, ["https://b.example/", "https://a.example/"]);
    assert_eq!(problems, 1);
    assert_eq!(named("[]"), (PHONE_RELAYS.map(String::from).to_vec(), 0));
    // The default ones never stand in for a list of which nothing can be used.
    for unusable in [r#"["http://c.example"]"#, "[7]"] {
        assert_eq!(named(unusable), (Vec::new(), 2), "{unusable}");
    }
    // Nor for what is no list, a single good address among it.
    for no_list in [
        r#""https://b.example""#,
        "7",
        r#"{ at = "https://b.example" }"#,
    ] {
        assert_eq!(named(no_list), (Vec::new(), 1), "{no_list}");
    }
    // Nor for one that nobody can read.
    std::fs::remove_file(fx.paths.settings()).expect("removes");
    std::fs::create_dir(fx.paths.settings()).expect("makes");
    assert_eq!(core.phone_relays(), Vec::<String>::new());
}

/// How long `core` takes to leave.
async fn left(core: &Core) -> Duration {
    let began = Instant::now();
    core.leave().await;
    began.elapsed()
}

/// Longer than leaving ever takes here but for the phones, also on a busy computer.
const LONG: Duration = Duration::from_secs(30);

#[tokio::test(flavor = "multi_thread")]
async fn leaving_waits_a_second_for_the_phones_at_most_and_only_while_an_endpoint_is_open() {
    let second = Duration::from_secs(1);
    // The quickest of a few, since a busy computer takes its time for the rest of leaving.
    let mut quickest = LONG;
    for _ in 0..5 {
        let fx = fixture();
        quickest = quickest.min(left(&core_on(&fx)).await);
        // One that was closed again is none either.
        let core = core_on(&fx);
        assert!(core.phone_endpoint_opens());
        core.phones_told();
        quickest = quickest.min(left(&core).await);
    }
    assert!(quickest < second, "{quickest:?}");

    // One that is open and never says a word, whatever the way in is said to stand at.
    let fx = fixture();
    let core = core_on(&fx);
    assert!(core.phone_endpoint_opens());
    core.phone_connection_set(PhoneConnection::HostKey("it is gone".to_string()));
    let took = left(&core).await;
    assert!(second <= took && took < LONG, "{took:?}");
}

/// What the endpoint does once it is `leaving`, and when it was done.
async fn tells_its_phones(leaving: impl Future<Output = ()>, core: Arc<Core>) -> Instant {
    leaving.await;
    // The phones are told, which takes a moment.
    tokio::time::sleep(Duration::from_millis(50)).await;
    let told_by = Instant::now();
    core.phones_told();
    told_by
}

#[tokio::test(flavor = "multi_thread")]
async fn a_swarmed_that_leaves_has_its_phones_told_first_and_opens_nothing_any_more() {
    let fx = fixture();
    let core = Arc::new(core_on(&fx));
    core.arrive().expect("arrives");
    set(&core, true, true);
    core.phone_app_add("Pixel", &PHONE).expect("pairs");
    assert!(core.phone_endpoint_wanted().expect("asks"));
    assert!(core.phone_endpoint_opens());

    let endpoint = tokio::spawn(tells_its_phones(core.phones_leaving(), Arc::clone(&core)));
    // Nobody is told of it before.
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!endpoint.is_finished());
    core.leave().await;
    let left_by = Instant::now();
    assert!(endpoint.await.expect("was told") <= left_by);

    // One who asks late hears it too, and nothing opens for phones from now on.
    core.phones_leaving().await;
    assert!(!core.phone_endpoint_opens());
    assert!(!core.phone_endpoint_wanted().expect("asks"));
}

/// Whoever waits for it does not keep the core, and is not left waiting for good.
#[tokio::test]
async fn waiting_for_a_swarmed_to_leave_ends_with_the_core() {
    let fx = fixture();
    let core = core_on(&fx);
    let leaving = core.phones_leaving();
    drop(core);
    tokio::time::timeout(LONG, leaving).await.expect("ends");
}
