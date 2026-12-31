//! Why a schedule or a watch is paused, and how a run went, as kinds beside the words (#641).
//!
//! The core says both in words ("Its session is closed", "Started session 42", "Sent 2 h
//! late"), which the command line, the notices and older Swarmeds read as they are. A window
//! that colours a run by how it went, words a pause in the user's style or offers to reopen a
//! closed session would have to match English to know which it was: each is said as a kind
//! too, [`PausedKind`] and [`RunKind`], and the words stay as they were, in the same fields.
//!
//! - **Written with the words** (`paused_kind`, `last_kind`, `watch_runs.went_kind`): whatever
//!   writes the words writes the kind in the same statement, carried as one value ([`Pause`],
//!   [`Ran`]) from where it is decided, never read back out of the words.
//! - **Read from the words where the kind is not to be trusted** ([`kind_read`]). An older
//!   Swarmed writes the words alone: on a row of its own the kind is none, and on a row a newer
//!   one wrote it changes the words and leaves the kind as it was. So a kind the words
//!   contradict, or none at all, is read from the words, which only the core may do, since it
//!   wrote them ([`PausedKind::of_words`], [`RunKind::of_words`]). A kind is taken as kept only
//!   where the words agree, or say nothing this Swarmed knows: a newer one's words.
//! - **A kind a newer Swarmed wrote costs only itself:** read as `other`, as
//!   [`crate::WatchedKind`] is.

use serde::{Deserialize, Serialize};

/// Why a schedule or a watch is paused, as a kind: what its `paused` says in words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PausedKind {
    /// The user paused it.
    ByYou,
    /// Its session is closed.
    SessionClosed,
    /// Its session is not there any more.
    SessionGone,
    /// Its task, or its session's, was removed.
    TaskRemoved,
    /// Its repository is not there any more.
    RepositoryGone,
    /// The new session or the new task it makes could not start: its agent or its role is not
    /// there, or what the task is set up with cannot be had (a pull request or a mention that
    /// cannot be read, an environment, a file or an image that is gone).
    StartFailed,
    /// A watch that started as many runs in an hour as it may.
    AtLimit,
    /// One a newer Swarmed wrote, which this one does not know.
    #[default]
    #[serde(other)]
    Other,
}

impl PausedKind {
    /// Every kind this Swarmed writes.
    const KNOWN: [Self; 7] = [
        Self::ByYou,
        Self::SessionClosed,
        Self::SessionGone,
        Self::TaskRemoved,
        Self::RepositoryGone,
        Self::StartFailed,
        Self::AtLimit,
    ];

    /// What it says, as the core writes it: all of it, but for a start that failed and a
    /// limit, which go on with what stopped it and the limit ([`Pause`]).
    pub(crate) const fn said(self) -> &'static str {
        match self {
            Self::ByYou => "Paused by you",
            Self::SessionClosed => "Its session is closed",
            Self::SessionGone => "Its session is gone",
            Self::TaskRemoved => "Its task was removed",
            Self::RepositoryGone => "Its repository is gone",
            Self::StartFailed => "It could not start its session",
            Self::AtLimit => "It reached its limit of",
            Self::Other => "Paused",
        }
    }

    /// Whether Swarmed paused it for its place, closed or gone or unable to start a session
    /// there: a reason an edit that sends it elsewhere takes away. Not the user's pause, nor a
    /// watch's limit, nor one this Swarmed does not know, which stay.
    #[must_use]
    pub const fn for_place(self) -> bool {
        matches!(
            self,
            Self::SessionClosed
                | Self::SessionGone
                | Self::TaskRemoved
                | Self::RepositoryGone
                | Self::StartFailed
        )
    }

    /// Its name, as it is kept in the database and sent to a front end.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::ByYou => "by_you",
            Self::SessionClosed => "session_closed",
            Self::SessionGone => "session_gone",
            Self::TaskRemoved => "task_removed",
            Self::RepositoryGone => "repository_gone",
            Self::StartFailed => "start_failed",
            Self::AtLimit => "at_limit",
            Self::Other => "other",
        }
    }

    /// The kind `name` names, as it is kept; `other` for one this Swarmed does not know.
    pub(crate) fn named(name: &str) -> Self {
        let known = Self::KNOWN.into_iter().find(|kind| kind.name() == name);
        known.unwrap_or(Self::Other)
    }

    /// The kind `words` say, as the core writes them; `other` for words it does not write.
    pub(crate) fn of_words(words: &str) -> Self {
        let known = Self::KNOWN
            .into_iter()
            .find(|kind| words.starts_with(kind.said()));
        known.unwrap_or(Self::Other)
    }
}

