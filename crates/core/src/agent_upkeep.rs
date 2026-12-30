//! The agents kept up to date by themselves: their programs, and which models they offer (#958).
//!
//! An agent's program goes stale unless the user updates it, and a model that is new shows up in a
//! new chat only once somebody asked the agent again. So Swarmed does both once a day, while
//! `Settings::agent_updates` is on, which it is unless the user turns it off:
//!
//! - **What is updated.** An agent of `KNOWN` (`agent_setup.rs`) that is installed and set up, whose
//!   program came by one of the ways its entry lists, told by where the program really is. How each
//!   is updated, and when it is left alone, is in `updating.rs`; [`AgentUpkeep`] says it to front
//!   ends. An agent left alone still has its models read.
//! - **Which models are read,** and what has them read before their day comes, is in `reading.rs`.
//! - **One Swarmed looks**, the one that keeps house ([`follow_agent_upkeep`]): first half a minute
//!   after it started, then every minute, by the wall clock. However long the Mac slept or Swarmed
//!   was closed, what is overdue is done once.
//! - **One attempt.** When an agent is next looked at is in the database (`agent_upkeep`,
//!   `store.rs`), and whoever looks moves that a day ahead first, in one statement that changes
//!   nothing if another did so meanwhile. So two Swarmeds never run one updater at once, and one that
//!   crashes does not run it again at each launch.
//! - **One thing at a time:** agent after agent, its program before its models. The setting is read
//!   again before each step, and a step that it ends is as if it had not begun. An update that
//!   changed the version has the models read right after it.
//! - **A failure** is tried again after an hour, then after four, then daily, and Settings says what
//!   the program said of it, as plain text. Of what went well only the versions are kept.
//! - **An update that waits** for the agent's sessions to end goes in at the first look that finds
//!   none.
//! - **As Swarmed quits** ([`Core::leave`]) what runs is ended, and done again after the next
//!   launch. Only Homebrew putting a new version in place is waited for, [`SWAP_WAIT`] at most: cut
//!   off there, it could leave the agent without a program.
//! - **What a look left running** when its Swarmed crashed is a failure, said so by the next one that
//!   keeps house.
//! - **Every front end follows:** each change is told as `ConfigChanged { kind: "models" }`, here and,
//!   by the row, in other Swarmeds (`elsewhere.rs`).
//!
//! Agents cannot turn it on or off through `configure`: it runs programs.

use std::sync::Weak;
use std::time::Duration;

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use tokio::time::MissedTickBehavior;
use toml::Table;

use crate::Core;
use crate::account_usage::seconds_now;
use crate::agent_setup::{KNOWN, Known, Runs, read_config};
use crate::claude_models::models_changed;
use crate::error::Result;
use crate::installers::installer_said;
use crate::plain_text::plain;
use crate::store::Store;

pub(crate) mod reading;
pub(crate) mod updating;

/// How long after its start a Swarmed looks for the first time: once what it starts with is done.
const FIRST_LOOK: Duration = Duration::from_secs(30);

/// How often [`follow_agent_upkeep`] looks.
const LOOK_EVERY: Duration = Duration::from_mins(1);

/// How long a command may take, such as an updater that downloads a new version.
const COMMAND_LIMIT: Duration = Duration::from_mins(10);

/// How long quitting waits for Homebrew to put a new version in place.
const SWAP_WAIT: Duration = Duration::from_secs(20);

/// An hour and a day, in seconds.
const HOUR: i64 = 3_600;
const DAY: i64 = 86_400;

/// How Swarmed keeps an agent up to date by itself, while `Settings::agent_updates` is on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AgentUpkeep {
    /// What updates its program; `None` where nothing Swarmed knows does.
    pub method: Option<UpdateMethod>,
    /// Why its program is left alone; `None` where it is not.
    pub held: Option<UpkeepHeld>,
    /// How the last look for a newer version went; `None` before the first.
    pub update: Option<UpkeepLook>,
    /// How the last reading of its models went; `None` before the first.
    pub models: Option<UpkeepLook>,
}

/// What updates an agent's program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateMethod {
    /// Its own command.
    Itself,
    /// Homebrew, once no session runs on it.
    Homebrew,
}

/// Why an agent's program is left as it is, though its models are read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpkeepHeld {
    /// The reason.
    pub why: UpkeepWhy,
    /// Where [`UpkeepWhy::OwnSetting`] is said: a file, or the name of a variable.
    pub place: Option<String>,
}

