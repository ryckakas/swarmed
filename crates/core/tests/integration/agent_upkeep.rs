//! The agents kept up to date by themselves, on a machine of stand-ins: Cursor, which updates
//! itself, and Codex, which a stand-in for Homebrew updates. No real updater, Homebrew or network
//! is ever used, and time goes by in the database.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use swarmed_core::agent::{Auth, FakeBackend, ModelsAsking, ModelsOffered};
use swarmed_core::{
    AgentUpkeep, CLAUDE, Core, Error, ModelInfo, ModelList, NewTaskOptions, Session,
    SessionOptions, Settings, UpdateMethod, UpkeepHeld, UpkeepOutcome, UpkeepWhy, hooks,
};

use crate::common::{self, executable, fixture};

const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;

/// Homebrew's answer when it has Codex's adapter newer, with what it says of a pin.
fn newer_codex(pin: &str) -> String {
    format!(
        r#"{{"formulae":[{{"name":"codex-acp","installed_versions":["2.7.0"],"current_version":"2.8.0",{pin}}}],"casks":[]}}"#
    )
}

/// Pinned at another version than the one installed, so that the two are told apart.
const PINNED: &str = r#""pinned":true,"pinned_version":"2.6.0""#;
const NOT_PINNED: &str = r#""pinned":false,"pinned_version":null"#;

/// A machine whose programs all write what they are run with to one log.
struct Machine {
    fx: common::Fixture,
    root: PathBuf,
}

impl Machine {
    /// One with nothing on it.
    fn empty() -> Self {
        let fx = fixture();
        let root = fx.repo.parent().expect("a folder").join("machine");
        std::fs::create_dir_all(root.join("home/.local/bin")).expect("test setup");
        std::fs::create_dir_all(root.join("brew/bin")).expect("test setup");
        Self { fx, root }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    fn write(&self, path: &str, text: &str) {
        std::fs::write(self.at(path), text).expect("test setup");
    }

    fn link(&self, path: &str, to: &str) {
        std::os::unix::fs::symlink(self.at(to), self.at(path)).expect("test setup");
    }

    /// Cursor, installed as its own installer does. It updates itself to the version in the file
    /// `newest`, fails with what is in `broken`, and lists the models in `models`.
    fn with_cursor(self) -> Self {
        let folder = "home/.local/share/cursor-agent/versions/1.0";
        std::fs::create_dir_all(self.at(folder)).expect("test setup");
        let program = format!("{folder}/cursor-agent");
        let script = r#"#!/bin/sh
root='ROOT'
echo "cursor $*" >>"$root/log"
case "$1" in
update)
    [ -e "$root/hold" ] && sleep 60
    [ -e "$root/broken" ] && { cat "$root/broken"; exit 1; }
    versions="$root/home/.local/share/cursor-agent/versions"
    newest=$(cat "$root/newest")
    [ -e "$versions/$newest" ] && exit 0
    mkdir -p "$versions/$newest"
    cp "$0" "$versions/$newest/cursor-agent"
    ln -sfn "$versions/$newest/cursor-agent" "$root/home/.local/bin/cursor-agent"
    ;;
*)
    read -r greeting
    echo '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"authMethods":[{"id":"cursor_login"}]}}'
    read -r request
    case "$request" in *'"method":"cursor/list_available_models"'*) ;; *) exit 1 ;; esac
    models=$(cat "$root/models")
    echo '{"jsonrpc":"2.0","id":2,"result":{"models":['"$models"']}}'
    ;;
esac
"#;
        executable(&self.at(&program), &self.rooted(script));
        self.link("home/.local/bin/cursor-agent", &program);
        self.write("newest", "1.1");
        self.offers(&["auto", "gpt"]);
        self
    }

    /// Grok Build, installed as its own installer does. Its path says no version, and to whatever it
    /// is run with it answers `answer`.
    fn with_grok(self, answer: &str) -> Self {
        std::fs::create_dir_all(self.at("home/.grok/downloads")).expect("test setup");
        let program = "home/.grok/downloads/grok-here";
        let script = format!("#!/bin/sh\necho \"grok $*\" >>'ROOT/log'\necho '{answer}'\n");
        executable(&self.at(program), &self.rooted(&script));
        self.link("home/.local/bin/grok", program);
        self
    }

    /// Codex's adapter 2.7.0, installed by a Homebrew that has 2.8.0 while the file `outdated` is
    /// there, which is its answer. It upgrades once the file `hold` is gone, and logs that as
    /// `alone` where it is not to update itself first. Of the other commands it does not say so:
    /// Swarmed leaves that as it is set outside, which on a machine of GitHub's it is.
    fn with_codex(self) -> Self {
        std::fs::create_dir_all(self.at("brew/Cellar/codex-acp/2.7.0/bin")).expect("test setup");
        let agent = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_acp_agent.py");
        let script = r#"#!/bin/sh
echo "codex $*" >>'ROOT/log'
FAKE_ACP_CURSOR=1 exec python3 'AGENT'
"#;
        let script = self
            .rooted(script)
            .replace("AGENT", &agent.to_string_lossy());
        let program = "brew/Cellar/codex-acp/2.7.0/bin/codex-acp";
        executable(&self.at(program), &script);
        self.link("brew/bin/codex-acp", program);
        let brew = r#"#!/bin/sh
root='ROOT'
alone=''
[ "$1" = upgrade ] && alone="${HOMEBREW_NO_AUTO_UPDATE:+ alone}"
echo "brew $*$alone" >>"$root/log"
cellar="$root/brew/Cellar/codex-acp"
case "$1" in
outdated)
    echo '==> Auto-updating Homebrew...' >&2
    [ -e "$root/outdated" ] && { cat "$root/outdated"; exit 1; }
    echo '{"formulae":[],"casks":[]}'
    ;;
