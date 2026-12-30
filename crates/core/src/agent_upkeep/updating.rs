//! Updating an agent's program: how it was installed, and what brings it up to date.
//!
//! **How it was installed** is told by where the program really is, after links: a folder only that
//! way of installing has ([`Updates`], listed for each agent in `KNOWN`, `agent_setup.rs`), wherever
//! the home folder or Homebrew's own is. A program that is nowhere of the kind, such as one npm put
//! there, is left alone, and so is a command of the user's own in `agents.toml`: whatever updates
//! those, Swarmed does not know it.
//!
//! **An agent whose own updates the user turned off is left alone too** ([`own_setting`]), however it
//! was installed: they want it at the version it has. That is read where the agent reads it: a file
//! of its own (`OwnConfig::holds_updates`, and the `env` of Claude Code's `settings.json`), or a
//! variable, where Swarmed's own environment has it or the user's shell sets it, which a Swarmed
//! opened from the Dock asks (`shellenv.rs`). While the shell has not answered yet, no program is
//! updated. Not from `autoUpdates` in `~/.claude.json`, which Claude Code's installer writes there
//! itself.
//!
//! **By its own command** where it has one. Those keep versions side by side, or replace a file that
//! running processes keep open, and do the same in the background while sessions run: nothing has to
//! wait.
//!
//! **By Homebrew** otherwise, with the `brew` of the prefix the program is in. An upgrade deletes the
//! files of the version before, which a running agent still loads from, so it goes only while no
//! session runs the program, here or in another Swarmed, under this agent or one of the user's own
//! ([`program_of`]):
//!
//! 1. `brew outdated` says whether there is a newer version. Its exit status is 1 where there is,
//!    which is an answer and no failure. It is asked for casks that update themselves too, which it
//!    leaves out otherwise. One the user pinned stays.
//! 2. While a session runs, that is all: the version is said to wait, and nothing is downloaded.
//! 3. `brew fetch` downloads it, so that the next step is short.
//! 4. The lock on the agent's program is taken (`elsewhere.rs`), and only then is it asked again
//!    whether a session runs; then `brew upgrade` puts the version in place. A session started
//!    meanwhile is refused with [`Error::AgentUpdating`](crate::Error::AgentUpdating), and what no
//!    person sent it waits. It does not update Homebrew itself first, which would take minutes under
//!    the lock, and could make what was downloaded the wrong version. What the version depends on
//!    may still be downloaded here: `brew fetch` could fetch that too, but only all of it each time.
//!
//! **That last step is never cut off** ([`Outliving`]), as it could leave the agent without a
//! program. `brew upgrade` has the lock's file as its input, and so holds the lock itself
//! ([`AgentHeld::lent`]): however Swarmed ends meanwhile, Homebrew goes on, and no session starts
//! until it is done. Only when it takes longer than any command may is it interrupted, which it
//! cleans up after, and killed if it still runs half a minute later.
//!
//! **Every other command** has no input, and ends with all it started when it takes too long or
//! Swarmed quits. All have a process group of their own and the `PATH` of the user's shell. The
//! version is read from the program's path, or asked of the program where the path does not say it.
//! After an update the program must be where one of the known ways puts it, or the update failed.
//!
//! **An agent asked something without a session** is neither waited for nor refused: a name for a
//! conversation, a side question, a guide, its models read by hand. Each starts the program for one
//! question and ends. So the worst a swap in that moment does is to fail that one question, which is
//! done without or can be asked again, and no conversation is lost with it. An agent the user runs
//! in a terminal, or through a script of their own, cannot be seen at all.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use tokio::process::Command;
use toml::Table;

use super::{
    Core, Ended, Kept, Kind, Unfinished, UpdateMethod, Upkeep, UpkeepHeld, UpkeepOutcome, UpkeepWhy,
};
use crate::account_usage::seconds_now;
use crate::agent_setup::{KNOWN, Known, Runs, find_program, known, read_config};
use crate::agents::CLAUDE;
use crate::elsewhere::{AgentHeld, claim_agent};
use crate::error::{Error, Result};
use crate::hooks::Outliving;
use crate::installers::{Printed, argv_for_shell};
use crate::own_config::own_config;
use crate::paths::Paths;
use crate::plain_text::plain;
use crate::{hooks, shellenv};

