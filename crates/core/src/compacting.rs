//! Compacting a session's conversation (#770): the window Claude Code compacts at, compacting
//! at once, and the mark a compaction leaves.
//!
//! - **The compact window is the session's own.** How full the context may get before Claude
//!   Code compacts by itself is kept with the session ([`Session::compact_window`]), as its
//!   model and effort are; `None` is Claude Code's `auto`, the window Claude Code picks for the
//!   model and account, which can be the model's whole window (1M on Claude Code 2.1.348,
//!   compacting at 967K) or a smaller one: the context figure's `compact_at` says near what.
//!   Claude Code compacts about 33K below the window. The sizes offered are
//!   [`COMPACT_WINDOWS`]. Claude Code takes none under [`MIN_COMPACT_WINDOW`], which is refused
//!   ([`Error::CompactWindowTooSmall`]), and holds a larger one to the model's own window. A
//!   new session starts on `auto`, a fork on the same agent keeps its source's window, and a
//!   session put on another agent goes back to `auto`.
//! - **Passed at each start, never saved.** Claude Code is started with `--autocompact
//!   <tokens>` (`session_flags` in `agent/claude.rs`), which holds for that launch only and
//!   changes none of the user's Claude Code settings; `auto` passes nothing. A typed
//!   `/autocompact` is sent on as it is, and Claude Code saves that one to the user's
//!   settings, as it does in its own terminal.
//! - **A change starts the agent again between turns.** Claude Code applies no auto-compact
//!   window in the middle of a session, so a change stops its agent once its turn is over, and
//!   the next message resumes the conversation on the new window, as a new effort or fast mode
//!   does (`settings_told` in `sessions.rs`).
//! - **Only Claude Code.** Other agents are started as before: Cursor's `context` option stays
//!   as the model has it, since setting it changes Cursor's own default for that model
//!   everywhere. They report how full their context is where they can, and compact where
//!   their own command list has `compact`.
//! - **Compact now** ([`Core::session_compact`]) sends `/compact`, with what to keep after it
//!   if anything ([`compact_text`]), the way a typed `/compact` goes: as the user's message,
//!   queued while the session is busy or its task is set up, as anything sent into a session
//!   is. Refused where the session's agent lists no `compact` command ([`Error::NoCompact`]).
//! - **What a compaction leaves.** Claude Code's `compact_boundary` becomes
//!   [`AgentEvent::Compacted`], stored: whether it compacted by itself, the tokens in the whole
//!   context before, and those in the conversation's messages after, where it says. The two
//!   count different things: the context figure, asked for again after a boundary as after a
//!   turn's end ([`AgentEvent::ContextUsage`], whose `compact_at` says near what it compacts),
//!   is the one to set against `before`. Its `status` message while it compacts becomes
//!   [`AgentEvent::Compacting`], only shown. With nothing to summarise there is no boundary:
//!   Claude Code's own reply says why (`Error: No messages to compact`), and nothing else is
//!   shown. The summary Claude Code puts in the conversation is its own (`isSynthetic`), never
//!   a message of the user's.
//! - **No tool of Swarmed's sets it.** A larger window widens what an agent spends: no tool of
//!   Swarmed's (`configure`, `spawn_session`, `start_task`, nor the [`SessionOptions`] built
//!   for them) gives an agent the window. The user sets it, in the window or with `swarmed
//!   session set --compact-window`.
//!
//! [`Session::compact_window`]: crate::Session::compact_window
//! [`AgentEvent::Compacted`]: crate::agent::AgentEvent::Compacted
//! [`AgentEvent::Compacting`]: crate::agent::AgentEvent::Compacting
//! [`AgentEvent::ContextUsage`]: crate::agent::AgentEvent::ContextUsage
//! [`SessionOptions`]: crate::SessionOptions

use rusqlite::params;

use crate::Core;
use crate::agent::Auth;
use crate::attach::Attached;
use crate::error::{Error, Result};
use crate::sessions::is_busy_status;
use crate::store::Store;