upgrade)
    while [ -e "$root/hold" ]; do sleep 0.02; done
    mkdir -p "$cellar/2.8.0/bin"
    cp "$cellar/2.7.0/bin/codex-acp" "$cellar/2.8.0/bin/codex-acp"
    ln -sfn "$cellar/2.8.0/bin/codex-acp" "$root/brew/bin/codex-acp"
    rm -r "$cellar/2.7.0" "$root/outdated"
    ;;
esac
"#;
        executable(&self.at("brew/bin/brew"), &self.rooted(brew));
        self.write("outdated", &newer_codex(NOT_PINNED));
        self
    }

    /// `program`, put there in a way Swarmed does not know how to update, so that a look at it has
    /// only its models to read.
    fn with_program(self, program: &str) -> Self {
        let script = format!("#!/bin/sh\necho \"{program} $*\" >>'ROOT/log'\n");
        let path = format!("home/.local/bin/{program}");
        executable(&self.at(&path), &self.rooted(&script));
        self
    }

    fn rooted(&self, script: &str) -> String {
        script.replace("ROOT", &self.root.to_string_lossy())
    }

    /// Has Cursor list `models` from now on.
    fn offers(&self, models: &[&str]) {
        let option = |model: &&str| format!(r#"{{"value":"{model}"}}"#);
        let options: Vec<String> = models.iter().map(option).collect();
        self.write("models", &options.join(","));
    }

    /// A core that finds this machine's programs and no others, and none of the variables that turn
    /// their updates off where the tests run.
    fn opened(&self) -> Core {
        let backend = Arc::new(FakeBackend::default());
        let mut core = Core::with_backend(self.fx.paths.clone(), backend).expect("opens");
        core.set_tool_dirs(vec![self.at("home/.local/bin"), self.at("brew/bin")]);
        core.set_updates_variables(|_| None);
        core
    }

    /// [`Machine::opened`], keeping house, with `agents` set up.
    fn house(&self, agents: &[&str]) -> Core {
        let core = self.opened();
        core.arrive().expect("keeps house");
        for agent in agents {
            core.agent_configure(agent, None).expect("sets up");
        }
        core
    }

    /// How often a program was run with exactly these words.
    fn ran(&self, words: &str) -> usize {
        let log = std::fs::read_to_string(self.at("log")).unwrap_or_default();
        log.lines().filter(|line| *line == words).count()
    }

    fn ran_nothing(&self) -> bool {
        !self.at("log").exists()
    }

    /// Has `seconds` go by for what is kept of the agents.
    fn passes(&self, seconds: i64) {
        let older = "UPDATE agent_upkeep SET due_at = due_at - ?1, \
                     result = json_set(result, '$.at', json_extract(result, '$.at') - ?1)";
        self.db().execute(older, [seconds]).expect("writes");
    }

    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.fx.paths.db_file()).expect("opens")
    }

    /// Whether the agent of session `id` has gone, in whichever Swarmed it ran: nobody holds the
    /// lock on its run any more.
    fn has_ended(&self, id: i64) -> bool {
        let lock = format!("run/sessions/{id}.lock");
        let lock = std::fs::File::open(self.fx.paths.data_dir.join(lock)).expect("it ran");
        lock.try_lock().is_ok()
    }

    /// Whether the models of `agent` are read at the next look.
    fn models_are_due(&self, agent: &str) -> bool {
        let sql = "SELECT due_at = 0 FROM agent_upkeep WHERE agent = ?1 AND kind = 'models'";
        let due = self.db().query_row(sql, [agent], |row| row.get(0));
        due.expect("they were read before")
    }
}

/// How agent `id` stands.
fn upkeep(core: &Core, id: &str) -> AgentUpkeep {
    let setups = core.agent_setups().expect("reads");
    let setup = setups.into_iter().find(|setup| setup.id == id);
    setup.expect("a known agent").upkeep
}

/// What came of the last look at agent `id`'s program.
fn updated(core: &Core, id: &str) -> Option<UpkeepOutcome> {
    upkeep(core, id).update.map(|look| look.outcome)
}

/// What came of the last reading of agent `id`'s models.
fn read(core: &Core, id: &str) -> Option<UpkeepOutcome> {
    upkeep(core, id).models.map(|look| look.outcome)
}

/// The models offered for agent `id`.
fn offered(core: &Core, id: &str) -> Vec<String> {
    let list = core.models_offered(id, None);
    list.models.into_iter().map(|model| model.value).collect()
}

async fn look(core: &Core) {
    core.agents_upkeep_due().await.expect("looks");
}

fn switched(core: &Core, on: bool) {
    let settings = Settings {
        agent_updates: on,
        ..core.settings().expect("reads")
    };
    core.set_settings(&settings).expect("saves");
}

/// Waits until `done`, failing the test if it takes too long.
async fn until(done: impl Fn() -> bool) {
    let mut waited = 0;
    while !done() {
        assert!(waited < 1_000, "it did not come to that");
        tokio::time::sleep(Duration::from_millis(10)).await;
        waited += 1;
    }
}

/// A session on Codex in a task of its own.
async fn codex_session(machine: &Machine, core: &Core) -> Session {
    let repo = &machine.fx.repo;
    core.project_add(repo, None).await.expect("test setup");
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    on_codex(core)
}

/// Another session on Codex in that task.
fn on_codex(core: &Core) -> Session {
    on_agent(core, "codex")
}

/// Another session on `agent` in that task.
fn on_agent(core: &Core, agent: &str) -> Session {
    let options = SessionOptions {
        agent: Some(agent.to_string()),
        ..SessionOptions::default()
    };
    core.session_new("demo", "one", &options).expect("creates")
}

fn moved(from: &str, to: &str) -> UpkeepOutcome {
    UpkeepOutcome::Updated {
        from: from.to_string(),
        to: to.to_string(),
    }
}

