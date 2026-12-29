//! Usage readers: one strategy per agent whose account's usage can be read.
//!
//! A reader ([`UsageReader`]) says whose account it reads, how it is asked, when its answer is
//! whole, how its figures are kept (read back from the sessions' records, taken in from an
//! event, and told to every front end) and how they are shown ([`UsageShown`]). Nothing
//! outside it tells agents apart for any of that, in the core, the command or the window; callers find a reader in [`READERS`] by its agent's id and see the same
//! [`AccountUsage`] from each.
//!
//! Two kinds of reader there are. Claude Code's ([`ClaudeReader`]) asks the session's own
//! agent, whose reports the sessions record as they come and which are put together
//! (`AccountUsage::hear`). A reader that asks by itself is a [`Standalone`]: it supplies its
//! agent's id and a fetch, and [`Alone`] does the rest, the same for each: the fetch runs
//! apart, without starting or touching the session's agent, and its figures are recorded in
//! the asking session as one snapshot ([`AgentEvent::AgentUsage`]), which takes the place of
//! the one before, or its failure as [`AgentEvent::UsageReadFailed`], which leaves the last
//! figures as they are.
//!
//! A reader for a further agent is one file with a [`Standalone`] that fetches and parses,
//! as `codex.rs` is, and its entry in [`READERS`].

use std::fmt::Debug;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use super::{AccountUsage, UsageShown, UsageSide, codex, is_report, millis_now};
use crate::Core;
use crate::agent::{AgentCommand, AgentEvent, Auth};
use crate::agents::CLAUDE;
use crate::error::{Error, Result};
use crate::secrets::SecretEnv;
use crate::sessions::Live;
use crate::store::Store;
use crate::usage_copy::{UsageAsk, copy_fetched_at};

/// Every reader there is.
pub(super) static READERS: &[&dyn UsageReader] = &[&ClaudeReader, &Alone(codex::Codex)];

/// How one agent's account usage is asked for and kept.
pub(super) trait UsageReader: Debug + Sync {
    /// The id of the agent whose account it reads.
    fn id(&self) -> &'static str;

    /// Asks for the figures as they are now, for `session`, and says when the question goes.
    /// The answer arrives as the session's events.
    fn refresh(&self, core: &Core, session: i64, auth: Auth) -> Result<UsageAsk>;

    /// What an event the asking session recorded holds of the answer to a question that has
    /// gone (`answer.rs`): a snapshot is the whole of it.
    fn answer(&self, event: &AgentEvent) -> Answer {
        if matches!(event, AgentEvent::AgentUsage { .. }) {
            Answer::Whole
        } else {
            Answer::Nothing
        }
    }

    /// Its figures on `account`, `None` for the main one, as the records of the sessions on it
    /// leave them: the latest snapshot it gave.
    fn stored(&self, store: &Store, account: Option<&str>) -> Result<AccountUsage> {
        store.agent_usage(self.id(), account)
    }

    /// Whether an event is of a kind that tells of its figures: a snapshot.
    fn hears(&self, event: &AgentEvent) -> bool {
        matches!(event, AgentEvent::AgentUsage { .. })
    }

    /// Takes an event heard at `at` into its figures, and says whether they are to be told
    /// again: a snapshot takes the place of the last one, whole.
    fn hear(&self, usage: &mut AccountUsage, event: &AgentEvent, _at: i64) -> bool {
        let AgentEvent::AgentUsage { usage: given, .. } = event else {
            return false;
        };
        usage.clone_from(given);
        true
    }

    /// How its figures are shown, for an agent called `name`: what remains of each window,
    /// and no extra usage, unless it says otherwise.
    fn shown(&self, name: &str) -> UsageShown {
        let agent = self.id();
        UsageShown {
            shows: UsageSide::Remaining,
            extra: false,
            unheard: format!(
                "no usage heard yet for {agent}: use --refresh SESSION_ID to ask for it"
            ),
            no_answer: format!("{name} gave no usage figures. Check its sign-in and try again"),
        }
    }

    /// The event that tells every front end its figures on `account`, published under
    /// session id 0. A snapshot names no account: only Claude Code has accounts for now.
    fn told(&self, usage: AccountUsage, account: Option<String>) -> AgentEvent {
        drop(account);
        AgentEvent::AgentUsage {
            agent: self.id().to_string(),
            usage,
        }
    }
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

/// The reader of agent `agent`'s account, or [`Error::UsageNotReported`].
pub(super) fn reader(agent: &str) -> Result<&'static dyn UsageReader> {
    READERS
        .iter()
        .find(|reader| reader.id() == agent)
        .copied()
        .ok_or_else(|| Error::UsageNotReported(agent.to_string()))
}

/// The reader whose figures `event` tells of, if any's, and the account they are of: the one
/// the session that recorded it runs on, as `session` looks up its agent and account, asked
/// only for an event some reader hears. A snapshot names its agent itself: the session it was
/// recorded in may run another by now, since one that has not begun can change agents while a
/// reader answers, or before another window reads it; it is then of that agent's main account.
/// Anything else is a report of the agent of the session that recorded it. Reports are told
/// apart by agent and account (`accounts.rs`), not by sign-in: a session the command line runs
/// with `--auth inherit` on another account's sign-in counts as its own account's.
pub(super) fn hearing(
    event: &AgentEvent,
    session: impl FnOnce() -> Option<(String, Option<String>)>,
) -> Option<(&'static dyn UsageReader, Option<String>)> {
    let hears = |reader: &&dyn UsageReader| reader.hears(event);
    if let AgentEvent::AgentUsage { agent, .. } = event {
        let reader = reader(agent).ok().filter(hears)?;
        let on = session().filter(|(on, _)| on == agent);
        return Some((reader, on.and_then(|(_, account)| account)));
    }
    if !READERS.iter().any(hears) {
        return None;
    }
    let (agent, account) = session()?;
    Some((reader(&agent).ok().filter(hears)?, account))
}