/// How long a program may take to say its version.
const VERSION_LIMIT: Duration = Duration::from_secs(10);

/// A way of installing an agent that Swarmed can bring up to date.
pub(crate) struct Updates {
    /// Folders, one in the other, that the program's real path has in it only when it was installed
    /// this way.
    at: &'static str,
    by: By,
}

/// What updates a program.
enum By {
    /// The program itself, run with these arguments.
    Itself(&'static [&'static str], Version),
    /// Homebrew.
    Homebrew(Package),
}

/// What Homebrew knows a program by.
#[derive(Clone, Copy)]
struct Package {
    /// The name, in full where it is from a tap.
    name: &'static str,
    /// Whether it is a cask, not a formula.
    cask: bool,
}

/// Where a program's version is read.
#[derive(Clone, Copy)]
pub(crate) enum Version {
    /// In its real path, right after [`Updates::at`].
    InPath,
    /// In what it answers to `--version`.
    Asked,
}

impl Updates {
    /// A program at `at` that updates itself when it is run with `args`.
    pub(crate) const fn itself(
        at: &'static str,
        args: &'static [&'static str],
        version: Version,
    ) -> Self {
        Self {
            at,
            by: By::Itself(args, version),
        }
    }

    /// A program at `at` from the Homebrew formula `name`.
    pub(crate) const fn formula(at: &'static str, name: &'static str) -> Self {
        Self {
            at,
            by: By::Homebrew(Package { name, cask: false }),
        }
    }

    /// A program at `at` from the Homebrew cask `name`.
    pub(crate) const fn cask(at: &'static str, name: &'static str) -> Self {
        Self {
            at,
            by: By::Homebrew(Package { name, cask: true }),
        }
    }
}

/// How a program on this machine was installed.
struct Installed {
    by: &'static By,
    /// The folder that [`Updates::at`] is in: Homebrew's prefix, for one of its programs.
    prefix: PathBuf,
    /// The version, where the program's path says it.
    version: Option<String>,
}

impl Installed {
    /// How `agent`'s program at `program` was installed, if it is in one of the known ways.
    fn of(agent: &Known, program: &Path) -> Option<Self> {
        let real = std::fs::canonicalize(program).ok()?;
        agent.updates.iter().find_map(|way| Self::by(way, &real))
    }

    /// Whether a program whose real path is `real` was installed by `way`, and how then.
    fn by(way: &'static Updates, real: &Path) -> Option<Self> {
        let parts: Vec<&OsStr> = real.iter().collect();
        let place: Vec<&OsStr> = Path::new(way.at).iter().collect();
        let at = parts
            .windows(place.len())
            .rposition(|within| within == place)?;
        let next = parts.get(at + place.len());
        Some(Self {
            by: &way.by,
            prefix: parts.iter().take(at).collect(),
            version: next.map(|next| next.to_string_lossy().into_owned()),
        })
    }

    fn method(&self) -> UpdateMethod {
        match self.by {
            By::Itself(..) => UpdateMethod::Itself,
            By::Homebrew(_) => UpdateMethod::Homebrew,
        }
    }
}

/// The agent of `KNOWN` whose program sessions on agent `id` run. That is not only `id`'s own: an
/// agent the user set up by hand, in `agents.toml`, may run the same program with arguments or
/// variables of its own, by its path, by a link to it, or by its name alone. A command that is not
/// there is told by its name, as it may be missing while Homebrew replaces it. What a script of the
/// user's own starts cannot be told: `id` itself then, as for any other program.
pub(crate) fn program_of<'a>(paths: &Paths, id: &'a str) -> &'a str {
    if known(id).is_ok() {
        return id;
    }
    let config = read_config(&paths.agents_config()).unwrap_or_default();
    let command = config.get(id).and_then(|entry| entry.get("command"));
    let Some(command) = command.and_then(|command| command.as_str()).map(Path::new) else {
        return id;
    };
    let real = command
        .is_absolute()
        .then(|| std::fs::canonicalize(command));
    let is_its = |agent: &&Known| match &real {
        Some(Ok(real)) => agent
            .updates
            .iter()
            .any(|way| Installed::by(way, real).is_some()),
        _ => command.file_name() == Some(OsStr::new(agent.program)),
    };
    KNOWN.iter().find(is_its).map_or(id, |agent| agent.id)
}