#[tokio::test]
async fn an_agent_is_updated_and_its_models_read_once_a_day() {
    let machine = Machine::empty().with_cursor();
    let core = machine.house(&["cursor"]);
    assert_eq!(upkeep(&core, "cursor").method, Some(UpdateMethod::Itself));
    assert_eq!(
        (updated(&core, "cursor"), read(&core, "cursor")),
        (None, None)
    );

    look(&core).await;
    assert_eq!(updated(&core, "cursor"), Some(moved("1.0", "1.1")));
    assert_eq!(read(&core, "cursor"), Some(UpkeepOutcome::Read));
    assert_eq!(offered(&core, "cursor"), ["auto", "gpt"]);
    let ran = || (machine.ran("cursor update"), machine.ran("cursor acp"));
    assert_eq!(ran(), (1, 1));

    // Not again until a day has gone by.
    look(&core).await;
    machine.passes(DAY - 60);
    look(&core).await;
    assert_eq!(ran(), (1, 1));
    machine.offers(&["auto", "gpt", "new"]);
    machine.passes(60);
    look(&core).await;
    assert_eq!(ran(), (2, 2));
    // There was nothing newer this time, and its models are read all the same.
    let current = UpkeepOutcome::Current {
        version: "1.1".to_string(),
    };
    assert_eq!(updated(&core, "cursor"), Some(current));
    assert_eq!(offered(&core, "cursor"), ["auto", "gpt", "new"]);

    // What is weeks overdue is done once.
    machine.passes(30 * DAY);
    look(&core).await;
    look(&core).await;
    assert_eq!(ran(), (3, 3));
}

#[tokio::test]
async fn nothing_is_done_while_the_setting_is_off() {
    let machine = Machine::empty().with_cursor().with_codex();
    let core = machine.house(&["cursor", "codex"]);
    assert!(core.settings().expect("reads").agent_updates);
    switched(&core, false);
    look(&core).await;
    assert!(machine.ran_nothing());

    // It stays off in a Swarmed started later, and nothing piles up meanwhile.
    drop(core);
    let core = machine.house(&[]);
    look(&core).await;
    assert!(machine.ran_nothing());
    switched(&core, true);
    look(&core).await;
    look(&core).await;
    assert_eq!(machine.ran("cursor update"), 1);
    assert_eq!(machine.ran("brew upgrade codex-acp alone"), 1);

    // An agent that is on is looked at no more once it is off again, however late.
    switched(&core, false);
    machine.passes(9 * DAY);
    look(&core).await;
    assert_eq!(machine.ran("cursor update"), 1);
}

#[tokio::test]
async fn two_swarmeds_on_the_same_data_update_an_agent_once() {
    let machine = Machine::empty().with_cursor();
    let here = machine.house(&["cursor"]);
    let there = machine.opened();
    there.arrive().expect("arrives second");
    let (first, second) = tokio::join!(here.agents_upkeep_due(), there.agents_upkeep_due());
    assert!(first.is_ok() && second.is_ok());
    look(&there).await;
    assert_eq!(machine.ran("cursor update"), 1);
    // Both say how it went.
    assert_eq!(updated(&there, "cursor"), Some(moved("1.0", "1.1")));
    // Two looks at once in one Swarmed are one.
    machine.passes(DAY);
    let (first, second) = tokio::join!(here.agents_upkeep_due(), here.agents_upkeep_due());
    assert!(first.is_ok() && second.is_ok());
    assert_eq!(machine.ran("cursor update"), 2);
}

#[tokio::test]
async fn an_agent_that_is_not_there_or_not_set_up_is_not_looked_at() {
    let machine = Machine::empty().with_cursor();
    let core = machine.house(&[]);
    look(&core).await;
    assert!(machine.ran_nothing());
    // It would be updated by itself, once it is set up.
    let standing = upkeep(&core, "cursor");
    assert_eq!(
        (standing.method, standing.held),
        (Some(UpdateMethod::Itself), None)
    );
    // One that is not on this machine has nothing to say.
    core.agent_configure("codex", None).expect("sets up");
    look(&core).await;
    assert_eq!(upkeep(&core, "codex"), AgentUpkeep::default());
    assert_eq!(upkeep(&core, "antigravity"), AgentUpkeep::default());
    assert!(machine.ran_nothing());
}

#[tokio::test]
async fn an_agent_installed_in_a_way_swarmed_does_not_know_is_left_alone() {
    let machine = Machine::empty().with_cursor();
    // As npm has it: a link into a folder of modules.
    std::fs::create_dir_all(machine.at("npm/node_modules/cursor")).expect("test setup");
    let program = machine.at("npm/node_modules/cursor/cursor-agent");
    std::fs::copy(machine.at("home/.local/bin/cursor-agent"), &program).expect("test setup");
    std::fs::remove_file(machine.at("home/.local/bin/cursor-agent")).expect("test setup");
    machine.link(
        "home/.local/bin/cursor-agent",
        "npm/node_modules/cursor/cursor-agent",
    );
    let core = machine.house(&["cursor"]);
    look(&core).await;
    assert_eq!(machine.ran("cursor update"), 0);
    let standing = upkeep(&core, "cursor");
    let held = UpkeepHeld {
        why: UpkeepWhy::UnknownInstall,
        place: None,
    };
    assert_eq!((standing.method, standing.held), (None, Some(held)));
    assert_eq!(standing.update, None);
    // Its models are read all the same.
    assert_eq!(offered(&core, "cursor"), ["auto", "gpt"]);
}