/// The reasons an agent's program is left as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpkeepWhy {
    /// The user turned its own updates off.
    OwnSetting,
    /// It runs on a command of the user's own, in `agents.toml`.
    CustomCommand,
    /// It was installed in a way Swarmed does not know how to update.
    UnknownInstall,
}

/// How a look at an agent's program or its models went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpkeepLook {
    /// When it ended, or began while it runs, in seconds since 1970.
    pub at: i64,
    /// What came of it.
    pub outcome: UpkeepOutcome,
}

/// What came of a look at an agent's program or its models.
///
/// Kept as JSON, so its kinds are only added, never renamed: one a newer Swarmed wrote is
/// [`UpkeepOutcome::Other`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UpkeepOutcome {
    /// It goes on now.
    Running,
    /// There is no newer version.
    Current {
        /// The version it is at.
        version: String,
    },
    /// The program was updated.
    Updated {
        /// The version it was at.
        from: String,
        /// The version it is at now.
        to: String,
    },
    /// There is a newer version, which goes in once no session runs on the agent.
    Waiting {
        /// The newer version.
        version: String,
    },
    /// The user pinned it in Homebrew.
    Pinned {
        /// The version it is pinned at.
        version: String,
    },
    /// Its models were read.
    Read,
    /// It failed.
    Failed {
        /// Why, in the program's own words where it said any: plain text.
        reason: String,
        /// When it is tried again, in seconds since 1970.
        retry_at: i64,
    },
    /// One this version does not know.
    #[serde(other)]
    Other,
}

/// What of an agent is looked at, each with a time of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Whether there is a newer version of its program.
    Update,
    /// Which models it offers.
    Models,
}

impl Kind {
    /// As it is kept.
    fn as_str(self) -> &'static str {
        match self {
            Self::Update => "update",
            Self::Models => "models",
        }
    }
}

/// What is kept of one [`Kind`] of look at one agent.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Kept {
    /// When it is next looked at, in seconds since 1970.
    due_at: i64,
    /// How often it failed in a row.
    tries: i64,
    /// An [`UpkeepLook`], as JSON.
    result: Option<String>,
    /// The files its models were read with (`reading.rs`).
    mark: Option<String>,
}

impl Kept {
    /// How the last look went, where this version can read it.
    fn look(&self) -> Option<UpkeepLook> {
        serde_json::from_str(self.result.as_deref()?).ok()
    }

    /// Whether its time has come. One more than a day ahead was set by a clock that was wrong.
    fn is_due(&self, now: i64) -> bool {
        self.due_at <= now || self.due_at > now + DAY
    }

    /// Whether a newer version waits for the agent's sessions to end.
    fn waits(&self) -> bool {
        let look = self.look();
        look.is_some_and(|look| matches!(look.outcome, UpkeepOutcome::Waiting { .. }))
    }
}

/// A look at one agent that this process alone makes ([`Core::upkeep_claim`]).
#[derive(Debug)]
struct Claim {
    agent: &'static str,
    kind: Kind,
    /// What was kept before.
    before: Option<Kept>,
    /// How often it failed in a row until now.
    tries: i64,
}

/// Why a look came to nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Unfinished {
    /// It failed, for this reason.
    Failed(String),
    /// The setting was turned off or Swarmed quits: as if it had not begun.
    Stopped,
}