/// Where the user turned `agent`'s own updates off, if they did: a variable that is `on`, or the
/// agent's own file.
fn own_setting(agent: &Known, paths: &Paths, on: &dyn Fn(&str) -> bool) -> Option<String> {
    if let Some(name) = agent.updates_off.iter().find(|name| on(name)) {
        return Some((*name).to_string());
    }
    let file = if agent.id == CLAUDE {
        claude_file(agent, paths)
    } else {
        own_config(agent.id).and_then(|config| config.holds_updates(paths))
    };
    file.map(|file| from_home(&file))
}

/// Claude Code's `settings.json`, if its `env` turns updates off: Claude Code sets those variables
/// for itself as it starts. The main account's, whose program every account runs.
fn claude_file(agent: &Known, paths: &Paths) -> Option<PathBuf> {
    let file = paths.claude_home().join("settings.json");
    let text = std::fs::read_to_string(&file).ok()?;
    let settings: Value = serde_json::from_str(&text).ok()?;
    let env = settings.get("env")?;
    let set = |name: &&str| match env.get(name) {
        Some(Value::String(value)) => is_on(value),
        Some(value) => is_on(&value.to_string()),
        None => false,
    };
    agent.updates_off.iter().any(set).then_some(file)
}

/// Whether a variable with this value turns something on, as the agents read theirs.
fn is_on(value: &str) -> bool {
    let value = value.trim().to_lowercase();
    !matches!(value.as_str(), "" | "0" | "false" | "no" | "off" | "null")
}

/// `file` as it is shown, with `~` for the home folder.
fn from_home(file: &Path) -> String {
    let home = std::env::home_dir();
    let within = home.and_then(|home| Some(file.strip_prefix(home).ok()?.to_path_buf()));
    within.map_or_else(
        || file.display().to_string(),
        |within| format!("~/{}", within.display()),
    )
}

/// The version in what a program answers to `--version`: its first word that begins with a digit,
/// a `v` before it aside.
fn version_in(answer: &str) -> Option<String> {
    let words = plain(answer);
    let bare = |word: &str| word.strip_prefix('v').unwrap_or(word).to_string();
    let mut words = words.split_whitespace().map(bare);
    words.find(|word| word.starts_with(|first: char| first.is_ascii_digit()))
}

/// What `brew outdated --json=v2` answers.
#[derive(Debug, Deserialize)]
struct Outdated {
    #[serde(default)]
    formulae: Vec<Newer>,
    #[serde(default)]
    casks: Vec<Newer>,
}

/// One program of which Homebrew has a newer version.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct Newer {
    current_version: String,
    #[serde(default)]
    pinned: bool,
    /// The version it is pinned at.
    #[serde(default)]
    pinned_version: Option<String>,
}

/// A Homebrew, and what it is asked about.
struct Brew {
    program: PathBuf,
    package: Package,
}

impl Brew {
    /// `brew verb`, with `flags`, for the package: a command for a shell, with its variables.
    fn command(&self, verb: &str, flags: &[&str]) -> (String, Vec<(String, String)>) {
        let cask = self.package.cask.then_some("--cask");
        let args = std::iter::once(verb)
            .chain(cask)
            .chain(flags.iter().copied());
        let args = args.chain(std::iter::once(self.package.name));
        let args: Vec<String> = args.map(String::from).collect();
        argv_for_shell(&self.program, &args)
    }

    /// `brew upgrade`, which is not to update Homebrew itself first, whatever is set outside.
    fn upgrade(&self) -> (String, Vec<(String, String)>) {
        let (command, mut env) = self.command("upgrade", &[]);
        env.push(("HOMEBREW_NO_AUTO_UPDATE".to_string(), "1".to_string()));
        (command, env)
    }
}