#[tokio::test]
async fn an_agent_on_a_command_of_the_users_own_is_asked_through_it_and_not_updated() {
    let machine = Machine::empty().with_cursor();
    let own = machine.at("mine.sh");
    let agent = machine.at("home/.local/bin/cursor-agent");
    let script = format!("#!/bin/sh\nexec '{}' \"$MODE\" \"$@\"\n", agent.display());
    executable(&own, &script);
    let core = machine.house(&[]);
    // As the user wrote it, with a comment and a default of their own.
    let entry = format!(
        "# Through my wrapper.\n[cursor]\ncommand = \"{}\"  # keep\nargs = [\"--quiet\"]\n\
         models = [\"gpt\", \"old\"] # gpt first\n\n[cursor.env]\nMODE = \"mine\"\n",
        own.display()
    );
    std::fs::write(machine.fx.paths.agents_config(), &entry).expect("writes");
    look(&core).await;
    assert_eq!(machine.ran("cursor update"), 0);
    assert_eq!(machine.ran("cursor mine --quiet"), 1);
    let standing = upkeep(&core, "cursor");
    let held = UpkeepHeld {
        why: UpkeepWhy::CustomCommand,
        place: None,
    };
    assert_eq!((standing.method, standing.held), (None, Some(held)));
    // Only the models changed, with the default the user chose still first.
    let written = || std::fs::read_to_string(machine.fx.paths.agents_config()).expect("reads");
    let expected = entry.replace("[\"gpt\", \"old\"]", "[\"gpt\", \"auto\"]");
    assert_eq!(written(), expected);
    assert_eq!(offered(&core, "cursor"), ["gpt", "auto"]);

    // Read again without a change, the file is not touched.
    let changed_at = || {
        let file = std::fs::metadata(machine.fx.paths.agents_config()).expect("there");
        file.modified().expect("known")
    };
    let before = changed_at();
    machine.passes(DAY);
    look(&core).await;
    assert_eq!(machine.ran("cursor mine --quiet"), 2);
    assert_eq!((written(), changed_at()), (expected, before));
}

#[tokio::test]
async fn an_agent_whose_own_updates_the_user_turned_off_is_left_alone() {
    let machine = Machine::empty().with_grok("grok 1.0 (a)");
    let config = &machine.fx.paths.grok_config;
    std::fs::create_dir_all(config.parent().expect("a folder")).expect("test setup");
    std::fs::write(config, "[cli]\nauto_update = false\n").expect("writes");
    let core = machine.house(&["grok"]);
    look(&core).await;
    assert_eq!(machine.ran("grok update"), 0);
    let standing = upkeep(&core, "grok");
    let held = UpkeepHeld {
        why: UpkeepWhy::OwnSetting,
        place: Some(config.display().to_string()),
    };
    let how = Some(UpdateMethod::Itself);
    assert_eq!((standing.method, standing.held), (how, Some(held)));

    // Turned on again there, it is updated. Its path says no version: it is asked for it.
    std::fs::write(config, "[cli]\nauto_update = true\n").expect("writes");
    look(&core).await;
    assert_eq!(machine.ran("grok update"), 1);
    let current = UpkeepOutcome::Current {
        version: "1.0".to_string(),
    };
    assert_eq!(updated(&core, "grok"), Some(current));
}

#[tokio::test]
async fn homebrew_updates_an_agent_and_leaves_a_pinned_one() {
    let machine = Machine::empty().with_codex();
    let core = machine.house(&["codex"]);
    assert_eq!(upkeep(&core, "codex").method, Some(UpdateMethod::Homebrew));
    machine.write("outdated", &newer_codex(PINNED));
    look(&core).await;
    let pinned = UpkeepOutcome::Pinned {
        version: "2.6.0".to_string(),
    };
    assert_eq!(updated(&core, "codex"), Some(pinned));
    assert_eq!(machine.ran("brew fetch codex-acp"), 0);

    machine.write("outdated", &newer_codex(NOT_PINNED));
    machine.passes(DAY);
    look(&core).await;
    assert_eq!(updated(&core, "codex"), Some(moved("2.7.0", "2.8.0")));
    assert_eq!(machine.ran("brew outdated --json=v2 codex-acp"), 2);
    assert_eq!(machine.ran("brew fetch codex-acp"), 1);
    // Without updating Homebrew itself first, which could make what was fetched the wrong one.
    assert_eq!(machine.ran("brew upgrade codex-acp alone"), 1);

    machine.passes(DAY);
    look(&core).await;
    let current = UpkeepOutcome::Current {
        version: "2.8.0".to_string(),
    };
    assert_eq!(updated(&core, "codex"), Some(current));
    assert_eq!(machine.ran("brew upgrade codex-acp alone"), 1);
}

#[tokio::test]
async fn homebrew_waits_until_no_session_runs_on_the_agent_here_or_elsewhere() {
    let machine = Machine::empty().with_codex();
    let here = machine.house(&["codex"]);
    let mine = codex_session(&machine, &here).await;
    let theirs = on_codex(&here);
    let there = machine.opened();
    there.agent_configure("codex", None).expect("reads it");
    let starts = |core: &Core, id| core.session_start(id, Auth::Subscription).expect("starts");
    let waits = Some(UpkeepOutcome::Waiting {
        version: "2.8.0".to_string(),
    });

    // One in the other Swarmed alone, then one here alone.
    starts(&there, theirs.id);
    look(&here).await;
    assert_eq!(updated(&here, "codex"), waits);
    starts(&here, mine.id);
    there.session_stop(theirs.id);
    until(|| machine.has_ended(theirs.id)).await;
    look(&here).await;
    assert_eq!(updated(&here, "codex"), waits);
    // Nothing was downloaded, and Homebrew was not asked again meanwhile.
    assert_eq!(machine.ran("brew fetch codex-acp"), 0);
    assert_eq!(machine.ran("brew outdated --json=v2 codex-acp"), 1);

    // Once both have ended it goes in, with no day to wait for.
    here.session_stop(mine.id);
    until(|| machine.has_ended(mine.id)).await;
    look(&here).await;
    assert_eq!(updated(&here, "codex"), Some(moved("2.7.0", "2.8.0")));
}