/// The smallest compact window Claude Code takes, in tokens.
pub const MIN_COMPACT_WINDOW: u64 = 100_000;

/// The compact windows offered beside Claude Code's own `auto`, in tokens, smallest first.
pub const COMPACT_WINDOWS: [u64; 3] = [200_000, 400_000, 1_000_000];

/// The command that compacts a conversation at once, without its slash.
const COMPACT: &str = "compact";

/// What becomes of a request to compact a session at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompactSent {
    /// It went to the agent now.
    Now,
    /// It waits in the session's queue, for its turn to end or its task's setup to finish.
    Queued,
}

/// The message that compacts a conversation at once, keeping what `keep` says in the summary:
/// `/compact`, with `keep` after it once trimmed, unless that leaves nothing.
#[must_use]
pub fn compact_text(keep: Option<&str>) -> String {
    match keep.map(str::trim).filter(|keep| !keep.is_empty()) {
        Some(keep) => format!("/{COMPACT} {keep}"),
        None => format!("/{COMPACT}"),
    }
}

/// The compact window `name` stands for: `auto` for `None`, Claude Code's own; or one of
/// [`COMPACT_WINDOWS`], as `200k`, `400k` or `1m`, in any case. Anything else is refused
/// ([`Error::CompactWindowName`]).
pub fn compact_window_named(name: &str) -> Result<Option<u64>> {
    let name = name.trim().to_ascii_lowercase();
    if name == "auto" {
        return Ok(None);
    }
    COMPACT_WINDOWS
        .into_iter()
        .find(|tokens| window_name(*tokens) == name)
        .map(Some)
        .ok_or(Error::CompactWindowName(name))
}

/// How a compact window of `tokens` is named: `200k`, `1m`.
fn window_name(tokens: u64) -> String {
    if tokens.is_multiple_of(1_000_000) {
        format!("{}m", tokens / 1_000_000)
    } else {
        format!("{}k", tokens / 1_000)
    }
}

/// Refuses a compact window Claude Code does not take ([`Error::CompactWindowTooSmall`]).
pub(crate) fn refuse_small(window: Option<u64>) -> Result<()> {
    match window {
        Some(tokens) if tokens < MIN_COMPACT_WINDOW => Err(Error::CompactWindowTooSmall(tokens)),
        _ => Ok(()),
    }
}

impl Store {
    /// Gives session `id` the compact window `window`, `None` for `auto`: for a fork, which
    /// keeps its source's.
    pub(crate) fn session_set_compact_window(&self, id: i64, window: Option<u64>) -> Result<()> {
        let window = window.and_then(|tokens| i64::try_from(tokens).ok());
        self.conn.execute(
            "UPDATE sessions SET compact_window = ?2 WHERE id = ?1",
            params![id, window],
        )?;
        Ok(())
    }
}

impl Core {
    /// Compacts session `id`'s conversation at once, keeping what `keep` says in the summary:
    /// sends [`compact_text`] as a typed `/compact` goes, its agent started first if it is not
    /// running, or, while the session is busy or its task is set up, puts it at the end of the
    /// session's queue. Refused where the session's agent lists no `compact` command
    /// ([`Error::NoCompact`]). Must be called from within a tokio runtime.
    pub fn session_compact(&self, id: i64, keep: Option<&str>, auth: Auth) -> Result<CompactSent> {
        let session = self.session(id)?;
        let offered = self.slash_commands(Some(id))?;
        if !offered.iter().any(|command| command.name == COMPACT) {
            return Err(Error::NoCompact(session.agent));
        }
        let text = compact_text(keep);
        // Whether the setup runs is asked before the status is read, as `peer_close` asks it:
        // a setup hands the first prompt on before it ends.
        let setting_up = self.setup_runs(&self.task_of(&session)?);
        let busy = is_busy_status(self.session(id)?.status);
        if setting_up || busy {
            self.session_enqueue(id, &text)?;
            return Ok(CompactSent::Queued);
        }
        self.session_message(id, &text, &Attached::default(), auth)?;
        Ok(CompactSent::Now)
    }
}
