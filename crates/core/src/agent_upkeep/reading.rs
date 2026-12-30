//! Reading again which models an agent offers.
//!
//! **Whom it asks.** An ACP agent that knows its own models is asked, started as its sessions are:
//! with the command, arguments and variables its entry in `agents.toml` has, a command of the user's
//! own too (`agent_models_reread`, `agent_setup.rs`). Claude Code is asked for every account
//! (`claude_models.rs`), each account's list with the efforts its models take. OpenCode is not: the
//! user picks its models. What was offered stays when an agent cannot be asked.
//!
//! **When**, besides once a day and after an update of Swarmed's own:
//!
//! - **Its program changed on disk** since its models were last read, whoever changed it: it is
//!   another file, or that file has another time or size ([`Core::upkeep_mark`]). So an update made
//!   in a terminal counts, and one the agent made itself. Each look compares what is kept with the
//!   models, which only looks at files. For Codex the separate `codex` program counts too, where
//!   there is one (`Known::beside`): it was seen to know of a model that its adapter's own list
//!   lacked until it was asked again.
//! - **A session lists a model that is not offered** ([`listed`]). An ACP agent says as a session
//!   opens what it can run on. Its list is not taken over: a repository's own configuration may narrow
//!   it. It only has the models read at the next look, as at any other time, by the Swarmed that keeps
//!   house, whichever runs the session. Not within [`FRESH`] of the last time, so that an agent which
//!   lists more in one repository than it does when asked is not asked at every session; and not
//!   after a failure, which is tried again when its time comes.
//!
//! A reading by hand, in Settings or on the command line, that goes well takes the place of a failure
//! kept here. One of Claude Code's is of one account, and the failure may be another's: with more
//! accounts than the main one, all are read again at the next look, which says how they stand
//! ([`Core::upkeep_read_by_hand`]).

use std::path::Path;
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use super::{Core, Ended, Kept, Kind, Unfinished, UpkeepLook, UpkeepOutcome};
use crate::account_usage::seconds_now;
use crate::agent_setup::{Known, Models, Runs, find_program, known, models_listed, read_config};
use crate::agents::CLAUDE;
use crate::error::Result;
use crate::lock;
use crate::paths::Paths;
use crate::settings::Settings;
use crate::store::Store;

/// For how long after they were read an agent's models are not read again because a session listed
/// others, in seconds.
const FRESH: i64 = 600;

impl Core {
    /// Reads `agent`'s models if their time has come, or if its program changed since the last time.
    pub(super) async fn models_due(&self, agent: &'static Known) -> Result<()> {
        if matches!(agent.models, Models::OpenRouter(_)) {
            return Ok(());
        }
        let Some(runs) = self.upkeep_runs(agent) else {
            return Ok(());
        };
        let mark = Some(self.upkeep_mark(agent, &runs));
        let kept = self.store().upkeep(agent.id, Kind::Models)?;
        let now = seconds_now();
        let due = |kept: &Kept| kept.is_due(now) || kept.mark != mark;
        if !kept.as_ref().is_none_or(due) {
            return Ok(());
        }
        let Some(claim) = self.upkeep_claim((agent.id, Kind::Models), kept, mark)? else {
            return Ok(());
        };
        let reading = self.models_read(agent, &runs);
        let ended = self.upkeep.unless_leaving(reading).await;
        self.upkeep_end(&claim, ended)
    }

    /// Reads `agent`'s models, by asking what `runs` starts.
    async fn models_read(&self, agent: &Known, runs: &Runs) -> Ended {
        if matches!(agent.models, Models::BuiltIn) {
            self.claude_models_reread().await?;
        } else {
            let read = self.agent_models_reread(agent, runs).await?;
            read.map_err(Unfinished::Failed)?;
        }
        Ok(UpkeepOutcome::Read)
    }