impl Core {
    /// What updates `agent`'s program, and why it is left alone, if it is; neither while it is not
    /// installed. `config` is `agents.toml` as a table.
    pub(super) fn updated_how(
        &self,
        agent: &Known,
        config: &Table,
    ) -> (Option<UpdateMethod>, Option<UpkeepHeld>) {
        let runs = if agent.built_in || config.contains_key(agent.id) {
            self.runs(agent, config)
        } else {
            find_program(agent.program, &self.tool_dirs).map(Runs::found)
        };
        let Some(runs) = runs else {
            return (None, None);
        };
        let held = |why| Some(UpkeepHeld { why, place: None });
        if runs.custom {
            return (None, held(UpkeepWhy::CustomCommand));
        }
        let Some(installed) = Installed::of(agent, &runs.program) else {
            return (None, held(UpkeepWhy::UnknownInstall));
        };
        let held = self.own_setting(agent).map(|place| UpkeepHeld {
            why: UpkeepWhy::OwnSetting,
            place: Some(place),
        });
        (Some(installed.method()), held)
    }

    /// Where the user turned `agent`'s own updates off, if they did: their variables count where
    /// Swarmed has them, and where their shell said that it does.
    fn own_setting(&self, agent: &Known) -> Option<String> {
        let Upkeep { own, shell, .. } = &self.upkeep;
        own_setting(agent, &self.paths, &|name| {
            own(name).is_some_and(|value| is_on(&value)) || shell.var(name).is_some_and(is_on)
        })
    }

    /// Updates `agent`'s program if its time has come and it is one Swarmed updates; or if a newer
    /// version waited for its sessions to end and none runs now. Not while it is unknown whether the
    /// user turned its updates off, as their shell has not answered yet: at a later look then.
    pub(super) async fn update_due(&self, agent: &'static Known) -> Result<()> {
        if self.upkeep.shell.is_asked() {
            return Ok(());
        }
        let runs = self.upkeep_runs(agent).filter(|runs| !runs.custom);
        let Some(runs) = runs.filter(|_| self.own_setting(agent).is_none()) else {
            return Ok(());
        };
        let Some(installed) = Installed::of(agent, &runs.program) else {
            return Ok(());
        };
        let kept = self.store().upkeep(agent.id, Kind::Update)?;
        let now = seconds_now();
        let due = |kept: &Kept| kept.is_due(now) || (kept.waits() && !self.agent_runs(agent.id));
        if !kept.as_ref().is_none_or(due) {
            return Ok(());
        }
        let Some(claim) = self.upkeep_claim((agent.id, Kind::Update), kept, None)? else {
            return Ok(());
        };
        let ended = self.updated(agent, &runs, installed).await;
        self.upkeep_end(&claim, ended)
    }

    /// Brings `agent`'s program up to date, however it was installed.
    async fn updated(&self, agent: &'static Known, runs: &Runs, installed: Installed) -> Ended {
        let from = self.version_of(&installed, runs).await?;
        match installed.by {
            By::Itself(args, _) => self.updated_by_itself(agent, runs, args, from).await,
            By::Homebrew(package) => {
                let brew = Brew {
                    program: installed.prefix.join("bin").join("brew"),
                    package: *package,
                };
                self.updated_by_homebrew(agent, runs, &brew, from).await
            }
        }
    }

    /// Has the program update itself, from version `from`.
    async fn updated_by_itself(
        &self,
        agent: &Known,
        runs: &Runs,
        args: &[&str],
        from: String,
    ) -> Ended {
        let args: Vec<String> = args.iter().map(ToString::to_string).collect();
        let (command, env) = argv_for_shell(&runs.program, &args);
        self.ran(&command, &env).await?;
        let to = self.version_now(agent, runs).await?;
        if from == to {
            return Ok(UpkeepOutcome::Current { version: to });
        }
        Ok(UpkeepOutcome::Updated { from, to })
    }

