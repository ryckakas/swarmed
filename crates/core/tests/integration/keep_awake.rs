//! Keeping the Mac awake (`keep_awake.rs`), for the phone app and for as long as Swarmed runs: when
//! it runs, with what, and what ends it.
//!
//! **Nothing here keeps the machine awake.** Every core has a stand-in for macOS's `caffeinate`
//! before a setting is turned on: a script that notes how it was started and lives only as long
//! as the process named after `-w`, as the real one does.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use swarmed_core::agent::FakeBackend;
use swarmed_core::{Core, KEY_BYTES};

use crate::common::{Fixture, executable, fixture};

/// The keys of two phones, made up.
const PHONE: [u8; KEY_BYTES] = [1; KEY_BYTES];
const TABLET: [u8; KEY_BYTES] = [2; KEY_BYTES];

/// Longer than a script takes to start: the whole suite runs at once.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// Notes its process id and each argument, with a line for its end, then lives as long as the
/// process its third argument names.
const STAND_IN: &str = "#!/bin/sh\n\
    printf '%s\\n' \"$$\" \"$@\" . >> \"$0.noted\"\n\
    while kill -0 \"$3\" 2>/dev/null; do sleep 0.2; done\n";

/// What stands in for `caffeinate`, for the cores of one data directory.
struct StandIn(PathBuf);

impl StandIn {
    fn beside(fx: &Fixture) -> Self {
        let program = fx.repo.with_file_name("stand-in");
        executable(&program, STAND_IN);
        Self(program)
    }

    /// The ids of those that run now. A process has its program's name by the time it was started,
    /// so one started by a look is among them as soon as the look is over.
    ///
    /// Only this process's own children are: the script forks for each `sleep`, and until that is
    /// one, the fork is listed with the script's name and arguments too.
    fn running(&self) -> Vec<u32> {
        let listed = Command::new("ps")
            .args(["-A", "-ww", "-o", "ppid=,pid=,args="])
            .output()
            .expect("ps runs");
        let (program, own) = (self.0.to_str().expect("UTF-8"), std::process::id());
        String::from_utf8_lossy(&listed.stdout)
            .lines()
            .filter(|line| line.contains(program))
            .filter_map(|line| {
                let mut ids = line.split_whitespace().map(str::parse::<u32>);
                let (parent, id) = (ids.next()?.ok()?, ids.next()?.ok()?);
                (parent == own).then_some(id)
            })
            .collect()
    }

    /// The one that runs, of which there has to be one.
    #[track_caller]
    fn only(&self) -> u32 {
        let running = self.running();
        assert_eq!(running.len(), 1, "{running:?}");
        running[0]
    }

    /// Holds that none runs.
    #[track_caller]
    fn none(&self) {
        let running = self.running();
        assert!(running.is_empty(), "{running:?}");
    }

    /// How each was started that noted it: its process id, then its arguments.
    fn noted(&self) -> Vec<Vec<String>> {
        let noted = std::fs::read_to_string(noted_by(&self.0)).unwrap_or_default();
        let lines: Vec<String> = noted.lines().map(str::to_owned).collect();
        let whole = lines.split_inclusive(|line| line == ".");
        whole
            .filter_map(|one| Some(one.strip_suffix(&[".".to_owned()])?.to_vec()))
            .collect()
    }

    /// Holds that one runs, and that it was started with `flag`, to end with this process, and with
    /// nothing else.
    #[track_caller]
    fn only_with(&self, flag: &str) {
        let (running, own) = (self.only().to_string(), std::process::id().to_string());
        let enough = Instant::now() + WAIT_LIMIT;
        let how = || {
            let mut noted = self.noted().into_iter();
            noted.find(|one| one.first() == Some(&running))
        };
        while how().is_none() {
            assert!(Instant::now() < enough, "it never noted how it was started");
            std::thread::sleep(Duration::from_millis(20));
        }
        let started = [running.as_str(), flag, "-w", &own].map(str::to_owned);
        assert_eq!(how(), Some(started.to_vec()));
    }
}

fn noted_by(program: &Path) -> PathBuf {
    program.with_extension("noted")
}

/// A core on the data of `fx`, with the stand-in: called twice, two Swarmeds on one data directory.
fn core_on(fx: &Fixture, stand_in: &StandIn) -> Core {
    let backend = Arc::new(FakeBackend::default());
    let mut core = Core::with_backend(fx.paths.clone(), backend).expect("opens");
    core.set_keep_awake_program(stand_in.0.clone());
    core.set_stays();
    core
}

