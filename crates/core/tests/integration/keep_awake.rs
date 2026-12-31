//! Keeping the Mac awake (`keep_awake.rs`), for the phone app, for as long as Swarmed runs and
//! while there is work: when it runs, with what, and what ends it.
//!
//! **Nothing here keeps the machine awake.** Every core has a stand-in for macOS's `caffeinate`
//! before a setting is turned on: a script that notes how it was started and lives only as long
//! as the process named after `-w`, as the real one does.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use swarmed_core::agent::{Auth, FakeBackend};
use swarmed_core::{
    Attached, Core, KEY_BYTES, NewTaskOptions, Session, SessionOptions, SessionStatus, hooks,
};

use crate::common::{Fixture, executable, fixture, write_config};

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

/// An hour, for how long the Mac is kept awake once nothing works any more.
const HOUR: u64 = 60 * 60;

/// Two Swarmeds on one data directory, which has the repository `demo` with its task `one`. The
/// first keeps house. The setting that keeps the Mac awake while there is work is on.
struct Working {
    house: Arc<Core>,
    beside: Arc<Core>,
    stand_in: StandIn,
    start: Instant,
    fx: Fixture,
}

impl Working {
    async fn new() -> Self {
        Self::with_config("").await
    }

    /// With `config` as that of the repository, once its task is made.
    async fn with_config(config: &str) -> Self {
        let fx = fixture();
        let stand_in = StandIn::beside(&fx);
        let house = core_on(&fx, &stand_in);
        house.project_add(&fx.repo, None).await.expect("adds");
        let options = NewTaskOptions::default();
        let made = house.task_new("demo", "one", options, &hooks::discard);
        made.await.expect("makes the task");
        write_config(&fx, config);
        house.arrive().expect("arrives");
        let beside = core_on(&fx, &stand_in);
        beside.arrive().expect("arrives second");
        set_while_working(&house, true);
        Self {
            house: Arc::new(house),
            beside: Arc::new(beside),
            stand_in,
            start: Instant::now(),
            fx,
        }
    }

    /// Has the house look `seconds` after the start, and says whether the Mac is awake then.
    fn awake_at(&self, seconds: u64) -> bool {
        let now = self.start + Duration::from_secs(seconds);
        self.house.keep_awake_look_at(now);
        !self.stand_in.running().is_empty()
    }

    fn session(&self) -> Session {
        let options = SessionOptions::default();
        self.house
            .session_new("demo", "one", &options)
            .expect("makes a session")
    }

    fn worktree(&self) -> PathBuf {
        let (_, task) = self.house.task("demo", "one").expect("there");
        task.worktree_path
    }

    fn store(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.fx.paths.db_file()).expect("opens")
    }
}

/// Turns the setting that keeps the Mac awake while there is work to `on`.
fn set_while_working(core: &Core, on: bool) {
    let mut settings = core.settings().expect("reads");
    settings.keep_awake_while_working = on;
    core.set_settings(&settings).expect("saves");
}