/// How a run of a schedule or a watch went, as a kind: what its `last`, or a watch run's
/// `went`, says in words. How late it went stays in the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
    /// Sent into its session at once.
    Sent,
    /// In its session's queue, behind a turn or because its agent ended first, to go when it
    /// sends.
    Queued,
    /// Into a new session, made for it.
    StartedSession,
    /// Into a new task, with its first session.
    StartedTask,
    /// Not sent: the previous run was still busy.
    Skipped,
    /// It failed, and said why.
    Failed,
    /// Not sent: no Swarmed ran when it was due, or it was paused for more than a day past
    /// its time.
    Missed,
    /// Not sent: its place was closed or gone, or its session could not start.
    NotSent,
    /// A watch's item not started: its repository runs as many stacks as it may.
    NoRoom,
    /// A watch's note that more appeared than one look reads: those were passed over.
    PassedOver,
    /// One a newer Swarmed wrote, which this one does not know.
    #[default]
    #[serde(other)]
    Other,
}

impl RunKind {
    /// Every kind this Swarmed writes.
    const KNOWN: [Self; 10] = [
        Self::Sent,
        Self::Queued,
        Self::StartedSession,
        Self::StartedTask,
        Self::Skipped,
        Self::Failed,
        Self::Missed,
        Self::NotSent,
        Self::NoRoom,
        Self::PassedOver,
    ];

    /// The words what it says starts with, as the core writes them.
    const fn lead(self) -> &'static str {
        match self {
            Self::Sent => "Sent",
            Self::Queued => "Queued",
            Self::StartedSession => "Started session",
            Self::StartedTask => "Started task",
            Self::Skipped => "Skipped",
            Self::Failed => "Failed",
            Self::Missed => "Missed",
            Self::NotSent => "Not sent",
            Self::NoRoom => "Not started",
            Self::PassedOver => "Passed over",
            Self::Other => "",
        }
    }

    /// Its name, as it is kept in the database and sent to a front end.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Sent => "sent",
            Self::Queued => "queued",
            Self::StartedSession => "started_session",
            Self::StartedTask => "started_task",
            Self::Skipped => "skipped",
            Self::Failed => "failed",
            Self::Missed => "missed",
            Self::NotSent => "not_sent",
            Self::NoRoom => "no_room",
            Self::PassedOver => "passed_over",
            Self::Other => "other",
        }
    }

    /// The kind `name` names, as it is kept; `other` for one this Swarmed does not know.
    pub(crate) fn named(name: &str) -> Self {
        let known = Self::KNOWN.into_iter().find(|kind| kind.name() == name);
        known.unwrap_or(Self::Other)
    }

    /// The kind `words` say, as the core writes them; `other` for words it does not write.
    pub(crate) fn of_words(words: &str) -> Self {
        let known = Self::KNOWN
            .into_iter()
            .find(|kind| words.starts_with(kind.lead()));
        known.unwrap_or(Self::Other)
    }
}

/// The kind kept as `kept` beside `words`, which `named` reads and `of_words` reads the words
/// with: the kept one where the words agree or are a newer Swarmed's (`of_words` gives the
/// default, `other`, for those), else what the words say, as the module says.
pub(crate) fn kind_read<K: Copy + PartialEq + Default>(
    kept: Option<&str>,
    words: &str,
    named: fn(&str) -> K,
    of_words: fn(&str) -> K,
) -> K {
    let said = of_words(words);
    match kept.map(named) {
        Some(kind) if said == K::default() || said == kind => kind,
        _ => said,
    }
}

/// Why a schedule or a watch pauses: its kind, and the words that say it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pause {
    pub(crate) kind: PausedKind,
    pub(crate) why: String,
}

impl Pause {
    /// A pause of `kind`, said in its words: for a start that failed or a limit, which say more,
    /// [`Pause::start_failed`] and [`Pause::at_limit`].
    pub(crate) fn of(kind: PausedKind) -> Self {
        Self {
            kind,
            why: kind.said().to_string(),
        }
    }

    /// The pause of a new session that could not start, for `error`.
    pub(crate) fn start_failed(error: &impl std::fmt::Display) -> Self {
        let kind = PausedKind::StartFailed;
        Self {
            kind,
            why: format!("{}: {error}", kind.said()),
        }
    }

    /// The pause of a watch that started `per_hour` runs within an hour, as many as it may.
    pub(crate) fn at_limit(per_hour: u32) -> Self {
        let kind = PausedKind::AtLimit;
        Self {
            kind,
            why: format!("{} {per_hour} runs an hour", kind.said()),
        }
    }

    /// How a run that did not go because of it went: "Not sent: its session is closed".
    pub(crate) fn not_sent(&self) -> Ran {
        Ran::new(
            RunKind::NotSent,
            format!("{}: {}", RunKind::NotSent.lead(), lowered(&self.why)),
        )
    }
}