#[tokio::test]
async fn no_session_starts_on_an_agent_while_homebrew_replaces_it() {
    let machine = Machine::empty().with_codex();
    let here = Arc::new(machine.house(&["codex"]));
    let session = codex_session(&machine, &here).await;
    let there = machine.opened();
    there.agent_configure("codex", None).expect("reads it");
    machine.write("hold", "");
    let looking = Arc::clone(&here);
    let looking = tokio::spawn(async move { looking.agents_upkeep_due().await });
    until(|| machine.ran("brew upgrade codex-acp alone") == 1).await;
    assert_eq!(updated(&there, "codex"), Some(UpkeepOutcome::Running));

    for core in [&*here, &there] {
        let refused = core.session_start(session.id, Auth::Subscription);
        assert!(
            matches!(&refused, Err(Error::AgentUpdating(name)) if name == "Codex"),
            "{refused:?}"
        );
    }
    std::fs::remove_file(machine.at("hold")).expect("goes on");
    looking.await.expect("ends").expect("looks");
    assert_eq!(updated(&here, "codex"), Some(moved("2.7.0", "2.8.0")));
    // The refusals left nothing behind: it starts in the other Swarmed, then here.
    there
        .session_start(session.id, Auth::Subscription)
        .expect("starts");
    there.session_stop(session.id);
    until(|| here.session_start(session.id, Auth::Subscription).is_ok()).await;
}

/// One the user set up by hand, under a name of its own, with the program Homebrew updates.
#[tokio::test]
async fn an_agent_of_the_users_own_on_the_same_program_waits_and_is_waited_for() {
    let machine = Machine::empty().with_codex();
    drop(machine.house(&["codex"]));
    let config = machine.fx.paths.agents_config();
    let agents = std::fs::read_to_string(&config).expect("reads");
    let program = machine.at("brew/bin/codex-acp");
    let program = program.display();
    let agents = format!("{agents}\n[my-codex]\ncommand = \"{program}\"\n");
    std::fs::write(&config, agents).expect("writes");
    let core = Arc::new(machine.house(&["codex"]));
    codex_session(&machine, &core).await;
    let mine = on_agent(&core, "my-codex").id;

    // What it runs is not taken from under it.
    core.session_start(mine, Auth::Subscription)
        .expect("starts");
    look(&core).await;
    let waits = UpkeepOutcome::Waiting {
        version: "2.8.0".to_string(),
    };
    assert_eq!(updated(&core, "codex"), Some(waits));
    core.session_stop(mine);
    until(|| machine.has_ended(mine)).await;

    // Nor does it start on half of it.
    machine.write("hold", "");
    let looking = Arc::clone(&core);
    let looking = tokio::spawn(async move { looking.agents_upkeep_due().await });
    until(|| machine.ran("brew upgrade codex-acp alone") == 1).await;
    let refused = core.session_start(mine, Auth::Subscription);
    assert!(
        matches!(&refused, Err(Error::AgentUpdating(name)) if name == "Codex"),
        "{refused:?}"
    );
    std::fs::remove_file(machine.at("hold")).expect("goes on");
    looking.await.expect("ends").expect("looks");
    assert_eq!(updated(&core, "codex"), Some(moved("2.7.0", "2.8.0")));
    core.session_start(mine, Auth::Subscription)
        .expect("starts");
}

#[tokio::test]
async fn a_failure_is_said_as_plain_text_and_tried_again_after_an_hour_then_four_then_daily() {
    let machine = Machine::empty().with_cursor();
    let core = machine.house(&["cursor"]);
    machine.write(
        "broken",
        "Checking\u{2026}\n\u{1b}[31mError:\u{1b}[0m \u{1b}[1mno network\u{1b}[0m\u{7}\n",
    );
    for (tried, wait) in [(1, HOUR), (2, 4 * HOUR), (3, DAY), (4, DAY)] {
        look(&core).await;
        assert_eq!(machine.ran("cursor update"), tried);
        let failed = upkeep(&core, "cursor").update.expect("looked at");
        let expected = UpkeepOutcome::Failed {
            reason: "Error: no network".to_string(),
            retry_at: failed.at + wait,
        };
        assert_eq!(failed.outcome, expected);
        machine.passes(wait - 60);
        look(&core).await;
        assert_eq!(machine.ran("cursor update"), tried, "too early");
        machine.passes(60);
    }
    // Its models were read each day all the while, and offered.
    assert_eq!(offered(&core, "cursor"), ["auto", "gpt"]);
    // One that goes well starts the count anew.
    std::fs::remove_file(machine.at("broken")).expect("mended");
    look(&core).await;
    assert_eq!(updated(&core, "cursor"), Some(moved("1.0", "1.1")));
    machine.write("broken", "no network");
    machine.passes(DAY);
    look(&core).await;
    let failed = upkeep(&core, "cursor").update.expect("looked at");
    assert!(
        matches!(failed.outcome, UpkeepOutcome::Failed { retry_at, .. } if retry_at == failed.at + HOUR),
        "{failed:?}"
    );
}

#[tokio::test]
async fn an_agent_that_does_not_say_its_version_is_not_updated() {
    let machine = Machine::empty().with_grok("no such option");
    let core = machine.house(&["grok"]);
    look(&core).await;
    assert_eq!(machine.ran("grok --version"), 1);
    assert_eq!(machine.ran("grok update"), 0);
    let outcome = updated(&core, "grok");
    assert!(
        matches!(&outcome, Some(UpkeepOutcome::Failed { reason, .. })
            if reason == "its version could not be read"),
        "{outcome:?}"
    );
}

#[tokio::test]
async fn an_update_after_which_the_program_is_gone_failed() {
    let machine = Machine::empty().with_codex();
    let core = machine.house(&["codex"]);
    let brew = machine.rooted(
        "#!/bin/sh\ncase \"$1\" in\noutdated) cat 'ROOT/outdated'; exit 1 ;;\n\
         upgrade) rm 'ROOT/brew/bin/codex-acp' ;;\nesac\n",
    );
    executable(&machine.at("brew/bin/brew"), &brew);
    look(&core).await;
    let outcome = updated(&core, "codex");
    // Read by its row alone: the agent is not there any more, and says nothing else.
    assert!(
        matches!(&outcome, Some(UpkeepOutcome::Failed { reason, .. })
            if reason.contains("`codex-acp` is not where it was installed any more")),
        "{outcome:?}"
    );
}