    /// Has Homebrew update the program, from version `from`, in the steps the module comment gives.
    async fn updated_by_homebrew(
        &self,
        agent: &Known,
        runs: &Runs,
        brew: &Brew,
        from: String,
    ) -> Ended {
        let Some(newer) = self.outdated(brew).await? else {
            return Ok(UpkeepOutcome::Current { version: from });
        };
        if newer.pinned {
            let version = newer.pinned_version.unwrap_or(from);
            return Ok(UpkeepOutcome::Pinned { version });
        }
        let waits = Ok(UpkeepOutcome::Waiting {
            version: newer.current_version,
        });
        if self.agent_runs(agent.id) {
            return waits;
        }
        self.still_goes_on()?;
        let (fetch, env) = brew.command("fetch", &[]);
        self.ran(&fetch, &env).await?;
        self.still_goes_on()?;
        // Held until the version that is there now was read.
        let Some(mut held) = claim_agent(&self.paths, agent.id)? else {
            return waits;
        };
        if self.agent_runs(agent.id) {
            return waits;
        }
        // Once more: whatever comes after this, the swap is not cut off.
        self.still_goes_on()?;
        self.swapped(brew, &mut held).await?;
        let to = self.version_now(agent, runs).await?;
        drop(held);
        if from == to {
            let stays = format!("Homebrew ended well, but it is still at {from}");
            return Err(Unfinished::Failed(stays));
        }
        Ok(UpkeepOutcome::Updated { from, to })
    }

    /// Has Homebrew put the new version in place, with the lock `held` lent to it: that stays held
    /// until Homebrew has ended, also if Swarmed does first, which neither ends it nor breaks it off.
    async fn swapped(
        &self,
        brew: &Brew,
        held: &mut AgentHeld,
    ) -> std::result::Result<(), Unfinished> {
        let (upgrade, env) = brew.upgrade();
        let folder = std::env::temp_dir();
        let swap = Outliving::start("update", &upgrade, &folder, &env, held.lent()?)?;
        let printed = Printed::default();
        let keep = |line: &str| printed.keep(&plain(line));
        let ended = swap.ended((self.upkeep.limit, self.upkeep.grace), &keep);
        let ended = ended.await;
        held.given_back();
        self.how_it_went(ended, &printed)
    }

    /// What a command came to, which `printed` this: `None` when it was ended for taking too long.
    fn how_it_went(
        &self,
        ended: Option<Result<()>>,
        printed: &Printed,
    ) -> std::result::Result<(), Unfinished> {
        let ended = ended.ok_or_else(|| {
            let minutes = self.upkeep.limit.as_secs().div_ceil(60);
            Unfinished::Failed(format!(
                "it was not done after {minutes} minutes, and was ended"
            ))
        })?;
        ended.map_err(|error| Unfinished::Failed(why(&error, printed)))
    }

    /// What Homebrew has newer of a package, if anything.
    async fn outdated(&self, brew: &Brew) -> std::result::Result<Option<Newer>, Unfinished> {
        // Apart from all else it prints, which a failure is told by.
        let answer = tempfile::NamedTempFile::new().map_err(Error::from)?;
        // Of a cask that updates itself, as Claude Code's `claude-code@latest` says it does,
        // Homebrew says nothing unless it is asked to.
        let flags: &[&str] = if brew.package.cask {
            &["--json=v2", "--greedy-auto-updates"]
        } else {
            &["--json=v2"]
        };
        let (command, mut env) = brew.command("outdated", flags);
        let path = answer.path().to_string_lossy().into_owned();
        env.push(("SWARMED_ANSWER".to_string(), path));
        let command = format!("{command} >\"$SWARMED_ANSWER\"");
        let ran = self.ran(&command, &env).await;
        let text = std::fs::read_to_string(answer.path()).unwrap_or_default();
        let answer: Option<Outdated> = serde_json::from_str(&text).ok();
        let newer = answer.map(|answer| answer.formulae.into_iter().chain(answer.casks).next());
        match (newer, ran) {
            // It ends with 1 when it has something to say.
            (Some(Some(newer)), Ok(()) | Err(Unfinished::Failed(_))) => Ok(Some(newer)),
            (_, Err(unfinished)) => Err(unfinished),
            (Some(None), Ok(())) => Ok(None),
            (None, Ok(())) => Err(Unfinished::Failed(
                "Homebrew did not say whether there is a newer version".to_string(),
            )),
        }
    }

    /// Nothing while looks go on; else that this one is over.
    fn still_goes_on(&self) -> std::result::Result<(), Unfinished> {
        if self.upkeep_goes_on() {
            Ok(())
        } else {
            Err(Unfinished::Stopped)
        }
    }