impl From<crate::Error> for Unfinished {
    fn from(error: crate::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

/// How a look ends.
type Ended = std::result::Result<UpkeepOutcome, Unfinished>;

/// The looks this process makes.
#[derive(Debug)]
pub(crate) struct Upkeep {
    /// Held while a look goes on: there is one at a time.
    looking: tokio::sync::Mutex<()>,
    /// Whether this Swarmed quits.
    leaving: watch::Sender<bool>,
    /// How long a command may take.
    limit: Duration,
}

impl Default for Upkeep {
    fn default() -> Self {
        Self {
            looking: tokio::sync::Mutex::default(),
            leaving: watch::Sender::new(false),
            limit: COMMAND_LIMIT,
        }
    }
}

impl Upkeep {
    /// Comes back once this Swarmed quits.
    async fn left(&self) {
        let mut leaving = self.leaving.subscribe();
        // The sender is there for as long as `self` is.
        leaving.wait_for(|leaving| *leaving).await.ok();
    }

    /// What `work` comes to, unless Swarmed quits first, which ends it.
    async fn unless_leaving<T>(
        &self,
        work: impl Future<Output = std::result::Result<T, Unfinished>>,
    ) -> std::result::Result<T, Unfinished> {
        tokio::select! {
            done = work => done,
            () = self.left() => Err(Unfinished::Stopped),
        }
    }
}

/// How long after failing for the `tries`th time in a row it is tried again, in seconds.
fn retry_after(tries: i64) -> i64 {
    match tries {
        ..=1 => HOUR,
        2 => 4 * HOUR,
        _ => DAY,
    }
}

/// `reason` for the user to read: plain text on one line, of a length a line can hold.
fn said(reason: &str) -> String {
    let reason = plain(reason);
    installer_said(std::iter::once(reason.as_str())).unwrap_or_else(|| "it did not say why".into())
}

impl Store {
    /// What is kept of `kind` for `agent`; `None` before the first look.
    fn upkeep(&self, agent: &str, kind: Kind) -> Result<Option<Kept>> {
        let sql = "SELECT due_at, tries, result, mark FROM agent_upkeep \
                   WHERE agent = ?1 AND kind = ?2";
        let row = self
            .conn
            .query_row(sql, params![agent, kind.as_str()], |row| {
                Ok(Kept {
                    due_at: row.get(0)?,
                    tries: row.get(1)?,
                    result: row.get(2)?,
                    mark: row.get(3)?,
                })
            });
        Ok(row.optional()?)
    }

    /// Puts `next` in place of what is kept of `kind` for `agent`, unless that is not `before` any
    /// more, by when it was due: another did so meanwhile. Whether it did.
    fn upkeep_moved(
        &self,
        (agent, kind): (&str, Kind),
        before: Option<&Kept>,
        next: &Kept,
    ) -> Result<bool> {
        let changed = self.conn.execute(
            "INSERT INTO agent_upkeep (agent, kind, due_at, tries, result, mark) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT (agent, kind) DO UPDATE SET \
             due_at = excluded.due_at, tries = excluded.tries, result = excluded.result, \
             mark = excluded.mark WHERE due_at = ?7",
            params![
                agent,
                kind.as_str(),
                next.due_at,
                next.tries,
                next.result,
                next.mark,
                before.map(|before| before.due_at)
            ],
        )?;
        Ok(changed > 0)
    }

    /// Writes down how a look at `agent` ended, and when the next is, if it is not when it was.
    fn upkeep_ended(
        &self,
        (agent, kind): (&str, Kind),
        look: &UpkeepLook,
        (tries, due_at): (i64, Option<i64>),
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE agent_upkeep SET result = ?3, tries = ?4, due_at = COALESCE(?5, due_at) \
             WHERE agent = ?1 AND kind = ?2",
            params![
                agent,
                kind.as_str(),
                serde_json::to_string(look)?,
                tries,
                due_at
            ],
        )?;
        Ok(())
    }

    /// Puts back what was kept before a look that came to nothing.
    fn upkeep_put_back(&self, claim: &Claim) -> Result<()> {
        let (agent, kind) = (claim.agent, claim.kind.as_str());
        let Some(before) = &claim.before else {
            let sql = "DELETE FROM agent_upkeep WHERE agent = ?1 AND kind = ?2";
            self.conn.execute(sql, params![agent, kind])?;
            return Ok(());
        };
        self.conn.execute(
            "UPDATE agent_upkeep SET due_at = ?3, tries = ?4, result = ?5, mark = ?6 \
             WHERE agent = ?1 AND kind = ?2",
            params![
                agent,
                kind,
                before.due_at,
                before.tries,
                before.result,
                before.mark
            ],
        )?;
        Ok(())
    }

    /// Has `kind` of `agent` looked at next, whenever that was to be.
    fn upkeep_due_now(&self, agent: &str, kind: Kind) -> Result<()> {
        let sql = "UPDATE agent_upkeep SET due_at = 0 WHERE agent = ?1 AND kind = ?2";
        self.conn.execute(sql, params![agent, kind.as_str()])?;
        Ok(())
    }
}

impl Core {
    /// How `agent` is kept up to date, by `config`, `agents.toml` as a table.
    pub(crate) fn upkeep_of(&self, agent: &Known, config: &Table) -> AgentUpkeep {
        let (method, held) = self.updated_how(agent, config);
        let store = self.store();
        let look = |kind| store.upkeep(agent.id, kind).ok().flatten()?.look();
        AgentUpkeep {
            method,
            held,
            update: look(Kind::Update),
            models: look(Kind::Models),
        }
    }