#[tokio::test]
async fn homebrews_own_error_is_told_when_it_has_no_answer() {
    let machine = Machine::empty().with_codex();
    let core = machine.house(&["codex"]);
    let brew = "#!/bin/sh\necho 'Error: No such keg: codex-acp' >&2\nexit 1\n";
    executable(&machine.at("brew/bin/brew"), brew);
    look(&core).await;
    let outcome = updated(&core, "codex");
    assert!(
        matches!(&outcome, Some(UpkeepOutcome::Failed { reason, .. })
            if reason == "Error: No such keg: codex-acp"),
        "{outcome:?}"
    );
}

fn assert_cursor_choice_kept(core: &Core) {
    assert_eq!(offered(core, "cursor"), ["gpt", "auto"]);
    let setups = core.agent_setups().expect("reads");
    let cursor = setups.iter().find(|s| s.id == "cursor").expect("Cursor");
    assert_eq!(cursor.models, ["gpt", "auto"]);
    assert_eq!(cursor.default_model.as_deref(), Some("gpt"));
}

#[tokio::test]
async fn refreshing_cursor_by_hand_rejects_a_partial_list_of_models() {
    let machine = Machine::empty().with_cursor();
    let core = machine.opened();
    core.models_refresh("cursor", None).await.expect("asks");
    core.agent_default_model("cursor", "gpt").expect("chooses");

    for models in [
        r#"{"value":"available"},{"name":"private metadata"}"#,
        r#"{"value":42},{"value":"available"}"#,
    ] {
        machine.write("models", models);
        let failed = core.models_refresh("cursor", None).await;
        assert!(
            matches!(&failed, Err(Error::Install { reason, .. })
                if reason == "its models could not be read: Cursor listed a model without a valid ID"),
            "{failed:?}"
        );
        assert_cursor_choice_kept(&core);
    }
}

#[tokio::test]
async fn automatic_refresh_rejects_a_blank_cursor_model_id() {
    let machine = Machine::empty().with_cursor();
    let core = machine.house(&["cursor"]);
    look(&core).await;
    core.agent_default_model("cursor", "gpt").expect("chooses");

    for models in [&[" ", "available"][..], &[""]] {
        machine.offers(models);
        machine.passes(DAY);
        look(&core).await;
        let failed = read(&core, "cursor");
        assert!(
            matches!(&failed, Some(UpkeepOutcome::Failed { reason, .. })
                if reason == "Cursor listed a model without a valid ID"),
            "{failed:?}"
        );
        assert_cursor_choice_kept(&core);
    }
}

#[tokio::test]
async fn models_that_cannot_be_read_stay_and_one_read_by_hand_clears_the_failure() {
    let machine = Machine::empty().with_cursor();
    let core = machine.house(&["cursor"]);
    look(&core).await;
    // It lists none now, as an agent that wants its user to sign in again may.
    machine.offers(&[]);
    machine.passes(DAY);
    look(&core).await;
    assert_eq!(offered(&core, "cursor"), ["auto", "gpt"]);
    let failed = read(&core, "cursor");
    assert!(
        matches!(&failed, Some(UpkeepOutcome::Failed { reason, .. })
            if reason == "it did not say which models it offers"),
        "{failed:?}"
    );
    machine.offers(&["auto", "new"]);
    core.models_refresh("cursor", None).await.expect("asks");
    assert_eq!(offered(&core, "cursor"), ["auto", "new"]);
    assert_eq!(read(&core, "cursor"), Some(UpkeepOutcome::Read));
}

#[tokio::test]
async fn opencode_is_never_asked_and_keeps_the_models_the_user_picked() {
    let machine = Machine::empty().with_program("opencode");
    let core = machine.house(&[]);
    // Reading them by hand sets it up, with a few to start from.
    core.models_refresh("opencode", None)
        .await
        .expect("sets up");
    assert_ne!(offered(&core, "opencode"), Vec::<String>::new());
    look(&core).await;

    let picked = ["openrouter/x-ai/grok-4.7", "openrouter/a/one"];
    core.agent_configure("opencode", Some(picked.map(String::from).to_vec()))
        .expect("picks");
    core.models_refresh("opencode", None).await.expect("keeps");
    assert_eq!(offered(&core, "opencode"), picked);
    machine.passes(DAY);
    look(&core).await;
    assert_eq!(offered(&core, "opencode"), picked);
    assert_eq!(read(&core, "opencode"), None);
    assert!(machine.ran_nothing());
}

/// The accounts Claude Code is asked on, by the names of their directories (`main` for its own
/// sign-in), and those of them that are signed out.
#[derive(Clone, Default)]
struct Accounts {
    asked: Arc<Mutex<Vec<String>>>,
    signed_out: Arc<Mutex<Vec<&'static str>>>,
}

impl Accounts {
    /// The accounts asked since this was last called.
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut *self.asked.lock().expect("not poisoned"))
    }

    fn sign_out(&self, accounts: &[&'static str]) {
        *self.signed_out.lock().expect("not poisoned") = accounts.to_vec();
    }

    /// What Claude Code answers on the account in `dir`: a model named after the account.
    fn answer(&self, dir: Option<&Path>) -> ModelsAsking {
        let name = dir.and_then(Path::file_name);
        let name = name.map_or_else(|| "main".into(), |name| name.to_string_lossy());
        let mut asked = self.asked.lock().expect("not poisoned");
        asked.push(name.to_string());
        let signed_out = self.signed_out.lock().expect("not poisoned");
        let is_out = signed_out.iter().any(|out| *out == name);
        let list = ModelList {
            default: None,
            models: vec![ModelInfo::plain(&format!("of-{name}"))],
        };
        let version = None;
        let answer = if is_out {
            Err(format!("{name} is signed out"))
        } else {
            Ok(ModelsOffered { list, version })
        };
        Box::pin(std::future::ready(answer))
    }
}