    /// Runs a command with a shell, for as long as one may take and Swarmed does not quit.
    async fn ran(
        &self,
        command: &str,
        env: &[(String, String)],
    ) -> std::result::Result<(), Unfinished> {
        let printed = Printed::default();
        let keep = |line: &str| printed.keep(&plain(line));
        let over = async {
            tokio::select! {
                () = tokio::time::sleep(self.upkeep.limit) => {}
                () = self.upkeep.left() => {}
            }
        };
        let folder = std::env::temp_dir();
        let ended = hooks::run_until(over, "update", command, &folder, env, &keep).await;
        if ended.is_none() && *self.upkeep.leaving.borrow() {
            return Err(Unfinished::Stopped);
        }
        self.how_it_went(ended, &printed)
    }

    /// The version `installed`, which `runs` starts, is at.
    async fn version_of(
        &self,
        installed: &Installed,
        runs: &Runs,
    ) -> std::result::Result<String, Unfinished> {
        let version = match installed.by {
            By::Itself(_, Version::Asked) => {
                let asking = version_said(&runs.program);
                self.upkeep.unless_leaving(asking).await?
            }
            By::Itself(_, Version::InPath) | By::Homebrew(_) => installed.version.clone(),
        };
        version.ok_or_else(|| Unfinished::Failed("its version could not be read".to_string()))
    }

    /// The version `agent`'s program is at after an update, which must have left it where one of the
    /// known ways of installing it does.
    async fn version_now(
        &self,
        agent: &Known,
        runs: &Runs,
    ) -> std::result::Result<String, Unfinished> {
        let Some(installed) = Installed::of(agent, &runs.program) else {
            return Err(Unfinished::Failed(format!(
                "the update ended well, but `{}` is not where it was installed any more",
                agent.program
            )));
        };
        self.version_of(&installed, runs).await
    }
}

/// The version `program` says it is at, if it says one in time.
async fn version_said(program: &Path) -> std::result::Result<Option<String>, Unfinished> {
    let asking = Command::new(program)
        .arg("--version")
        .current_dir(std::env::temp_dir())
        .env("PATH", shellenv::path())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let Ok(answer) = tokio::time::timeout(VERSION_LIMIT, asking).await else {
        let late = "it did not say its version in time";
        return Err(Unfinished::Failed(late.to_string()));
    };
    let answer = answer.map_err(Error::from)?;
    Ok(version_in(&String::from_utf8_lossy(&answer.stdout)))
}