    /// Updates the agents' programs, and reads again which models they offer, where their time has
    /// come: nothing unless this Swarmed keeps house and `Settings::agent_updates` is on. Called
    /// every minute by [`follow_agent_upkeep`]; a call while another goes on does nothing.
    ///
    /// What fails for one agent is kept with it and holds back no other. The error is the first
    /// that kept a look from being written down.
    pub async fn agents_upkeep_due(&self) -> Result<()> {
        let Ok(_looking) = self.upkeep.looking.try_lock() else {
            return Ok(());
        };
        if !self.house_here() {
            return Ok(());
        }
        let mut looked = self.upkeep_settle();
        for agent in KNOWN {
            let updated = self.update_due(agent).await;
            let read = self.models_due(agent).await;
            looked = looked.and(updated).and(read);
        }
        looked
    }

    /// Whether looks go on: the setting is on, and Swarmed does not quit. Settings that cannot be
    /// read run nothing.
    fn upkeep_goes_on(&self) -> bool {
        let leaving = *self.upkeep.leaving.borrow();
        !leaving && self.settings().is_ok_and(|settings| settings.agent_updates)
    }

    /// What sessions on `agent` are started with, if looks go on and it is set up and there.
    fn upkeep_runs(&self, agent: &Known) -> Option<Runs> {
        if !self.upkeep_goes_on() {
            return None;
        }
        // An `agents.toml` that is no TOML sets up no agent; Claude Code goes on without it.
        let config = read_config(&self.paths.agents_config()).unwrap_or_default();
        self.runs(agent, &config)
    }

    /// Says of the looks a Swarmed left running that they failed: only the one that keeps house
    /// makes any, one after another, and this one makes none now.
    fn upkeep_settle(&self) -> Result<()> {
        let looks = KNOWN.iter();
        let looks = looks.flat_map(|agent| [(agent.id, Kind::Update), (agent.id, Kind::Models)]);
        let mut settled = false;
        for of in looks {
            settled |= self.upkeep_settled(of)?;
        }
        if settled {
            self.live.publish_apart(models_changed());
        }
        Ok(())
    }

    /// [`Core::upkeep_settle`] for one look. Whether there was anything to settle.
    fn upkeep_settled(&self, of: (&str, Kind)) -> Result<bool> {
        let store = self.store();
        let kept = store.upkeep(of.0, of.1)?;
        let look = kept.as_ref().and_then(Kept::look);
        let Some((kept, look)) = kept.zip(look) else {
            return Ok(false);
        };
        if look.outcome != UpkeepOutcome::Running {
            return Ok(false);
        }
        let tries = kept.tries + 1;
        let retry_at = look.at + retry_after(tries);
        let outcome = UpkeepOutcome::Failed {
            reason: "Swarmed ended before it was done".to_string(),
            retry_at,
        };
        let look = UpkeepLook { outcome, ..look };
        store.upkeep_ended(of, &look, (tries, Some(retry_at)))?;
        Ok(true)
    }