/// How a run went: its kind, and the words that say it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ran {
    pub(crate) kind: RunKind,
    pub(crate) said: String,
}

impl Ran {
    /// A run of `kind` that went as `said` says.
    pub(crate) fn new(kind: RunKind, said: impl Into<String>) -> Self {
        Self {
            kind,
            said: said.into(),
        }
    }

    /// A run that failed for `error`: "Failed: …".
    pub(crate) fn failed(error: &impl std::fmt::Display) -> Self {
        let kind = RunKind::Failed;
        Self::new(kind, format!("{}: {error}", kind.lead()))
    }
}

/// `why`, a reason that starts a sentence, inside one: "Its session is closed" is "its session
/// is closed".
pub(crate) fn lowered(why: &str) -> String {
    let mut chars = why.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(chars).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_named_as_it_is_sent_and_one_not_known_is_other() {
        for kind in PausedKind::KNOWN {
            let sent = serde_json::to_value(kind).expect("writes");
            assert_eq!(sent, kind.name(), "{kind:?}");
            assert_eq!(PausedKind::named(kind.name()), kind);
        }
        for kind in RunKind::KNOWN {
            let sent = serde_json::to_value(kind).expect("writes");
            assert_eq!(sent, kind.name(), "{kind:?}");
            assert_eq!(RunKind::named(kind.name()), kind);
        }
        let newer: PausedKind = serde_json::from_value(serde_json::json!("asleep")).expect("reads");
        assert_eq!(newer, PausedKind::Other);
        let newer: RunKind = serde_json::from_value(serde_json::json!("echoed")).expect("reads");
        assert_eq!(newer, RunKind::Other);
        assert_eq!(RunKind::named("echoed"), RunKind::Other);
    }

    #[test]
    fn the_words_of_every_pause_say_its_kind() {
        for kind in PausedKind::KNOWN {
            assert_eq!(PausedKind::of_words(&Pause::of(kind).why), kind);
        }
        let failed = Pause::start_failed(&"no agent `ghost`");
        assert_eq!(
            failed.why,
            "It could not start its session: no agent `ghost`"
        );
        assert_eq!(PausedKind::of_words(&failed.why), PausedKind::StartFailed);
        let limit = Pause::at_limit(3);
        assert_eq!(limit.why, "It reached its limit of 3 runs an hour");
        assert_eq!(PausedKind::of_words(&limit.why), PausedKind::AtLimit);
        assert_eq!(PausedKind::of_words("Asleep"), PausedKind::Other);
        let closed = Pause::of(PausedKind::SessionClosed).not_sent();
        assert_eq!(closed.said, "Not sent: its session is closed");
        assert_eq!(RunKind::of_words(&closed.said), RunKind::NotSent);
        let failed = Ran::failed(&"no such session");
        assert_eq!(failed.said, "Failed: no such session");
        assert_eq!(RunKind::of_words(&failed.said), RunKind::Failed);
    }

    #[test]
    fn only_a_pause_for_its_place_is_taken_off_by_an_edit_elsewhere() {
        let for_place: Vec<_> = PausedKind::KNOWN
            .into_iter()
            .filter(|kind| kind.for_place())
            .collect();
        assert!(!for_place.contains(&PausedKind::ByYou));
        assert!(!for_place.contains(&PausedKind::AtLimit));
        assert_eq!(for_place.len(), 5);
        assert!(!PausedKind::Other.for_place());
    }

    #[test]
    fn a_kind_the_words_contradict_is_read_from_the_words() {
        let read = |kept: Option<&str>, words: &str| {
            kind_read(kept, words, RunKind::named, RunKind::of_words)
        };
        // Written together: as kept.
        assert_eq!(read(Some("sent"), "Sent 2 h late"), RunKind::Sent);
        // An older Swarmed's row: from the words.
        assert_eq!(read(None, "Queued behind a turn"), RunKind::Queued);
        // An older Swarmed wrote new words over a newer one's row and left the kind.
        assert_eq!(read(Some("failed"), "Sent"), RunKind::Sent);
        // A newer Swarmed's words, which this one does not know: as kept.
        assert_eq!(read(Some("queued"), "Waiting its turn"), RunKind::Queued);
        assert_eq!(read(Some("echoed"), "Echoed"), RunKind::Other);
        assert_eq!(read(None, "Echoed"), RunKind::Other);
        let paused = kind_read(
            Some("session_closed"),
            "Paused by you",
            PausedKind::named,
            PausedKind::of_words,
        );
        assert_eq!(paused, PausedKind::ByYou);
    }
}