/// Why a command failed: what it said of it, else how it ended.
fn why(error: &Error, printed: &Printed) -> String {
    printed.said().unwrap_or_else(|| match error {
        Error::HookFailed { status, .. } => format!("it ended with {status} and did not say why"),
        error => error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::own_config::tests::paths_in;

    /// How `agent`'s program at the real path `real` is updated: with which arguments of its own, or
    /// with which `brew` of which package; and the version its path says.
    fn updated_by(agent: &str, real: &str) -> Option<(String, Option<String>)> {
        let agent = known(agent).expect("known");
        let found = |way| Installed::by(way, Path::new(real));
        let installed = agent.updates.iter().find_map(found)?;
        let by = match installed.by {
            By::Itself(args, _) => args.join(" "),
            By::Homebrew(package) => {
                let program = installed.prefix.join("bin/brew");
                let brew = Brew {
                    program: program.clone(),
                    package: *package,
                };
                let (_, env) = brew.command("upgrade", &[]);
                let args = env.iter().map(|(_, value)| value.as_str());
                args.collect::<Vec<_>>().join(" ")
            }
        };
        let in_path = !matches!(installed.by, By::Itself(_, Version::Asked));
        Some((by, installed.version.filter(|_| in_path)))
    }

    /// Told by what it is given, and not by what Homebrew then has, which may be set outside too.
    #[test]
    fn homebrew_is_kept_from_updating_itself_only_as_it_puts_a_version_in_place() {
        let real = Path::new("/opt/homebrew/Cellar/codex-acp/2.7.0/bin/codex-acp");
        let found = |way| Installed::by(way, real);
        let codex = known("codex").expect("known");
        let installed = codex.updates.iter().find_map(found).expect("Homebrew's");
        let By::Homebrew(package) = installed.by else {
            panic!("Homebrew updates what is in its Cellar");
        };
        let brew = Brew {
            program: installed.prefix.join("bin/brew"),
            package: *package,
        };
        let not_first = ("HOMEBREW_NO_AUTO_UPDATE".to_string(), "1".to_string());
        assert!(brew.upgrade().1.contains(&not_first));
        for verb in ["outdated", "fetch"] {
            assert!(!brew.command(verb, &[]).1.contains(&not_first), "{verb}");
        }
    }

    #[test]
    fn how_an_agent_was_installed_is_told_by_where_its_program_is() {
        for (agent, real, by, version) in [
            (
                "claude",
                "/x/me/.local/share/claude/versions/2.1.401",
                "update",
                Some("2.1.401"),
            ),
            (
                "claude",
                "/opt/homebrew/Caskroom/claude-code/2.1.390/claude",
                "/opt/homebrew/bin/brew upgrade --cask claude-code",
                Some("2.1.390"),
            ),
            (
                "claude",
                "/opt/homebrew/Caskroom/claude-code@latest/2.1.401/claude",
                "/opt/homebrew/bin/brew upgrade --cask claude-code@latest",
                Some("2.1.401"),
            ),
            (
                "codex",
                "/usr/local/Cellar/codex-acp/0.24.0_1/bin/codex-acp",
                "/usr/local/bin/brew upgrade codex-acp",
                Some("0.24.0_1"),
            ),
            (
                "opencode",
                "/home/linuxbrew/.linuxbrew/Cellar/opencode-v2/2.3.1/bin/opencode",
                "/home/linuxbrew/.linuxbrew/bin/brew upgrade anomalyco/tap/opencode-v2",
                Some("2.3.1"),
            ),
            ("antigravity", "/x/me/.local/bin/agy", "update", None),
            (
                "grok",
                "/x/me/.grok/downloads/grok-macos-aarch64",
                "update",
                None,
            ),
            (
                "cursor",
                "/x/me/.local/share/cursor-agent/versions/2026.11.22-ab/cursor-agent",
                "update",
                Some("2026.11.22-ab"),
            ),
        ] {
            let expected = (by.to_string(), version.map(String::from));
            assert_eq!(updated_by(agent, real), Some(expected), "{real}");
        }
        // Every way listed is tried above.
        let ways: usize = KNOWN.iter().map(|agent| agent.updates.len()).sum();
        assert_eq!(ways, 8);
        for (agent, real) in [
            (
                "claude",
                "/x/me/.nvm/versions/node/v24/lib/node_modules/@anthropic-ai/claude-code/cli.js",
            ),
            ("claude", "/x/me/.claude/local/claude"),
            ("claude", "/opt/homebrew/Caskroom/claude-code-old/2/claude"),
            ("codex", "/x/me/.cargo/bin/codex-acp"),
            ("codex", "/opt/homebrew/Cellar/codex/1.0/bin/codex-acp"),
            ("opencode", "/opt/homebrew/Cellar/opencode/1.9/bin/opencode"),
            ("opencode", "/x/me/.opencode/bin/opencode"),
            ("antigravity", "/usr/local/bin/agy"),
            ("grok", "/x/me/downloads/grok"),
            ("cursor", "/x/me/cursor-agent/versions/1/cursor-agent"),
        ] {
            assert_eq!(updated_by(agent, real), None, "{real}");
        }
    }

    #[test]
    fn an_agent_of_the_users_own_is_known_by_the_program_its_command_is() {
        let dir = tempfile::tempdir().expect("temp dir");
        let paths = paths_in(dir.path());
        let at = |path: &str| dir.path().join(path);
        for program in [
            "Cellar/codex-acp/2.7.0/bin/codex-acp",
            "Cellar/another/1.0/bin/codex-acp",
            "mine.sh",
        ] {
            std::fs::create_dir_all(at(program).parent().expect("a folder")).expect("folder");
            std::fs::write(at(program), "").expect("written");
        }
        std::fs::create_dir(at("bin")).expect("folder");
        let program = at("Cellar/codex-acp/2.7.0/bin/codex-acp");
        std::os::unix::fs::symlink(program, at("bin/codex-acp")).expect("linked");
        std::os::unix::fs::symlink(at("bin/codex-acp"), at("bin/mine")).expect("linked");
        let named =
            |id: &str, command: &Path| format!("[{id}]\ncommand = \"{}\"\n", command.display());
        let agents = [
            named("by-path", &at("bin/codex-acp")),
            named("by-link", &at("bin/mine")),
            named("by-name", Path::new("codex-acp")),
            named("in-between", &at("gone/codex-acp")),
            named("another", &at("Cellar/another/1.0/bin/codex-acp")),
            named("by-script", &at("mine.sh")),
            "[nothing]\n".to_string(),
            named("claude", &at("bin/codex-acp")),
        ];
        std::fs::write(paths.agents_config(), agents.concat()).expect("written");
        for (id, program) in [
            ("by-path", "codex"),
            ("by-link", "codex"),
            ("by-name", "codex"),
            // While Homebrew replaces it, the program is not there for a moment.
            ("in-between", "codex"),
            ("another", "another"),
            ("by-script", "by-script"),
            ("nothing", "nothing"),
            ("not-there", "not-there"),
            // What Swarmed itself knows is what it is.
            ("claude", "claude"),
        ] {
            assert_eq!(program_of(&paths, id), program, "{id}");
        }
    }

    /// Where `agent`'s own updates are turned off, with `value` for the variable `name`.
    fn off_with(paths: &Paths, agent: &str, (name, value): (&str, &str)) -> Option<String> {
        let on = |asked: &str| asked == name && is_on(value);
        own_setting(known(agent).expect("known"), paths, &on)
    }

    #[test]
    fn an_agents_own_updates_are_off_by_its_variable_or_its_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let paths = paths_in(dir.path());
        for (agent, name) in [
            ("claude", "DISABLE_AUTOUPDATER"),
            ("claude", "DISABLE_UPDATES"),
            ("opencode", "OPENCODE_DISABLE_AUTOUPDATE"),
            ("antigravity", "AGY_CLI_DISABLE_AUTO_UPDATE"),
            ("grok", "GROK_DISABLE_AUTOUPDATER"),
        ] {
            let found = off_with(&paths, agent, (name, "1"));
            assert_eq!(found, Some(name.to_string()), "{agent}");
            assert_eq!(off_with(&paths, agent, (name, "0")), None, "{agent}");
        }
        // Another agent's says nothing of this one.
        let another = ("DISABLE_AUTOUPDATER", "1");
        assert_eq!(off_with(&paths, "codex", another), None);
        assert!(["1", "true", "TRUE", "yes"].into_iter().all(is_on));
        assert!(!["", "0", "false", " No ", "off"].into_iter().any(is_on));

        // Claude Code sets what its settings hold for itself.
        let file = paths.claude_home().join("settings.json");
        std::fs::create_dir_all(paths.claude_home()).expect("folder");
        for (text, held) in [
            (r#"{ "env": { "DISABLE_AUTOUPDATER": "1" } }"#, true),
            (r#"{ "env": { "DISABLE_UPDATES": true } }"#, true),
            (r#"{ "env": { "DISABLE_AUTOUPDATER": "0" } }"#, false),
            (r#"{ "env": { "OTHER": "1" } }"#, false),
            (r#"{ "autoUpdates": false }"#, false),
            ("not json", false),
        ] {
            std::fs::write(&file, text).expect("written");
            let expected = held.then(|| file.display().to_string());
            let found = off_with(&paths, "claude", ("OTHER", "1"));
            assert_eq!(found, expected, "{text}");
        }
    }

    #[test]
    fn a_file_in_the_home_folder_is_shown_from_there() {
        let home = std::env::home_dir().expect("a home folder");
        let file = home.join(".grok/config.toml");
        assert_eq!(from_home(&file), "~/.grok/config.toml");
        assert_eq!(from_home(Path::new("/etc/x.toml")), "/etc/x.toml");
    }

    #[test]
    fn a_version_is_the_first_word_that_begins_with_a_digit() {
        for (answer, version) in [
            ("1.5.2\n", Some("1.5.2")),
            ("grok 0.3.11 (abc123)", Some("0.3.11")),
            ("agy version v1.5.0", Some("1.5.0")),
            ("\u{1b}[1mgrok\u{1b}[0m \u{1b}[32m2.0\u{1b}[0m", Some("2.0")),
            ("no such option", None),
            ("", None),
        ] {
            assert_eq!(version_in(answer).as_deref(), version, "{answer:?}");
        }
    }
}