/// Turns the three settings that decide for the phone app to `access`, `phone` and `awake`.
fn set(core: &Core, access: bool, phone: bool, awake: bool) {
    let mut settings = core.settings().expect("reads");
    settings.remote_access = access;
    settings.remote_phone = phone;
    settings.remote_keep_awake = awake;
    core.set_settings(&settings).expect("saves");
}

/// Turns the setting that keeps the Mac awake for as long as Swarmed runs to `on`.
fn set_while_running(core: &Core, on: bool) {
    let mut settings = core.settings().expect("reads");
    settings.keep_awake = on;
    core.set_settings(&settings).expect("saves");
}

/// A Swarmed that keeps house with all of the phone app's on and a phone paired, whose Mac is kept
/// awake, and the phone's id.
fn kept_awake(fx: &Fixture, stand_in: &StandIn) -> (Core, i64) {
    let core = core_on(fx, stand_in);
    core.arrive().expect("arrives");
    set(&core, true, true, true);
    let phone = core.phone_app_add("Phone", &PHONE).expect("pairs");
    core.keep_awake_look();
    stand_in.only();
    (core, phone.id)
}

#[test]
fn it_runs_only_with_every_setting_on_the_house_here_and_a_phone_paired() {
    for (house, paired) in [(false, false), (false, true), (true, false), (true, true)] {
        let fx = fixture();
        let stand_in = StandIn::beside(&fx);
        let core = core_on(&fx, &stand_in);
        if house {
            core.arrive().expect("arrives");
        }
        if paired {
            core.phone_app_add("Phone", &PHONE).expect("pairs");
        }
        for on in 0..8_u8 {
            let [access, phone, awake] = [1, 2, 4].map(|setting| on & setting != 0);
            set(&core, access, phone, awake);
            core.keep_awake_look();
            let running = stand_in.running();
            let all = house && paired && access && phone && awake;
            let which = format!("house {house}, paired {paired}, settings {on:03b}");
            assert_eq!(running.len(), usize::from(all), "{which}");
            // Looked at again, it is the same one.
            core.keep_awake_look();
            assert_eq!(stand_in.running(), running, "{which}");
        }
    }
}

/// `-s` counts only on the power adapter, and nothing else asks for it: with these arguments and no
/// others, the Mac sleeps as ever on battery, and its display does everywhere.
#[test]
fn it_is_started_for_the_power_adapter_alone_and_until_this_process_ends() {
    let fx = fixture();
    let stand_in = StandIn::beside(&fx);
    let (_core, _) = kept_awake(&fx, &stand_in);
    stand_in.only_with("-s");
}

/// `-i` holds on battery too, and `-s` all that the phone app's does.
#[test]
fn while_swarmed_runs_it_needs_the_house_alone_and_holds_on_battery_too() {
    let fx = fixture();
    let stand_in = StandIn::beside(&fx);
    let core = core_on(&fx, &stand_in);
    set_while_running(&core, true);
    core.keep_awake_look();
    stand_in.none();

    // Nothing of remote access is on, and nothing is paired.
    core.arrive().expect("arrives");
    core.keep_awake_look();
    stand_in.only_with("-is");
    let first = stand_in.only();
    core.keep_awake_look();
    assert_eq!(stand_in.only(), first);

    set_while_running(&core, false);
    core.keep_awake_look();
    stand_in.none();
}

#[test]
fn both_settings_have_one_process_which_holds_as_much_as_either_asks() {
    let fx = fixture();
    let stand_in = StandIn::beside(&fx);
    let (core, phone) = kept_awake(&fx, &stand_in);
    set_while_running(&core, true);
    core.keep_awake_look();
    stand_in.only_with("-is");
    set_while_running(&core, false);
    core.keep_awake_look();
    stand_in.only_with("-s");

    // The last phone gone, it goes on for the other alone.
    set_while_running(&core, true);
    core.keep_awake_look();
    let both = stand_in.only();
    core.pairing_revoke(phone).expect("revokes");
    core.keep_awake_look();
    assert_eq!(stand_in.only(), both);
    set_while_running(&core, false);
    core.keep_awake_look();
    stand_in.none();
}

#[test]
fn neither_a_paired_browser_nor_a_code_that_waits_is_a_phone() {
    let fx = fixture();
    let stand_in = StandIn::beside(&fx);
    let core = core_on(&fx, &stand_in);
    core.arrive().expect("arrives");
    set(&core, true, true, true);
    let start = core.pairing_start().expect("starts");
    core.pairing_redeem(&start.code, "Browser").expect("pairs");
    core.phone_pairing_start().expect("starts");
    // The way in is open for whoever has the code, and the Mac may sleep all the same.
    assert!(core.phone_endpoint_wanted().expect("tells"));
    core.keep_awake_look();
    stand_in.none();
}