    /// Takes a look at `agent` on, whose `before` was read just now: its next is a day ahead from
    /// here on, whatever comes of this one. `None` if another took it on meanwhile. With `mark`, the
    /// files its models are read with now: others than before start the count of failures anew.
    fn upkeep_claim(
        &self,
        (agent, kind): (&'static str, Kind),
        before: Option<Kept>,
        mark: Option<String>,
    ) -> Result<Option<Claim>> {
        let now = seconds_now();
        let same = before.as_ref().filter(|before| before.mark == mark);
        let tries = same.map_or(0, |before| before.tries);
        let running = UpkeepLook {
            at: now,
            outcome: UpkeepOutcome::Running,
        };
        let next = Kept {
            due_at: now + DAY,
            tries,
            result: Some(serde_json::to_string(&running)?),
            mark,
        };
        let moved = self
            .store()
            .upkeep_moved((agent, kind), before.as_ref(), &next)?;
        if !moved {
            return Ok(None);
        }
        self.live.publish_apart(models_changed());
        Ok(Some(Claim {
            agent,
            kind,
            before,
            tries,
        }))
    }

    /// Writes down how a look ended, and tells front ends.
    fn upkeep_end(&self, claim: &Claim, ended: Ended) -> Result<()> {
        self.upkeep_written(claim, ended)?;
        self.live.publish_apart(models_changed());
        Ok(())
    }

    /// Writes down how a look ended, and when the next is.
    fn upkeep_written(&self, claim: &Claim, ended: Ended) -> Result<()> {
        let at = seconds_now();
        let of = (claim.agent, claim.kind);
        let store = self.store();
        let outcome = match ended {
            Ok(outcome) => outcome,
            Err(Unfinished::Stopped) => return store.upkeep_put_back(claim),
            Err(Unfinished::Failed(reason)) => {
                let tries = claim.tries + 1;
                let retry_at = at + retry_after(tries);
                let reason = said(&reason);
                let outcome = UpkeepOutcome::Failed { reason, retry_at };
                let look = UpkeepLook { at, outcome };
                return store.upkeep_ended(of, &look, (tries, Some(retry_at)));
            }
        };
        if matches!(outcome, UpkeepOutcome::Updated { .. }) {
            store.upkeep_due_now(claim.agent, Kind::Models)?;
        }
        store.upkeep_ended(of, &UpkeepLook { at, outcome }, (0, None))
    }

    /// Ends the look that goes on, as Swarmed quits, and lets none begin. Homebrew putting a new
    /// version in place is waited for instead, [`SWAP_WAIT`] at most.
    pub(crate) async fn upkeep_leave(&self) {
        self.upkeep.leaving.send_replace(true);
        let over = self.upkeep.looking.lock();
        tokio::time::timeout(SWAP_WAIT, over).await.ok();
    }
}

/// Keeps the agents up to date ([`Core::agents_upkeep_due`]) for as long as the core is there,
/// looking every minute: for a front end that stays, such as the app or `swarmed serve`.
///
/// Not in one that runs the scripted agent (`SWARMED_FAKE_AGENT`): trying Swarmed out changes none of
/// the real ones.
pub async fn follow_agent_upkeep(core: Weak<Core>) {
    if std::env::var_os("SWARMED_FAKE_AGENT").is_some() {
        return;
    }
    let first = tokio::time::Instant::now() + FIRST_LOOK;
    let mut looks = tokio::time::interval_at(first, LOOK_EVERY);
    // An update that took minutes is not made up for by looks at once.
    looks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        looks.tick().await;
        let Some(core) = core.upgrade() else {
            return;
        };
        // A look that could not be written down is made again when its time comes.
        core.agents_upkeep_due().await.ok();
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use serde_json::json;

    use super::*;
    use crate::agent::FakeBackend;
    use crate::own_config::tests::paths_in;

    const CURSOR: (&str, Kind) = ("cursor", Kind::Update);

    /// A core on data of its own in `dir`, with Cursor set up as `script`, whose program is where its
    /// installer puts it.
    fn with_cursor(dir: &Path, script: &str) -> Core {
        let folder = dir.join(".local/share/cursor-agent/versions/1.0");
        std::fs::create_dir_all(&folder).expect("test setup");
        let program = folder.join("cursor-agent");
        // Put there by a child process: one this process had open for writing could not be run on
        // Linux while a process another test started then still has it too.
        let source = dir.join("source");
        std::fs::write(&source, script).expect("test setup");
        let put = std::process::Command::new("install")
            .args(["-m", "755"])
            .args([&source, &program])
            .status();
        assert!(put.expect("test setup").success());
        let backend = Arc::new(FakeBackend::default());
        let mut core = Core::with_backend(paths_in(dir), backend).expect("opens");
        core.set_tool_dirs(vec![folder]);
        core.arrive().expect("keeps house");
        core.agent_configure("cursor", None).expect("sets up");
        core
    }

    #[test]
    fn front_ends_are_told_in_the_words_agreed() {
        let look = |outcome| Some(UpkeepLook { at: 7, outcome });
        let (from, to) = ("1.0".to_string(), "1.1".to_string());
        let upkeep = AgentUpkeep {
            method: Some(UpdateMethod::Homebrew),
            held: Some(UpkeepHeld {
                why: UpkeepWhy::OwnSetting,
                place: Some("~/x.toml".to_string()),
            }),
            update: look(UpkeepOutcome::Updated { from, to }),
            models: None,
        };
        let expected = json!({
            "method": "homebrew", "held": { "why": "own_setting", "place": "~/x.toml" },
            "update": { "at": 7, "outcome": { "kind": "updated", "from": "1.0", "to": "1.1" } },
            "models": null,
        });
        assert_eq!(serde_json::to_value(upkeep).expect("JSON"), expected);
        let nothing = json!({ "method": null, "held": null, "update": null, "models": null });
        let default = serde_json::to_value(AgentUpkeep::default());
        assert_eq!(default.expect("JSON"), nothing);
        assert_eq!(json!(UpdateMethod::Itself), json!("itself"));
        assert_eq!(json!(UpkeepWhy::CustomCommand), json!("custom_command"));
        assert_eq!(json!(UpkeepWhy::UnknownInstall), json!("unknown_install"));
        let version = || "2.0".to_string();
        let (reason, retry_at) = ("no network".to_string(), 9);
        for (outcome, said) in [
            (UpkeepOutcome::Running, json!({ "kind": "running" })),
            (
                UpkeepOutcome::Current { version: version() },
                json!({ "kind": "current", "version": "2.0" }),
            ),
            (
                UpkeepOutcome::Waiting { version: version() },
                json!({ "kind": "waiting", "version": "2.0" }),
            ),
            (
                UpkeepOutcome::Pinned { version: version() },
                json!({ "kind": "pinned", "version": "2.0" }),
            ),
            (UpkeepOutcome::Read, json!({ "kind": "read" })),
            (
                UpkeepOutcome::Failed { reason, retry_at },
                json!({ "kind": "failed", "reason": "no network", "retry_at": 9 }),
            ),
            (UpkeepOutcome::Other, json!({ "kind": "other" })),
        ] {
            assert_eq!(json!(outcome), said);
            let read: UpkeepOutcome = serde_json::from_value(said).expect("reads");
            assert_eq!(read, outcome);
        }
    }

    #[test]
    fn a_look_is_taken_on_once_by_whoever_comes_first() {
        let dir = tempfile::tempdir().expect("temp dir");
        let here = with_cursor(dir.path(), "#!/bin/sh\n");
        let backend = Arc::new(FakeBackend::default());
        let there = Core::with_backend(paths_in(dir.path()), backend).expect("opens");
        // Both read that it was never looked at, and then that its time has come.
        let first = here.upkeep_claim(CURSOR, None, None).expect("writes");
        assert!(first.is_some());
        let second = there.upkeep_claim(CURSOR, None, None).expect("writes");
        assert!(second.is_none(), "{second:?}");
        here.store()
            .upkeep_due_now(CURSOR.0, CURSOR.1)
            .expect("writes");
        let kept = || there.store().upkeep(CURSOR.0, CURSOR.1).expect("reads");
        let (mine, theirs) = (kept(), kept());
        assert!(mine.as_ref().is_some_and(|kept| kept.is_due(seconds_now())));
        let first = there.upkeep_claim(CURSOR, theirs, None).expect("writes");
        assert!(first.is_some());
        let second = here.upkeep_claim(CURSOR, mine, None).expect("writes");
        assert!(second.is_none(), "{second:?}");
        assert!(!kept().expect("there").is_due(seconds_now()));
    }

    #[test]
    fn a_time_too_far_ahead_was_set_by_a_wrong_clock() {
        let kept = |due_at| Kept {
            due_at,
            tries: 0,
            result: None,
            mark: None,
        };
        let now = 10 * DAY;
        assert!(kept(now).is_due(now));
        assert!(!kept(now + 1).is_due(now));
        assert!(!kept(now + DAY).is_due(now));
        assert!(kept(now + DAY + 1).is_due(now));
    }

    #[tokio::test]
    async fn an_update_that_takes_too_long_is_ended_with_all_it_started() {
        let dir = tempfile::tempdir().expect("temp dir");
        let started = dir.path().join("started");
        let script = format!(
            "#!/bin/sh\n[ \"$1\" = update ] || exit 1\nsleep 60 &\necho $! >'{}'\nwait\n",
            started.display()
        );
        let mut core = with_cursor(dir.path(), &script);
        core.upkeep.limit = Duration::from_secs(1);
        core.agents_upkeep_due().await.expect("looks");
        let kept = core.store().upkeep(CURSOR.0, CURSOR.1).expect("reads");
        let look = kept.and_then(|kept| kept.look()).expect("looked at");
        let expected = UpkeepOutcome::Failed {
            reason: "it was not done after 1 minutes, and was ended".to_string(),
            retry_at: look.at + HOUR,
        };
        assert_eq!(look.outcome, expected);
        let child = std::fs::read_to_string(started).expect("it began");
        let gone = tokio::time::timeout(Duration::from_secs(5), end_of(child.trim()));
        gone.await.expect("what it started is ended too");
    }

    /// Waits until the process `id` has gone.
    async fn end_of(id: &str) {
        while runs(id) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Whether the process `id` runs.
    fn runs(id: &str) -> bool {
        let asked = std::process::Command::new("kill")
            .args(["-0", id])
            .stderr(std::process::Stdio::null())
            .status();
        asked.expect("asks").success()
    }
}