/// A core that keeps house on `machine`, with the accounts `work` and `home` of Claude Code beside
/// the main one, and one of Codex, which no Swarmed can add yet but a newer one may have.
fn house_with_accounts(machine: &Machine, accounts: &Accounts) -> Core {
    let mut core = machine.house(&[]);
    for name in ["work", "home"] {
        core.account_add(name, CLAUDE, &machine.at(name))
            .expect("adds");
    }
    let theirs = "INSERT INTO accounts (name, agent, dir) VALUES ('of-codex', 'codex', ?1)";
    let dir = machine.at("of-codex").display().to_string();
    machine.db().execute(theirs, [dir]).expect("writes");
    let accounts = accounts.clone();
    common::lists(&mut core, move |dir| accounts.answer(dir.as_deref()));
    core
}

#[tokio::test]
async fn claude_code_s_models_are_read_daily_for_each_of_its_accounts() {
    let machine = Machine::empty().with_program("claude");
    let accounts = Accounts::default();
    let core = house_with_accounts(&machine, &accounts);
    look(&core).await;
    assert_eq!(accounts.asked(), ["main", "home", "work"]);
    assert_eq!(read(&core, CLAUDE), Some(UpkeepOutcome::Read));
    for (account, model) in [
        (None, "of-main"),
        (Some("home"), "of-home"),
        (Some("work"), "of-work"),
    ] {
        let offered = core.models_offered(CLAUDE, account).models;
        assert_eq!(offered, [ModelInfo::plain(model)]);
    }

    // Not again until a day has gone by.
    machine.passes(DAY - 60);
    look(&core).await;
    assert_eq!(accounts.asked(), Vec::<String>::new());
    machine.passes(60);
    look(&core).await;
    assert_eq!(accounts.asked(), ["main", "home", "work"]);
    // It is asked as the account's own, and not by what is set up to run as an ACP agent is.
    assert!(machine.ran_nothing());
}

#[tokio::test]
async fn an_account_that_cannot_be_read_holds_back_no_other_and_is_named() {
    let machine = Machine::empty().with_program("claude");
    let accounts = Accounts::default();
    let core = house_with_accounts(&machine, &accounts);
    let why = |name: &str| format!("Claude Code's models could not be read: {name} is signed out");
    // The first that failed is the failure, which names its account unless that is the main one.
    for (signed_out, expected) in [
        (&["work"][..], format!("account `work`: {}", why("work"))),
        (
            &["home", "work"],
            format!("account `home`: {}", why("home")),
        ),
        (&["main", "work"], why("main")),
    ] {
        accounts.sign_out(signed_out);
        look(&core).await;
        assert_eq!(accounts.asked(), ["main", "home", "work"]);
        let failed = read(&core, CLAUDE);
        assert!(
            matches!(&failed, Some(UpkeepOutcome::Failed { reason, .. }) if *reason == expected),
            "{failed:?}"
        );
        machine.passes(DAY);
    }

    // Read by hand, one says nothing of the others: all are read at the next look.
    accounts.sign_out(&[]);
    core.models_refresh(CLAUDE, None).await.expect("reads");
    assert_eq!(accounts.asked(), ["main"]);
    let failed = read(&core, CLAUDE);
    assert!(
        matches!(failed, Some(UpkeepOutcome::Failed { .. })),
        "{failed:?}"
    );
    assert!(machine.models_are_due(CLAUDE));
    look(&core).await;
    assert_eq!(accounts.asked(), ["main", "home", "work"]);
    assert_eq!(read(&core, CLAUDE), Some(UpkeepOutcome::Read));
}

/// Puts another file, or another version of it, in place of the one at `path`: written a while
/// ago, so that no clock is too coarse to tell it from the one before.
fn replaced(path: &Path, minutes_ago: u64) {
    let text = std::fs::read_to_string(path).expect("there");
    executable(path, &text);
    let file = std::fs::OpenOptions::new().append(true).open(path);
    let at = SystemTime::now() - Duration::from_secs(60 * minutes_ago);
    file.expect("opens").set_modified(at).expect("sets");
}

#[tokio::test]
async fn an_agents_models_are_read_again_once_its_program_changed_on_disk() {
    let machine = Machine::empty().with_codex();
    std::fs::remove_file(machine.at("outdated")).expect("test setup");
    let core = machine.house(&["codex"]);
    look(&core).await;
    look(&core).await;
    assert_eq!(machine.ran("codex "), 1);
    // Another program of the same version, whoever put it there.
    replaced(&machine.at("brew/Cellar/codex-acp/2.7.0/bin/codex-acp"), 5);
    look(&core).await;
    look(&core).await;
    assert_eq!(machine.ran("codex "), 2);
    // The Codex CLI beside the adapter counts too: as it comes, and as it changes.
    executable(&machine.at("brew/bin/codex"), "#!/bin/sh\n");
    look(&core).await;
    assert_eq!(machine.ran("codex "), 3);
    replaced(&machine.at("brew/bin/codex"), 5);
    look(&core).await;
    look(&core).await;
    assert_eq!(machine.ran("codex "), 4);
    // Its program was looked at once all the while.
    assert_eq!(machine.ran("brew outdated --json=v2 codex-acp"), 1);

    // Nothing is read while it is off, and it is read once it is on again.
    switched(&core, false);
    replaced(&machine.at("brew/bin/codex"), 9);
    look(&core).await;
    assert_eq!(machine.ran("codex "), 4);
    switched(&core, true);
    look(&core).await;
    assert_eq!(machine.ran("codex "), 5);
}

/// Takes `model` out of those offered for Codex.
fn forget_model(machine: &Machine, core: &Core, model: &str) {
    let models = offered(core, "codex");
    let left = models.into_iter().filter(|offered| offered != model);
    let left: Vec<String> = left.collect();
    core.agent_configure("codex", Some(left)).expect("writes");
    assert!(!machine.models_are_due("codex"));
}