#[test]
fn each_setting_turned_off_ends_it_and_on_again_it_starts_at_once() {
    let fx = fixture();
    let stand_in = StandIn::beside(&fx);
    let (core, _) = kept_awake(&fx, &stand_in);
    for (access, phone, awake) in [
        (false, true, true),
        (true, false, true),
        (true, true, false),
    ] {
        let before = stand_in.only();
        set(&core, access, phone, awake);
        core.keep_awake_look();
        stand_in.none();
        set(&core, true, true, true);
        core.keep_awake_look();
        assert_ne!(stand_in.only(), before);
    }
    // Settings that cannot be read are off.
    std::fs::write(fx.paths.settings(), [0xff, 0xfe]).expect("writes");
    core.keep_awake_look();
    stand_in.none();
}

#[test]
fn it_ends_with_the_last_phone_here_or_elsewhere_and_not_before() {
    let fx = fixture();
    let stand_in = StandIn::beside(&fx);
    let (core, phone) = kept_awake(&fx, &stand_in);
    let first = stand_in.only();
    let tablet = core.phone_app_add("Tablet", &TABLET).expect("pairs").id;
    core.pairing_revoke(phone).expect("revokes");
    core.keep_awake_look();
    assert_eq!(stand_in.only(), first);
    core.pairing_revoke(tablet).expect("revokes");
    core.keep_awake_look();
    stand_in.none();

    // By another Swarmed on the same data, as the command line is.
    let phone = core.phone_app_add("Phone", &PHONE).expect("pairs").id;
    core.keep_awake_look();
    stand_in.only();
    let beside = core_on(&fx, &stand_in);
    beside.pairing_revoke(phone).expect("revokes");
    core.keep_awake_look();
    stand_in.none();
}

#[test]
fn a_deleted_host_key_ends_it_and_what_cannot_be_read_does_not_at_once() {
    let fx = fixture();
    let stand_in = StandIn::beside(&fx);
    let (core, _) = kept_awake(&fx, &stand_in);
    let first = stand_in.only();
    let (key, aside) = (
        fx.paths.phone_host_key(),
        fx.repo.with_file_name("aside.key"),
    );
    std::fs::copy(&key, &aside).expect("keeps it");

    // A key that is none, then a damaged store.
    std::fs::write(&key, "no key").expect("writes");
    core.keep_awake_look();
    assert_eq!(stand_in.only(), first);
    std::fs::copy(&aside, &key).expect("puts it back");
    let store = rusqlite::Connection::open(fx.paths.db_file()).expect("opens");
    let rename = |from: &str, to: &str| {
        let sql = format!("ALTER TABLE {from} RENAME TO {to}");
        store.execute_batch(&sql).expect("renames");
    };
    rename("phone_apps", "phone_apps_gone");
    core.keep_awake_look();
    assert_eq!(stand_in.only(), first);
    rename("phone_apps_gone", "phone_apps");
    core.keep_awake_look();
    assert_eq!(stand_in.only(), first);

    std::fs::remove_file(&key).expect("deletes");
    core.keep_awake_look();
    stand_in.none();
    // Put back, it brings the phone back.
    std::fs::copy(&aside, &key).expect("puts it back");
    core.keep_awake_look();
    stand_in.only();
}

#[tokio::test]
async fn of_two_swarmeds_only_the_house_keeps_awake_and_never_both() {
    let fx = fixture();
    let stand_in = StandIn::beside(&fx);
    let (house, _) = kept_awake(&fx, &stand_in);
    let first = stand_in.only();
    let next = core_on(&fx, &stand_in);
    next.arrive().expect("arrives second");
    next.keep_awake_look();
    assert_eq!(stand_in.only(), first);

    // Quitting ends it, and a look that comes while it still quits starts none.
    house.leave().await;
    stand_in.none();
    house.keep_awake_look();
    stand_in.none();
    // Until its process has gone the house is not free.
    next.notice_others().expect("looks");
    next.keep_awake_look();
    stand_in.none();

    drop(house);
    next.notice_others().expect("takes the house");
    next.keep_awake_look();
    assert_ne!(stand_in.only(), first);
}

#[test]
fn one_whose_core_goes_without_leaving_goes_with_it() {
    let fx = fixture();
    let stand_in = StandIn::beside(&fx);
    let (core, _) = kept_awake(&fx, &stand_in);
    drop(core);
    stand_in.none();
}