    /// Reads Claude Code's models for every account, whatever becomes of one of them. The first that
    /// could not be read is the failure.
    async fn claude_models_reread(&self) -> std::result::Result<(), Unfinished> {
        let main = self.claude_models_read(None).await;
        let mut read = main.map(drop).map_err(Unfinished::from);
        for account in self.claude_account_names() {
            let next = self.claude_models_read(Some(&account)).await;
            let failed = |error| Unfinished::Failed(format!("account `{account}`: {error}"));
            read = read.and_then(|()| next.map(drop).map_err(failed));
        }
        read
    }

    /// What tells a change of the programs `agent`'s models depend on: each one's real path, the time
    /// of that file and its size.
    fn upkeep_mark(&self, agent: &Known, runs: &Runs) -> String {
        let beside = agent.beside.iter();
        let beside = beside.filter_map(|program| find_program(program, &self.tool_dirs));
        let programs = std::iter::once(runs.program.clone()).chain(beside);
        let marks: Vec<String> = programs.filter_map(|program| mark_of(&program)).collect();
        marks.join("\n")
    }

    /// Notes that `agent`'s models were read by hand: what was kept of a reading that failed is over.
    /// When they are next read by themselves stays. Nothing while they are being read. Of a Claude
    /// Code with several accounts one was read, and a failure stays until all are, at the next look.
    pub(crate) fn upkeep_read_by_hand(&self, agent: &str) -> Result<()> {
        let one_of_more = agent == CLAUDE && !self.claude_account_names().is_empty();
        let store = self.store();
        let kept = store.upkeep(agent, Kind::Models)?;
        let look = kept.as_ref().and_then(Kept::look);
        let is_running = |look: &UpkeepLook| look.outcome == UpkeepOutcome::Running;
        if kept.is_none() || look.as_ref().is_some_and(is_running) {
            return Ok(());
        }
        if one_of_more && look.is_some_and(|look| look.has_failed()) {
            return store.upkeep_due_now(agent, Kind::Models);
        }
        let look = UpkeepLook {
            at: seconds_now(),
            outcome: UpkeepOutcome::Read,
        };
        store.upkeep_ended((agent, Kind::Models), &look, (0, None))
    }
}

/// The real path of `program`, the time of that file and its size; `None` if it is not there.
fn mark_of(program: &Path) -> Option<String> {
    let real = std::fs::canonicalize(program).ok()?;
    let file = std::fs::metadata(&real).ok()?;
    let changed = file.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    let (at, size) = (changed.as_nanos(), file.len());
    Some(format!("{}\t{at}\t{size}", real.display()))
}

/// Has the models of `agent` read at the next look if `models`, which one of its sessions listed as
/// it opened, has one that is not offered for it. In whichever Swarmed runs the session: the time
/// kept in the database reaches the one that keeps house. An agent whose models were never read is
/// read at the next look anyway.
pub(crate) fn listed(store: &Mutex<Store>, paths: &Paths, agent: &str, models: &[String]) {
    if !known(agent).is_ok_and(|agent| matches!(agent.models, Models::Agent)) {
        return;
    }
    let on = Settings::load(&paths.settings()).is_ok_and(|settings| settings.agent_updates);
    let config = read_config(&paths.agents_config()).unwrap_or_default();
    let offered = models_listed(&config, agent);
    if !on || models.iter().all(|model| offered.contains(model)) {
        return;
    }
    // One that cannot be written down now has its models read when their day comes.
    due_unless_fresh(&lock(store), agent).ok();
}

/// Has the models of `agent` read at the next look, unless they just were, or are being read. Where
/// that failed, they are read when it is tried again, however many sessions list others until then.
fn due_unless_fresh(store: &Store, agent: &str) -> Result<()> {
    let kept = store.upkeep(agent, Kind::Models)?;
    let look = kept.as_ref().and_then(Kept::look);
    let stands = |look: UpkeepLook| look.at > seconds_now() - FRESH || look.has_failed();
    if look.is_some_and(stands) {
        return Ok(());
    }
    store.upkeep_due_now(agent, Kind::Models)
}