/// Claude Code's reader: the session's own Claude Code is asked (`get_usage`), started for
/// it if it is not running, and its answer is recorded in the session as its reports after a
/// turn are. The figures of an account are its sessions' reports put together, and are told
/// as [`AgentEvent::AccountUsage`], the event they had before there were other readers, which
/// names the account.
#[derive(Debug)]
struct ClaudeReader;

impl UsageReader for ClaudeReader {
    fn id(&self) -> &'static str {
        CLAUDE
    }

    /// Claude Code answers from its own copy of the figures for a minute after it fetched
    /// them (`usage_copy`), so while that copy is younger, the question waits until it is
    /// not. A question that waits is sent by the session's agent of that moment. The copy is
    /// the one in the config file of the session's account (`accounts.rs`).
    fn refresh(&self, core: &Core, session: i64, auth: Auth) -> Result<UsageAsk> {
        core.session_start(session, auth)?;
        let now = millis_now();
        let claude = core.claude_dirs_of(&core.session(session)?);
        let ask = UsageAsk::at(copy_fetched_at(&claude.config), now);
        let Some(until) = ask.waits_until else {
            core.live
                .sender(session)?
                .send(AgentCommand::AskUsage)
                .map_err(|_| Error::SessionNotRunning(session))?;
            return Ok(ask);
        };
        let wait = Duration::from_millis(u64::try_from(until - now).unwrap_or(0));
        tokio::spawn(ask_after(Arc::clone(&core.live), session, wait));
        Ok(ask)
    }

    /// Claude Code's one answer is recorded as two events: the limits, then the extra usage or
    /// that there is none, each only in a shape known (`usage_figures` in `agent/claude.rs`).
    fn answer(&self, event: &AgentEvent) -> Answer {
        match event {
            AgentEvent::UsageLimits { .. } => Answer::Part,
            AgentEvent::ExtraUsage { .. } | AgentEvent::NoExtraUsage => Answer::Whole,
            _ => Answer::Nothing,
        }
    }

    fn stored(&self, store: &Store, account: Option<&str>) -> Result<AccountUsage> {
        AccountUsage::read(store, account)
    }

    fn hears(&self, event: &AgentEvent) -> bool {
        is_report(event)
    }

    fn hear(&self, usage: &mut AccountUsage, event: &AgentEvent, at: i64) -> bool {
        usage.hear(event, at)
    }

    /// As Claude Code's own `/usage` has it: what is used, and the extra usage with it.
    fn shown(&self, _name: &str) -> UsageShown {
        UsageShown {
            shows: UsageSide::Used,
            extra: true,
            unheard: "no usage heard yet: Claude Code reports it after a turn, and `/usage` \
                      asks for it"
                .to_string(),
            no_answer: "Claude Code gave no usage figures: it gives them when signed in to a \
                        Claude plan"
                .to_string(),
        }
    }

    fn told(&self, usage: AccountUsage, account: Option<String>) -> AgentEvent {
        AgentEvent::AccountUsage { usage, account }
    }
}

async fn ask_after(live: Arc<Live>, id: i64, wait: Duration) {
    tokio::time::sleep(wait).await;
    // Look up the agent when the question goes, so a stopped one is not kept alive.
    if let Ok(sender) = live.sender(id) {
        sender.send(AgentCommand::AskUsage).ok();
    }
}

/// What a [`Standalone`] reader's fetch gives: the figures, or why there are none, said for
/// the user and holding nothing of what the agent or its service answered.
pub(super) type Fetch =
    Pin<Box<dyn Future<Output = std::result::Result<AccountUsage, String>> + Send>>;

/// All that a reader which asks by itself supplies: whose account it reads, and the fetch.
pub(super) trait Standalone: Debug + Sync {
    /// The id of the agent whose account it reads.
    fn id(&self) -> &'static str;

    /// Fetches the account's figures as they are now. `env` is the environment the user
    /// configured for the agent, such as a home of its own, for the reader's child process
    /// alone: its values are never shown or logged.
    fn fetch(&self, env: SecretEnv) -> Fetch;
}

/// A [`Standalone`] reader as a [`UsageReader`]: what every reader that asks by itself
/// shares. Its figures are kept as snapshots, the trait's own way.
#[derive(Debug)]
pub(super) struct Alone<R>(pub(super) R);

impl<R: Standalone> UsageReader for Alone<R> {
    fn id(&self) -> &'static str {
        self.0.id()
    }

    /// Starts the fetch apart and returns at once: the session's agent is neither started
    /// nor asked, and the answer is recorded in the session when it comes.
    fn refresh(&self, core: &Core, session: i64, _auth: Auth) -> Result<UsageAsk> {
        let agent = self.id();
        let fetch = self
            .0
            .fetch(core.agents_now().backend(agent)?.account_env());
        let live = Arc::clone(&core.live);
        let store = Arc::clone(&core.store);
        tokio::spawn(async move {
            let event = match fetch.await {
                Ok(usage) => AgentEvent::AgentUsage {
                    agent: agent.to_string(),
                    usage,
                },
                Err(error) => AgentEvent::UsageReadFailed { error },
            };
            live.note(&store, session, event).ok();
        });
        Ok(UsageAsk::default())
    }
}