/// Starts session `id` in `core` and waits until its agent has listed its models.
async fn opened_in(core: &Core, id: i64) {
    core.session_start(id, Auth::Subscription).expect("starts");
    let has_opened = || {
        let session = core.session(id).expect("there");
        session.agent_session_id.is_some()
    };
    until(has_opened).await;
    // What it lists comes right after it says that it opened.
    tokio::time::sleep(Duration::from_millis(100)).await;
}

#[tokio::test]
async fn a_session_that_lists_a_model_not_offered_has_the_models_read_again() {
    let machine = Machine::empty().with_codex();
    std::fs::remove_file(machine.at("outdated")).expect("test setup");
    let here = machine.house(&["codex"]);
    look(&here).await;
    let listed = offered(&here, "codex");
    let (last, _) = listed.split_last().expect("it lists some");
    let session = codex_session(&machine, &here).await;

    // Every model it lists is offered already.
    machine.passes(HOUR);
    opened_in(&here, session.id).await;
    assert!(!machine.models_are_due("codex"));

    // One is not, but they were read just now.
    forget_model(&machine, &here, last);
    machine.passes(-HOUR);
    let another = on_codex(&here);
    opened_in(&here, another.id).await;
    assert!(!machine.models_are_due("codex"));

    // Nor after they could not be read: that is tried again when its time comes.
    machine.passes(HOUR);
    let failed = "UPDATE agent_upkeep SET due_at = 7, \
                  result = json_set(result, '$.outcome', json(?1)) WHERE kind = 'models'";
    let outcome = r#"{"kind":"failed","reason":"no network","retry_at":7}"#;
    machine.db().execute(failed, [outcome]).expect("writes");
    let another = on_codex(&here);
    opened_in(&here, another.id).await;
    assert!(!machine.models_are_due("codex"));
    let read = r#"{"kind":"read"}"#;
    machine.db().execute(failed, [read]).expect("writes");

    // Nor is anything read while the setting is off.
    switched(&here, false);
    let another = on_codex(&here);
    opened_in(&here, another.id).await;
    assert!(!machine.models_are_due("codex"));
    switched(&here, true);

    // The session may run in a Swarmed that does not keep house. What it lists is not taken over:
    // the models are read at the next look of the one that does.
    let there = machine.opened();
    there.agent_configure("codex", None).expect("reads it");
    let another = on_codex(&here);
    opened_in(&there, another.id).await;
    assert!(machine.models_are_due("codex"));
    assert!(!offered(&here, "codex").contains(last));
    look(&here).await;
    assert_eq!(offered(&here, "codex"), listed);
    assert!(!machine.models_are_due("codex"));
}

#[tokio::test]
async fn quitting_ends_what_runs_as_if_it_had_not_begun() {
    let machine = Machine::empty().with_cursor();
    let core = Arc::new(machine.house(&["cursor"]));
    machine.write("hold", "");
    let looking = Arc::clone(&core);
    let looking = tokio::spawn(async move { looking.agents_upkeep_due().await });
    until(|| machine.ran("cursor update") == 1).await;
    let left = tokio::time::timeout(Duration::from_secs(10), core.leave()).await;
    left.expect("it does not wait for the updater");
    looking.await.expect("ends").expect("looks");
    assert_eq!(
        (updated(&core, "cursor"), read(&core, "cursor")),
        (None, None)
    );
    drop(core);

    std::fs::remove_file(machine.at("hold")).expect("goes on");
    let next = machine.house(&[]);
    look(&next).await;
    assert_eq!(updated(&next, "cursor"), Some(moved("1.0", "1.1")));
}

#[tokio::test]
async fn quitting_waits_for_homebrew_to_put_a_new_version_in_place() {
    let machine = Machine::empty().with_codex();
    let core = Arc::new(machine.house(&["codex"]));
    machine.write("hold", "");
    let looking = Arc::clone(&core);
    let looking = tokio::spawn(async move { looking.agents_upkeep_due().await });
    until(|| machine.ran("brew upgrade codex-acp alone") == 1).await;
    let letting = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        std::fs::remove_file(machine.at("hold")).expect("goes on");
    };
    tokio::join!(core.leave(), letting);
    // It is in place as Swarmed goes, and nothing else began.
    assert_eq!(updated(&core, "codex"), Some(moved("2.7.0", "2.8.0")));
    assert_eq!(machine.ran("codex "), 0);
    looking.await.expect("ends").expect("looks");
}

#[tokio::test]
async fn a_look_that_a_swarmed_left_running_when_it_crashed_is_a_failure() {
    let machine = Machine::empty().with_cursor();
    let core = machine.house(&["cursor"]);
    look(&core).await;
    let left = r#"{"at":1000,"outcome":{"kind":"running"}}"#;
    let crashed = "UPDATE agent_upkeep SET result = ?1 WHERE kind = 'update'";
    machine.db().execute(crashed, [left]).expect("writes");
    // Said by the one that keeps house, also while the setting is off.
    switched(&core, false);
    look(&core).await;
    let failed = upkeep(&core, "cursor").update.expect("looked at");
    let expected = UpkeepOutcome::Failed {
        reason: "Swarmed ended before it was done".to_string(),
        retry_at: 1000 + HOUR,
    };
    assert_eq!((failed.at, failed.outcome), (1000, expected));
    // What a newer Swarmed wrote is none this one knows, and what cannot be read is nothing.
    for (kept, expected) in [
        (
            r#"{"at":1000,"outcome":{"kind":"skipped","by":"rule"}}"#,
            true,
        ),
        ("not json", false),
    ] {
        machine.db().execute(crashed, [kept]).expect("writes");
        let known = expected.then_some(UpkeepOutcome::Other);
        assert_eq!(updated(&core, "cursor"), known, "{kept}");
    }
}