/// Waits until `check` holds.
async fn soon(what: &str, mut check: impl FnMut() -> bool) {
    let enough = Instant::now() + WAIT_LIMIT;
    while !check() {
        assert!(Instant::now() < enough, "{what} never came to pass");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Sends `message` to session `id`, whose agent `core` runs, and waits until its row stands so.
async fn brought(core: &Core, id: i64, message: &str, stands: impl Fn(&Session) -> bool) {
    let attached = Attached::default();
    core.session_message(id, message, &attached, Auth::Subscription)
        .expect("sends");
    soon(message, || stands(&core.session(id).expect("reads"))).await;
}

/// Has session `id`'s agent work until [`stops_working`].
async fn works(core: &Core, id: i64) {
    brought(core, id, "slow", |session| {
        session.status == SessionStatus::Working
    })
    .await;
}

async fn stops_working(core: &Core, id: i64) {
    core.session_interrupt(id).expect("interrupts");
    let idle = || core.session(id).expect("reads").status == SessionStatus::Idle;
    soon("the end of the turn", idle).await;
}

#[tokio::test]
async fn while_there_is_work_it_is_kept_awake_on_battery_too_and_for_an_hour_after() {
    let all = Working::new().await;
    let id = all.session().id;
    assert!(!all.awake_at(0), "nothing worked yet");

    works(&all.house, id).await;
    assert!(all.awake_at(10));
    all.stand_in.only_with("-is");
    let first = all.stand_in.only();
    assert!(all.awake_at(10 + 5 * HOUR), "for as long as it works");
    stops_working(&all.house, id).await;
    assert!(all.awake_at(10 + 6 * HOUR - 1));
    assert_eq!(all.stand_in.only(), first);
    assert!(!all.awake_at(10 + 6 * HOUR));
    assert!(!all.awake_at(9 * HOUR));

    // Something starts after the hour, and something else within the next one, which begins anew.
    works(&all.house, id).await;
    assert!(all.awake_at(10 * HOUR));
    stops_working(&all.house, id).await;
    assert!(all.awake_at(10 * HOUR + 3000));
    works(&all.house, id).await;
    assert!(all.awake_at(10 * HOUR + 3500));
    stops_working(&all.house, id).await;
    assert!(all.awake_at(11 * HOUR + 3499));
    assert!(!all.awake_at(11 * HOUR + 3500));
}

/// Whether a session waits for a decision.
fn waits(session: &Session) -> bool {
    session.status == SessionStatus::Waiting
}

#[tokio::test]
async fn a_command_left_running_has_the_hour_and_a_sub_agent_left_running_is_work() {
    let all = Working::new().await;
    let id = all.session().id;
    works(&all.house, id).await;
    assert!(all.awake_at(0));
    stops_working(&all.house, id).await;
    let idle = |session: &Session| session.status == SessionStatus::Idle;
    brought(&all.house, id, "background bash", |session| {
        idle(session) && session.background.commands == 1
    })
    .await;
    assert!(all.awake_at(HOUR - 1));
    assert!(!all.awake_at(HOUR), "whatever the command is");

    // Also while the session that left the sub-agent waits for the user.
    let left = all.session().id;
    brought(&all.house, left, "background agent left", |session| {
        idle(session) && session.background.agents == 1
    })
    .await;
    assert!(all.awake_at(2 * HOUR));
    brought(&all.house, left, "run: ls", waits).await;
    assert!(all.awake_at(4 * HOUR));

    // It goes with its agent, and closing the session is one way to end that.
    all.house.session_close(left, false).expect("closes");
    assert!(!all.awake_at(5 * HOUR));
}

#[tokio::test]
async fn a_session_that_waits_for_the_user_is_no_work_also_through_an_architect() {
    let all = Working::new().await;
    let (architect, worker) = (all.session().id, all.session().id);
    brought(&all.house, architect, "run: ls", waits).await;
    assert!(!all.awake_at(0));

    brought(&all.house, worker, "run: ls", waits).await;
    let put = "UPDATE sessions SET waits_on = ?1 WHERE id = ?2";
    let put = all.store().execute(put, [architect, worker]);
    assert_eq!(put.expect("writes"), 1);
    let runs = all.house.inbox().expect("reads").runs;
    assert_eq!(runs.len(), 1, "for the user the worker goes on");
    assert!(!all.awake_at(10));

    // While the architect works on its answer, that is the work.
    stops_working(&all.house, architect).await;
    works(&all.house, architect).await;
    assert!(all.awake_at(20));
    assert!(waits(&all.house.session(worker).expect("reads")));
}

#[tokio::test]
async fn work_counts_whoever_runs_it_and_a_row_left_at_work_by_a_dead_swarmed_does_not() {
    let all = Working::new().await;
    let id = all.session().id;
    let says_working = "UPDATE sessions SET status = 'working'";
    all.store().execute(says_working, []).expect("writes");
    let runs = all.house.inbox().expect("reads").runs;
    assert_eq!(runs.len(), 1, "its row says that it works");
    assert!(!all.awake_at(0), "and no process runs its agent");

    all.house.sessions_settle().expect("settles");
    works(&all.beside, id).await;
    assert!(all.awake_at(10));
    stops_working(&all.beside, id).await;
    assert!(!all.awake_at(10 + HOUR));
}

/// A hook that waits for a file called `go` in the worktree.
const WAITS_FOR_GO: &str = "touch begun; while [ ! -f go ]; do sleep 0.05; done; rm go begun";

/// Waits until a hook of [`WAITS_FOR_GO`] in `worktree` runs.
async fn begun(worktree: &Path) {
    soon("the hook", || worktree.join("begun").exists()).await;
}

async fn sets_up(core: Arc<Core>) {
    let again = core.task_setup("demo", "one", None, &hooks::discard);
    again.await.expect("sets it up");
}

#[tokio::test]
async fn a_tasks_setup_is_work_here_and_in_another_swarmed() {
    let all = Working::with_config(&format!("[hooks]\nsetup = '{WAITS_FOR_GO}'\n")).await;
    let worktree = all.worktree();
    for (at, runner) in [(0, &all.house), (3 * HOUR, &all.beside)] {
        assert!(!all.awake_at(at));
        let setting_up = tokio::spawn(sets_up(Arc::clone(runner)));
        begun(&worktree).await;
        assert!(all.awake_at(at + 10));
        std::fs::write(worktree.join("go"), "").expect("writes");
        setting_up.await.expect("ends");
        assert!(all.awake_at(at + 9 + HOUR));
        assert!(!all.awake_at(at + 10 + HOUR));
    }
}

#[tokio::test]
async fn a_hook_that_a_commit_waits_for_is_work() {
    let all = Working::with_config(&format!("[hooks]\ncommit = '{WAITS_FOR_GO}'\n")).await;
    let worktree = all.worktree();
    std::fs::write(worktree.join("new.txt"), "new\n").expect("writes");
    let core = Arc::clone(&all.house);
    let committing = tokio::spawn(async move {
        let commit = core.task_commit("demo", "one", "feat: new", false, &hooks::discard);
        commit.await.expect("commits");
    });
    begun(&worktree).await;
    assert!(all.awake_at(0));
    std::fs::write(worktree.join("go"), "").expect("writes");
    committing.await.expect("ends");
    assert!(!all.awake_at(HOUR));
}

#[tokio::test]
async fn whoever_takes_the_house_goes_on_with_the_hour_and_one_that_starts_anew_has_none() {
    let all = Working::new().await;
    let id = all.session().id;
    works(&all.house, id).await;
    assert!(all.awake_at(0));
    let first = all.stand_in.only();
    let later = |seconds| all.start + Duration::from_secs(seconds);
    // The one beside sees the work too, and starts nothing while the house is not its own.
    all.beside.keep_awake_look_at(later(10));
    assert_eq!(all.stand_in.only(), first);
    stops_working(&all.house, id).await;
    all.house.leave().await;
    all.stand_in.none();
    let Working {
        house,
        beside,
        stand_in,
        start,
        fx,
    } = all;
    drop(house);
    // The house is free once its process has let go of the lock, which a program that another test
    // is just starting can hold for a moment longer.
    soon("the house", || {
        beside.notice_others().expect("looks");
        beside.house_here()
    })
    .await;
    beside.keep_awake_look_at(start + Duration::from_secs(9 + HOUR));
    stand_in.only();
    beside.keep_awake_look_at(start + Duration::from_secs(10 + HOUR));
    stand_in.none();

    works(&beside, id).await;
    let now = start + Duration::from_secs(3 * HOUR);
    beside.keep_awake_look_at(now);
    stand_in.only();
    stops_working(&beside, id).await;
    beside.leave().await;
    drop(beside);
    let anew = core_on(&fx, &stand_in);
    soon("the house", || {
        anew.arrive().expect("arrives");
        anew.house_here()
    })
    .await;
    anew.keep_awake_look_at(now + Duration::from_secs(10));
    stand_in.none();
}

#[tokio::test]
async fn a_store_that_cannot_be_read_neither_begins_nor_ends_the_hour_and_does_not_hold_for_good() {
    let all = Working::new().await;
    let id = all.session().id;
    let renamed = |from: &str, to: &str| {
        let sql = format!("ALTER TABLE {from} RENAME TO {to}");
        all.store().execute_batch(&sql).expect("renames");
    };
    let broken = || renamed("sessions", "sessions_gone");
    let mended = || renamed("sessions_gone", "sessions");
    broken();
    assert!(!all.awake_at(0), "it is no yes");
    mended();
    works(&all.house, id).await;
    assert!(all.awake_at(10));
    stops_working(&all.house, id).await;

    broken();
    assert!(all.awake_at(9 + HOUR));
    // From here on it would take an answer, which is waited for as for the phone app's.
    assert!(all.awake_at(10 + HOUR));
    assert!(all.awake_at(69 + HOUR));
    assert!(!all.awake_at(70 + HOUR));
    mended();
    assert!(!all.awake_at(80 + HOUR));
}

#[tokio::test]
async fn while_there_is_work_goes_beside_the_other_two_with_one_process_for_all() {
    let all = Working::new().await;
    let id = all.session().id;
    set(&all.house, true, true, true);
    all.house.phone_app_add("Phone", &PHONE).expect("pairs");
    assert!(all.awake_at(0));
    all.stand_in.only_with("-s");
    works(&all.house, id).await;
    assert!(all.awake_at(10));
    all.stand_in.only_with("-is");
    stops_working(&all.house, id).await;
    assert!(all.awake_at(10 + HOUR));
    all.stand_in.only_with("-s");

    // For as long as Swarmed runs holds whether anything works or not.
    set(&all.house, false, false, false);
    set_while_running(&all.house, true);
    assert!(all.awake_at(5 * HOUR));
    all.stand_in.only_with("-is");
    set_while_running(&all.house, false);
    assert!(!all.awake_at(5 * HOUR + 10));

    // Turned off it ends at once, and turned on again it knows of no work before that.
    works(&all.house, id).await;
    assert!(all.awake_at(6 * HOUR));
    set_while_working(&all.house, false);
    assert!(!all.awake_at(6 * HOUR + 10));
    stops_working(&all.house, id).await;
    set_while_working(&all.house, true);
    assert!(!all.awake_at(6 * HOUR + 20));
}
