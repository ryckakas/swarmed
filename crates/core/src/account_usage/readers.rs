//! Usage-reader strategies: each owns how to ask, while callers see the same usage windows.
//!
//! Claude's session command and its minute-long copy stay here unchanged. Codex uses a
//! short-lived account connection, without starting or touching the session's ACP agent.
//! Add another strategy to `READERS` to offer the same overview and CLI to another agent.

use std::fmt::Debug;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::Core;
use crate::agent::{AgentCommand, AgentEvent, Auth};
use crate::agents::CLAUDE;
use crate::error::{Error, Result};
use crate::sessions::Live;
use crate::usage_copy::{UsageAsk, copy_fetched_at};

use super::{codex, millis_now};

pub(super) const READERS: &[(&str, &dyn UsageReader)] =
    &[(CLAUDE, &ClaudeReader), ("codex", &CodexReader)];

pub(super) trait UsageReader: Debug + Sync {
    fn refresh(&self, core: &Core, id: i64, auth: Auth) -> Result<UsageAsk>;

    /// What an event the asking session recorded holds of the answer to a question that has
    /// gone (`answer.rs`).
    fn answer(&self, event: &AgentEvent) -> Answer;
}

/// What an event holds of a reader's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    /// Nothing: it is no figure of the reader's.
    Nothing,
    /// Figures, with more of the same answer to follow at once if the account has it.
    Part,
    /// The last figures of the answer.
    Whole,
}

pub(super) fn reader(agent: &str) -> Result<&'static dyn UsageReader> {
    READERS
        .iter()
        .find(|(id, _)| *id == agent)
        .map(|(_, reader)| *reader)
        .ok_or_else(|| Error::UsageNotReported(agent.to_string()))
}

#[derive(Debug)]
struct ClaudeReader;

impl UsageReader for ClaudeReader {
    fn refresh(&self, core: &Core, id: i64, auth: Auth) -> Result<UsageAsk> {
        core.session_start(id, auth)?;
        let now = millis_now();
        let ask = UsageAsk::at(copy_fetched_at(&core.paths.claude_config), now);
        let Some(until) = ask.waits_until else {
            core.live
                .sender(id)?
                .send(AgentCommand::AskUsage)
                .map_err(|_| Error::SessionNotRunning(id))?;
            return Ok(ask);
        };
        let wait = Duration::from_millis(u64::try_from(until - now).unwrap_or(0));
        tokio::spawn(ask_after(Arc::clone(&core.live), id, wait));
        Ok(ask)
    }

    /// Claude Code's one answer is recorded as two events: the limits, then the extra usage,
    /// each only if the account has it (`usage_figures` in `agent/claude.rs`).
    fn answer(&self, event: &AgentEvent) -> Answer {
        match event {
            AgentEvent::UsageLimits { .. } => Answer::Part,
            AgentEvent::ExtraUsage { .. } => Answer::Whole,
            _ => Answer::Nothing,
        }
    }
}

async fn ask_after(live: Arc<Live>, id: i64, wait: Duration) {
    tokio::time::sleep(wait).await;
    // Look up the agent when the question goes, so a stopped one is not kept alive.
    if let Ok(sender) = live.sender(id) {
        sender.send(AgentCommand::AskUsage).ok();
    }
}

#[derive(Debug)]
pub(super) struct CodexReader;

impl UsageReader for CodexReader {
    fn refresh(&self, core: &Core, id: i64, _auth: Auth) -> Result<UsageAsk> {
        Self::start(core, id, PathBuf::from("codex"))
    }

    fn answer(&self, event: &AgentEvent) -> Answer {
        match event {
            AgentEvent::AgentUsage { .. } => Answer::Whole,
            _ => Answer::Nothing,
        }
    }
}

impl CodexReader {
    pub(super) fn start(core: &Core, id: i64, program: PathBuf) -> Result<UsageAsk> {
        let live = Arc::clone(&core.live);
        let store = Arc::clone(&core.store);
        let env = core.agents_now().backend("codex")?.account_env();
        tokio::spawn(async move {
            let event = match codex::read(&program, &env).await {
                Ok(usage) => AgentEvent::AgentUsage {
                    agent: "codex".to_string(),
                    usage,
                },
                Err(error) => AgentEvent::UsageReadFailed { error },
            };
            live.note(&store, id, event).ok();
        });
        Ok(UsageAsk::default())
    }
}
