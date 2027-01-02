//! What is worth telling the user about while they look elsewhere: a session that needs a
//! decision (unless an architect decides it in their place: `deciding.rs`), has finished (unless it is snoozed: `snooze.rs`), has failed, or moved its task's
//! worktree to another branch; a task's pull request whose checks failed or passed, that
//! someone reviewed or commented on, that conflicts with its base, or that was merged or
//! closed, or whose news stopped being sent to its agent by itself at the cap or could not be
//! sent (`pull_fixes.rs`); a task put away that was removed by itself, as the settings say
//! (`put_away.rs`), with what the removal passed over; and a schedule or a watch that paused
//! itself, its session closed or a watch at its limit (`schedules.rs`, `watches.rs`). Those
//! belong to no session: their notices have session id 0.
//!
//! Each notice is of one [`NoticeKind`], chosen where its title is, and told as the user chose
//! for that kind (`Settings::notify`): with a sound, quietly (in the notification centre, with
//! no sound and no lit screen) or not at all. The sound is one for every kind
//! (`Settings::notify_sound`): the system's, none, or one of macOS's by name, one that is not
//! on this Mac playing the system's. Nothing is told with `notifications` off, whatever the
//! kinds say, as an older Swarmed on the same data reads it, nor anything of a muted repository
//! (`muting.rs`). The front end only shows a notice as loud as it says.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::agent::AgentEvent;
use crate::sessions::{Session, SessionEvent, SessionStatus};
use crate::settings::{DEFAULT_SOUND, NO_SOUND, NotifyLevel};
use crate::snooze::snoozed_now;
use crate::store::Project;
use crate::{Core, PullChange, Result, ScheduleTarget, Settings, times};

/// The longest a notice's detail may be, in characters: it is read at a glance.
const MAX_DETAIL: usize = 140;

/// Where macOS keeps the sounds a notification can play.
const SOUNDS: &str = "/System/Library/Sounds";

/// Something to tell the user about one session, for a front end to show as a notification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Notice {
    /// The session it is about.
    pub session_id: i64,
    /// What kind of notice it is, whose level the user chose.
    pub kind: NoticeKind,
    /// How loudly it is shown.
    pub loudness: Loudness,
    /// What happened and to which session, such as "Needs you: Fix the login redirect".
    pub title: String,
    /// Where the session lives, and a line of detail if there is one.
    pub body: String,
}

/// What a notice is of, for the user to choose how loudly each kind is told
/// (`Settings::notify`, by [`NoticeKind::key`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKind {
    /// A session asks for a decision, or an interactive helper waits in its terminal.
    NeedsYou,
    /// A session's turn ended and handed something back.
    Finished,
    /// A session's agent stopped with an error.
    Failed,
    /// A session's agent, or something it ran, moved its task's worktree to another branch.
    WorktreeMoved,
    /// A task's pull request's checks failed.
    ChecksFailed,
    /// A task's pull request's checks passed.
    ChecksPassed,
    /// Someone reviewed or commented on a task's pull request.
    Review,
    /// A task's pull request conflicts with its base.
    Conflicts,
    /// A task's pull request was merged or closed.
    MergedOrClosed,
    /// A task put away was removed by itself.
    Removed,
    /// Something that ran by itself paused: a schedule, a watch, or sending a pull request's
    /// news to its agent.
    Paused,
}

impl NoticeKind {
    /// Every kind, in the order a front end lists them.
    pub const ALL: [Self; 11] = [
        Self::NeedsYou,
        Self::Finished,
        Self::Failed,
        Self::WorktreeMoved,
        Self::ChecksFailed,
        Self::ChecksPassed,
        Self::Review,
        Self::Conflicts,
        Self::MergedOrClosed,
        Self::Removed,
        Self::Paused,
    ];

    /// The kind's key in `[notify]`, as it is serialised.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::NeedsYou => "needs_you",
            Self::Finished => "finished",
            Self::Failed => "failed",
            Self::WorktreeMoved => "worktree_moved",
            Self::ChecksFailed => "checks_failed",
            Self::ChecksPassed => "checks_passed",
            Self::Review => "review",
            Self::Conflicts => "conflicts",
            Self::MergedOrClosed => "merged_or_closed",
            Self::Removed => "removed",
            Self::Paused => "paused",
        }
    }

    /// The kind as a front end names it, such as "Needs you".
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::NeedsYou => "Needs you",
            Self::Finished => "Finished",
            Self::Failed => "Stopped with an error",
            Self::WorktreeMoved => "Moved its worktree",
            Self::ChecksFailed => "Checks failed",
            Self::ChecksPassed => "Checks passed",
            Self::Review => "Reviews and comments",
            Self::Conflicts => "Conflicts with its base",
            Self::MergedOrClosed => "Merged or closed",
            Self::Removed => "Task removed by itself",
            Self::Paused => "Paused by itself",
        }
    }

    /// The kind whose key is `key`, if this version knows one.
    #[must_use]
    pub fn find(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }
}

/// How loudly a notice is shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Loudness {
    /// As a notification that plays a sound.
    Sound(Tone),
    /// In the notification centre, with no sound and no lit screen: the system's passive level.
    Quiet,
}

/// The sound a notice plays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    /// The system's default sound.
    SystemDefault,
    /// None: shown as a notification that would sound, without a sound.
    Silent,
    /// One of the system's sounds, by its name, such as `Glass`.
    Named(String),
}

/// The names of the sounds a notification can play on this Mac, such as `Glass`, sorted: those
/// in `/System/Library/Sounds`. None where that folder is not, as off macOS.
#[must_use]
pub fn notify_sounds() -> Vec<String> {
    sounds_in(Path::new(SOUNDS))
}

/// The names of the `.aiff` files in `dir`, without it, sorted; none if it cannot be read.
fn sounds_in(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut sounds: Vec<String> = entries
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "aiff")
        })
        .filter_map(|path| path.file_stem()?.to_str().map(String::from))
        .collect();
    sounds.sort();
    sounds
}

/// The tone the sound `chosen` stands for (`Settings::notify_sound`): `default` or blank the
/// system's, `none` none, and a sound's name, in any case, that sound as `available` lists it.
/// One that is not there plays the system's. The sounds are listed only for a name.
pub(crate) fn tone_of(chosen: &str, available: impl FnOnce() -> Vec<String>) -> Tone {
    let chosen = chosen.trim();
    if chosen.is_empty() || chosen.eq_ignore_ascii_case(DEFAULT_SOUND) {
        return Tone::SystemDefault;
    }
    if chosen.eq_ignore_ascii_case(NO_SOUND) {
        return Tone::Silent;
    }
    let listed = available()
        .into_iter()
        .find(|name| name.eq_ignore_ascii_case(chosen));
    listed.map_or(Tone::SystemDefault, Tone::Named)
}

/// The level notices of `kind` are told at as `settings` say, if they are told at all: not
/// with notifications off, nor with their kind off.
fn level_of(settings: &Settings, kind: NoticeKind) -> Option<NotifyLevel> {
    let level = settings.notify_level(kind);
    (settings.notifications && level != NotifyLevel::Off).then_some(level)
}

/// Whether notices of `kind` are told with a sound as `settings` say: what a phone is told of too
/// while its app is closed or locked (`phone_push.rs`).
pub(crate) fn sounds(settings: &Settings, kind: NoticeKind) -> bool {
    level_of(settings, kind) == Some(NotifyLevel::Sound)
}

/// How loudly a notice told at `level` is shown, with the sound `sound` names
/// (`Settings::notify_sound`); none at `Off`. Worked out last, once the notice is to be told.
fn loudness_at(level: NotifyLevel, sound: &str) -> Option<Loudness> {
    match level {
        NotifyLevel::Off => None,
        NotifyLevel::Quiet => Some(Loudness::Quiet),
        NotifyLevel::Sound => Some(Loudness::Sound(tone_of(sound, notify_sounds))),
    }
}

/// Whether `project` is muted: never none, nor the chats' home.
pub(crate) fn muted(project: Option<&Project>) -> bool {
    project.is_some_and(|project| project.muted && !project.chats)
}

/// What happened, of which kind, and a line of detail. Nothing for events not worth an
/// interruption. `held` says that a finished turn is not the user's to hear of now: the session
/// reports to another session, or the user snoozed it (`snooze.rs`), and shows unread when its
/// time comes.
///
/// A permission request only names the tool and the agent's own summary: the tool's arguments
/// may hold anything and are left out. An interactive helper that waits says only that it does
/// (`helpers.rs`). Either wakes a snoozed session, as an exit with an error does, so all are
/// told as ever.
fn wording(event: &SessionEvent, held: bool) -> Option<(NoticeKind, &'static str, String)> {
    match &event.event {
        AgentEvent::PermissionRequest {
            tool_name,
            description,
            ..
        } => {
            let detail = description
                .clone()
                .unwrap_or_else(|| format!("Wants to use {tool_name}"));
            Some((NoticeKind::NeedsYou, "Needs you", detail))
        }
        // The request itself was not told of, since the architect was to decide it.
        AgentEvent::RequestPut {
            to,
            failed: Some(did),
            ..
        } => Some((
            NoticeKind::NeedsYou,
            "Needs you",
            format!("Its architect, session {to}, {did}"),
        )),
        // Only that it waits: what it asks is on its screen, which nothing reads.
        AgentEvent::HelperState { waiting: true } => Some((
            NoticeKind::NeedsYou,
            "Needs you",
            "Waits for you in its terminal".to_string(),
        )),
        // A session another session started reports to that one, not to the user, while that
        // one is there to hear it. A turn that ends while sub-agents work on in the background
        // hands nothing back yet: the core marks it unread only once it does.
        AgentEvent::TurnDone {
            is_error: false,
            result,
            ..
        } if !held && event.unread == Some(true) => Some((
            NoticeKind::Finished,
            "Finished",
            result.clone().unwrap_or_default(),
        )),
        AgentEvent::Exited { .. } if event.status == Some(SessionStatus::Errored) => {
            Some((NoticeKind::Failed, "Stopped with an error", String::new()))
        }
        // Seen in the middle of a turn: the agent, or something it ran, moved the worktree,
        // and what the task shows and publishes follows it.
        AgentEvent::WorktreeMoved {
            to,
            between_turns: false,
            ..
        } => {
            let on = to.as_deref().unwrap_or("no branch");
            let detail = format!("Now on {on}");
            Some((NoticeKind::WorktreeMoved, "Moved its worktree", detail))
        }
        AgentEvent::PullChanged { change, .. } => pull_wording(change),
        _ => None,
    }
}

/// What changed on a pull request, of which kind, and a line of detail: which checks, or who.
/// Never what a review or comment says, which anyone who can comment on the repository writes.
/// Nothing for sending by itself resumed, which the user did (`pull_fixes.rs`); sending by
/// itself paused, or a message it could not send, is something that ran by itself and stopped.
fn pull_wording(change: &PullChange) -> Option<(NoticeKind, &'static str, String)> {
    let by = |who: &[String]| format!("By {}", who.join(", "));
    Some(match change {
        PullChange::ChecksFailed { checks } => {
            (NoticeKind::ChecksFailed, "Checks failed", checks.join(", "))
        }
        PullChange::ChecksPassed => (NoticeKind::ChecksPassed, "Checks passed", String::new()),
        PullChange::ChangesRequested { by: who } => {
            (NoticeKind::Review, "Changes requested", by(who))
        }
        PullChange::Approved { by: who } => (NoticeKind::Review, "Approved", by(who)),
        PullChange::Reviewed { by: who } => (NoticeKind::Review, "Reviewed", by(who)),
        PullChange::Commented { by: who } => (NoticeKind::Review, "New comment", by(who)),
        PullChange::Conflicts => (
            NoticeKind::Conflicts,
            "Conflicts with its base",
            String::new(),
        ),
        // Finished: the session it opens offers to put the task away.
        PullChange::Merged => (
            NoticeKind::MergedOrClosed,
            "Merged",
            "Put the task away?".to_string(),
        ),
        PullChange::Closed => (NoticeKind::MergedOrClosed, "Closed", String::new()),
        PullChange::FixesPaused {
            per_hour,
            without_you,
        } => {
            let why = if *without_you {
                let sent = times(*per_hour);
                format!(
                    "Sent {sent} without a message from you: write in the task, or resume it on \
                     the pull request"
                )
            } else {
                format!("At most {per_hour} an hour: resume it on the pull request")
            };
            (NoticeKind::Paused, "Stopped sending by itself", why)
        }
        PullChange::FixNotSent { why } => (
            NoticeKind::Paused,
            "Could not send to the agent",
            why.clone(),
        ),
        PullChange::FixesResumed => return None,
    })
}

/// What to say of task `task` of `project`, removed by itself after `days` put away: what the
/// removal passed over if anything, else how long it had been put away.
fn removed_notice(
    project: &str,
    task: &str,
    days: u32,
    notes: &[String],
    loudness: Loudness,
) -> Notice {
    let detail = if notes.is_empty() {
        let unit = if days == 1 { "day" } else { "days" };
        format!("Put away for {days} {unit}")
    } else {
        glance(&notes.join("; "))
    };
    Notice {
        session_id: 0,
        kind: NoticeKind::Removed,
        loudness,
        title: format!("Removed: {task}"),
        body: format!("{project} / {task}\n{detail}"),
    }
}

/// What to say of a schedule or a watch, `what`, that paused itself for `why`, `place` saying
/// what it is if that is still known: where a schedule goes, what a watch looks for and where.
fn paused_notice(what: &str, place: Option<&str>, why: &str, loudness: Loudness) -> Notice {
    let body = place.map_or_else(|| why.to_string(), |place| format!("{place}\n{why}"));
    Notice {
        session_id: 0,
        kind: NoticeKind::Paused,
        loudness,
        title: format!("{what} paused"),
        body,
    }
}

/// The first line of `text`, cut to what fits a notification.
fn glance(text: &str) -> String {
    let line = text.lines().find(|line| !line.trim().is_empty());
    let line = line.unwrap_or_default().trim();
    if line.chars().count() <= MAX_DETAIL {
        return line.to_string();
    }
    let cut: String = line.chars().take(MAX_DETAIL - 1).collect();
    format!("{cut}…")
}

/// Where a session lives, as a notice of it says.
struct Lives {
    /// Its task's name, if the task is still there.
    task: Option<String>,
    /// "repository / task", or a chat's name alone; empty if neither is there.
    place: String,
    /// Whether its repository is muted (`muting.rs`). Never for a chat. The session's home
    /// decides: in a group's task's session, news of a member's pull request is told unless the
    /// group is muted, whether or not the member's repository is.
    muted: bool,
    /// For news of a pull request in a group's task's session, the repository it is of
    /// (`groups/pulls.rs`); none in any other session, where it is the task's own.
    pull_repository: Option<String>,
}

/// What a notice calls a task's pull request numbered `number`: `login #12`, or with the
/// repository it is of, in a group's task's session, `login api#12`.
fn pull_words(task: &str, repository: Option<&str>, number: u64) -> String {
    let repository = repository.unwrap_or_default();
    format!("{task} {repository}#{number}")
}

/// The title and body of a notice of `session`, which `event` happened to, said `heading` with
/// `detail`, living as `lives` says.
fn session_words(
    session: &Session,
    event: &SessionEvent,
    lives: Lives,
    heading: &str,
    detail: &str,
) -> (String, String) {
    // A pull request is the task's, whichever session it is recorded in; in a group's task's,
    // one of its members'.
    let pull = match (&event.event, &lives.task) {
        (AgentEvent::PullChanged { number, .. }, Some(task)) => {
            Some(pull_words(task, lives.pull_repository.as_deref(), *number))
        }
        _ => None,
    };
    let name = match &pull {
        Some(pull) => pull.as_str(),
        None if session.title.is_empty() => "New session",
        None => &session.title,
    };
    let body = [lives.place, glance(detail)]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    (format!("{heading}: {name}"), body)
}

impl Core {
    /// Whether what `session` hands back goes to another session instead of the user: one
    /// another session's agent started, while the session it works for is open. Once that one
    /// is closed or gone, its agent is told to report to the user, who then has to hear of it.
    pub(crate) fn reports_to_a_session(&self, session: &Session) -> Result<bool> {
        if !session.spawned {
            return Ok(false);
        }
        let parent = self.store().relations(session.id)?.parent;
        Ok(matches!(parent, Some((_, false))))
    }

    /// What to tell the user about `event`, and how loudly, if it is worth interrupting them,
    /// they have not turned notifications or its kind off, and its repository is not muted.
    /// The front end decides whether they are looking already.
    pub fn notice_for(&self, event: &SessionEvent) -> Result<Option<Notice>> {
        match &event.event {
            AgentEvent::TaskRemoved { .. }
            | AgentEvent::SchedulePaused { .. }
            | AgentEvent::WatchPaused { .. } => self.notice_apart(&event.event),
            // Asked for every event, pieces of a reply included: look nothing up for most.
            AgentEvent::PermissionRequest { .. }
            | AgentEvent::RequestPut {
                failed: Some(_), ..
            }
            | AgentEvent::HelperState { waiting: true }
            | AgentEvent::TurnDone { .. }
            | AgentEvent::Exited { .. }
            | AgentEvent::WorktreeMoved { .. }
            | AgentEvent::PullChanged { .. } => self.session_notice(event),
            _ => Ok(None),
        }
    }

    /// A notice to hear how notices sound with `sound` (`Settings::notify_sound`), which
    /// Settings' Try shows: of no session, of the kind that needs the user.
    #[must_use]
    pub fn notice_try(sound: &str) -> Notice {
        Notice {
            session_id: 0,
            kind: NoticeKind::NeedsYou,
            loudness: Loudness::Sound(tone_of(sound, notify_sounds)),
            title: "Swarmed can notify you".to_string(),
            body: "This is how a notice sounds.".to_string(),
        }
    }

    /// The notice of `event`, of no session: a task removed by itself, a schedule or a watch
    /// that paused itself. Nothing of a session is looked up for it, and it is told unless its
    /// repository ([`Core::apart_project`]) is muted.
    fn notice_apart(&self, event: &AgentEvent) -> Result<Option<Notice>> {
        let kind = match event {
            AgentEvent::TaskRemoved { .. } => NoticeKind::Removed,
            _ => NoticeKind::Paused,
        };
        let settings = self.settings()?;
        let Some(level) = level_of(&settings, kind) else {
            return Ok(None);
        };
        if muted(self.apart_project(event)?.as_ref()) {
            return Ok(None);
        }
        let Some(loudness) = loudness_at(level, &settings.notify_sound) else {
            return Ok(None);
        };
        Ok(self.apart_said(event, loudness))
    }

    /// What a notice of `event`, of no session, says, told as loud as `loudness`.
    fn apart_said(&self, event: &AgentEvent, loudness: Loudness) -> Option<Notice> {
        match event {
            AgentEvent::TaskRemoved {
                project,
                task,
                days,
                notes,
            } => Some(removed_notice(project, task, *days, notes, loudness)),
            AgentEvent::SchedulePaused { schedule, why, .. } => {
                let place = self.schedule(*schedule).ok().map(|schedule| schedule.place);
                Some(paused_notice("Schedule", place.as_deref(), why, loudness))
            }
            AgentEvent::WatchPaused { watch, why, .. } => {
                let watch = self.watch(*watch).ok();
                let place =
                    watch.map(|watch| format!("{} in {}", watch.looks_for.said(), watch.project));
                Some(paused_notice("Watch", place.as_deref(), why, loudness))
            }
            _ => None,
        }
    }

    /// The repository a notice of no session is of: the event's own for a task removed, the
    /// one a schedule's place is in, or the one a watch looks at. None for a chat's place, or
    /// one that is gone.
    fn apart_project(&self, event: &AgentEvent) -> Result<Option<Project>> {
        match event {
            AgentEvent::TaskRemoved { project, .. } => self.store().project_by_name(project),
            AgentEvent::SchedulePaused { schedule, .. } => match self.schedule(*schedule) {
                Ok(schedule) => self.target_project(&schedule.target),
                Err(_) => Ok(None),
            },
            AgentEvent::WatchPaused { watch, .. } => match self.watch(*watch) {
                Ok(watch) => self.store().project_by_id(watch.project_id),
                Err(_) => Ok(None),
            },
            _ => Ok(None),
        }
    }

    /// The repository a schedule into `target` goes to, by the ids it keeps, whatever has
    /// become of its task: a schedule paused because its task was put away or removed is still
    /// of that repository, and of its mute. What a schedule shows of its place leaves such a
    /// task out, as somewhere it can no longer go (`target_shown`).
    fn target_project(&self, target: &ScheduleTarget) -> Result<Option<Project>> {
        let task_id = match target {
            ScheduleTarget::Session { session_id } => self
                .session(*session_id)
                .ok()
                .map(|session| session.task_id),
            ScheduleTarget::NewSession { task_id, .. } => Some(*task_id),
            ScheduleTarget::NewTask { project_id, .. } => {
                return self.store().project_by_id(*project_id);
            }
        };
        let task = match task_id {
            Some(id) => self.store().task_by_id(id)?,
            None => None,
        };
        match task {
            Some(task) => self.store().project_by_id(task.project_id),
            None => Ok(None),
        }
    }

    /// The notice of `event`, which happened to a session, if it is one to tell.
    fn session_notice(&self, event: &SessionEvent) -> Result<Option<Notice>> {
        let settings = self.settings()?;
        if !settings.notifications {
            return Ok(None);
        }
        // Stored by another Swarmed, which may show it itself.
        if event.elsewhere && !self.shows_notices_of(event.session_id) {
            return Ok(None);
        }
        let session = self.session(event.session_id)?;
        let asks = matches!(event.event, AgentEvent::PermissionRequest { .. });
        if asks && self.decides_for(&session)?.is_some() {
            return Ok(None);
        }
        let held = snoozed_now(&session) || self.reports_to_a_session(&session)?;
        let Some((kind, heading, detail)) = wording(event, held) else {
            return Ok(None);
        };
        let Some(level) = level_of(&settings, kind) else {
            return Ok(None);
        };
        let mut lives = self.lives(&session)?;
        if lives.muted {
            return Ok(None);
        }
        if let AgentEvent::PullChanged { url, .. } = &event.event {
            lives.pull_repository = self.pull_repository_of(&session, url)?;
        }
        let Some(loudness) = loudness_at(level, &settings.notify_sound) else {
            return Ok(None);
        };
        let (title, body) = session_words(&session, event, lives, heading, &detail);
        Ok(Some(Notice {
            session_id: session.id,
            kind,
            loudness,
            title,
            body,
        }))
    }

    /// The repository news of pull request `url` in session `id` names, as its notice does: in
    /// a group's task's session, the member's whose pull request it is; none in any other,
    /// whose news is of its own task's pull request.
    pub fn pull_repository_in(&self, id: i64, url: &str) -> Result<Option<String>> {
        let session = self.session(id)?;
        self.pull_repository_of(&session, url)
    }

    /// The repository pull request `url` is of, for news of it in `session`: one of its group's
    /// task's members, for a group's task's session; none for any other.
    fn pull_repository_of(&self, session: &Session, url: &str) -> Result<Option<String>> {
        // Let go of the store before asking more of it.
        let task = self.store().task_by_id(session.task_id)?;
        match task {
            Some(task) => self.news_repository(&task, url),
            None => Ok(None),
        }
    }

    /// Where `session` lives, for a notice of it: its task and repository, if they are there.
    fn lives(&self, session: &Session) -> Result<Lives> {
        let task = self.store().task_by_id(session.task_id)?;
        let project = match &task {
            Some(task) => self.store().project_by_id(task.project_id)?,
            None => None,
        };
        let place = match (&project, &task) {
            // The chats' home has a name only Swarmed uses, which no window shows.
            (Some(project), Some(task)) if project.chats => task.name.clone(),
            (Some(project), Some(task)) => format!("{} / {}", project.name, task.name),
            _ => String::new(),
        };
        Ok(Lives {
            task: task.map(|task| task.name),
            place,
            muted: muted(project.as_ref()),
            pull_repository: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn event(status: Option<SessionStatus>, event: AgentEvent) -> SessionEvent {
        // An answer handed back makes the session unread, as the core decides.
        let unread = matches!(event, AgentEvent::TurnDone { .. }).then_some(true);
        SessionEvent {
            session_id: 1,
            event_id: None,
            status,
            unread,
            background: None,
            active_at: None,
            status_since: None,
            event,
            elsewhere: false,
        }
    }

    fn done(is_error: bool, result: Option<&str>) -> SessionEvent {
        let done = AgentEvent::TurnDone {
            is_error,
            result: result.map(str::to_string),
            cost_usd: None,
            duration_ms: None,
            tokens: None,
        };
        event(Some(SessionStatus::Idle), done)
    }

    #[test]
    fn a_permission_request_names_the_tool_and_never_its_arguments() {
        let asked = |description: Option<&str>| {
            let request = AgentEvent::PermissionRequest {
                request_id: "r1".to_string(),
                tool_name: "Bash".to_string(),
                input: json!({ "command": "curl -H 'Authorization: secret-token'" }), // gitleaks:allow
                description: description.map(str::to_string),
                mcp_call: None,
            };
            wording(&event(Some(SessionStatus::Waiting), request), false)
        };
        let needs = |detail: &str| Some((NoticeKind::NeedsYou, "Needs you", detail.to_string()));
        assert_eq!(asked(None), needs("Wants to use Bash"));
        assert_eq!(asked(Some("Push the branch")), needs("Push the branch"));
    }

    #[test]
    fn a_finished_turn_is_told_unless_another_session_started_it() {
        let finished = done(false, Some("All tests pass."));
        assert_eq!(
            wording(&finished, false),
            Some((
                NoticeKind::Finished,
                "Finished",
                "All tests pass.".to_string()
            ))
        );
        assert_eq!(wording(&finished, true), None);
        // A turn the user stopped is no news to them.
        assert_eq!(wording(&done(true, None), false), None);
    }

    #[test]
    fn an_agent_that_died_is_told_and_one_that_was_stopped_is_not() {
        let exited = || AgentEvent::Exited {
            code: Some(1),
            stderr: "boom".to_string(),
            signal: None,
        };
        let failed = event(Some(SessionStatus::Errored), exited());
        assert_eq!(
            wording(&failed, true),
            Some((NoticeKind::Failed, "Stopped with an error", String::new()))
        );
        assert_eq!(
            wording(&event(Some(SessionStatus::Idle), exited()), false),
            None
        );
        let text = AgentEvent::Text {
            text: "hello".to_string(),
        };
        assert_eq!(wording(&event(None, text), false), None);
    }

    #[test]
    fn a_pull_request_names_who_and_which_checks() {
        let changed = |change| {
            let event = AgentEvent::PullChanged {
                number: 142,
                url: "https://github.com/o/r/pull/142".to_string(),
                change,
            };
            wording(&event_of(event), false)
        };
        let checks = vec!["Test".to_string(), "Lint".to_string()];
        assert_eq!(
            changed(PullChange::ChecksFailed { checks }),
            Some((
                NoticeKind::ChecksFailed,
                "Checks failed",
                "Test, Lint".to_string()
            ))
        );
        let by = vec!["alice".to_string()];
        assert_eq!(
            changed(PullChange::Commented { by }),
            Some((NoticeKind::Review, "New comment", "By alice".to_string()))
        );
        assert_eq!(
            changed(PullChange::Merged),
            Some((
                NoticeKind::MergedOrClosed,
                "Merged",
                "Put the task away?".to_string()
            ))
        );
        // Sending by itself paused is said with its cap; resumed, by the user, is not.
        let paused = |without_you| {
            changed(PullChange::FixesPaused {
                per_hour: 3,
                without_you,
            })
        };
        let said = |why: &str| {
            Some((
                NoticeKind::Paused,
                "Stopped sending by itself",
                why.to_string(),
            ))
        };
        assert_eq!(
            paused(false),
            said("At most 3 an hour: resume it on the pull request")
        );
        assert_eq!(
            paused(true),
            said(
                "Sent 3 times without a message from you: write in the task, or resume it on the \
                 pull request"
            )
        );
        assert_eq!(changed(PullChange::FixesResumed), None);
        let why = "no agent `gone` is set up".to_string();
        assert_eq!(
            changed(PullChange::FixNotSent { why: why.clone() }),
            Some((NoticeKind::Paused, "Could not send to the agent", why))
        );
    }

    fn event_of(event: AgentEvent) -> SessionEvent {
        self::event(None, event)
    }

    #[test]
    fn a_pull_request_in_a_group_tasks_session_names_its_repository() {
        assert_eq!(pull_words("login", None, 142), "login #142");
        assert_eq!(pull_words("login", Some("api"), 12), "login api#12");
    }

    const LOUD: Loudness = Loudness::Quiet;

    #[test]
    fn a_task_removed_by_itself_says_where_and_what_was_passed_over() {
        let plain = removed_notice("demo", "one", 30, &[], LOUD);
        assert_eq!(plain.session_id, 0);
        assert_eq!(plain.kind, NoticeKind::Removed);
        assert_eq!(plain.title, "Removed: one");
        assert_eq!(plain.body, "demo / one\nPut away for 30 days");
        assert_eq!(
            removed_notice("demo", "one", 1, &[], LOUD).body,
            "demo / one\nPut away for 1 day"
        );
        let notes = [
            "the branch richi/one was kept: its commits are nowhere else".to_string(),
            "teardown failed".to_string(),
        ];
        assert_eq!(
            removed_notice("demo", "one", 30, &notes, LOUD).body,
            "demo / one\nthe branch richi/one was kept: its commits are nowhere else; \
             teardown failed"
        );
    }

    #[test]
    fn a_schedule_that_paused_itself_says_where_it_goes_and_why() {
        let notice = paused_notice(
            "Schedule",
            Some("Fix login (demo / one)"),
            "Its session is closed",
            LOUD,
        );
        assert_eq!(notice.session_id, 0);
        assert_eq!(notice.kind, NoticeKind::Paused);
        assert_eq!(notice.title, "Schedule paused");
        assert_eq!(notice.body, "Fix login (demo / one)\nIts session is closed");
        assert_eq!(
            paused_notice("Schedule", None, "Its session is closed", LOUD).body,
            "Its session is closed"
        );
    }

    #[test]
    fn detail_is_one_line_that_fits() {
        assert_eq!(glance("\n  Done.  \nMore below."), "Done.");
        assert_eq!(glance(""), "");
        let long = "é".repeat(300);
        let cut = glance(&long);
        assert_eq!(cut.chars().count(), MAX_DETAIL);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn every_kind_has_its_key_as_it_is_serialised_and_is_found_by_it() {
        for kind in NoticeKind::ALL {
            assert_eq!(json!(kind), json!(kind.key()));
            assert_eq!(NoticeKind::find(kind.key()), Some(kind));
            assert_ne!(kind.label(), "");
        }
        assert_eq!(NoticeKind::find("later"), None);
    }

    #[test]
    fn a_sound_is_the_systems_none_or_one_listed_by_its_name() {
        let available = ["Glass".to_string(), "Submarine".to_string()];
        let tone = |chosen: &str| tone_of(chosen, || available.to_vec());
        assert_eq!(tone("default"), Tone::SystemDefault);
        assert_eq!(tone("  "), Tone::SystemDefault);
        assert_eq!(tone("none"), Tone::Silent);
        // In any case, as the sound is listed.
        assert_eq!(tone(" glass "), Tone::Named("Glass".to_string()));
        assert_eq!(tone("Submarine"), Tone::Named("Submarine".to_string()));
        // One that is not on this Mac plays the system's.
        assert_eq!(tone("Bell"), Tone::SystemDefault);
        assert_eq!(tone_of("Glass", Vec::new), Tone::SystemDefault);
        // The sounds are listed only for a sound chosen by its name.
        let unlisted = || -> Vec<String> { panic!("listed for no name") };
        assert_eq!(tone_of("default", unlisted), Tone::SystemDefault);
        assert_eq!(tone_of(" ", unlisted), Tone::SystemDefault);
        assert_eq!(tone_of("NONE", unlisted), Tone::Silent);
    }

    #[test]
    fn the_sounds_are_the_aiff_files_of_their_folder_sorted() {
        let dir = tempfile::tempdir().expect("temp dir");
        for name in ["Tink.aiff", "Basso.aiff", "notes.txt"] {
            std::fs::write(dir.path().join(name), "").expect("writes");
        }
        assert_eq!(sounds_in(dir.path()), ["Basso", "Tink"]);
        assert_eq!(sounds_in(&dir.path().join("missing")), Vec::<String>::new());
    }

    #[test]
    fn each_level_tells_a_notice_with_its_sound_quietly_or_not_at_all() {
        let mut settings = Settings {
            notify_sound: "none".to_string(),
            ..Settings::default()
        };
        let kind = NoticeKind::Finished;
        let told = |settings: &Settings, kind| {
            let level = level_of(settings, kind)?;
            loudness_at(level, &settings.notify_sound)
        };
        assert_eq!(told(&settings, kind), Some(Loudness::Sound(Tone::Silent)));
        settings
            .notify
            .insert(kind.key().to_string(), NotifyLevel::Quiet);
        assert_eq!(told(&settings, kind), Some(Loudness::Quiet));
        settings
            .notify
            .insert(kind.key().to_string(), NotifyLevel::Off);
        assert_eq!(level_of(&settings, kind), None);
        // Notifications off tell none, whatever a kind says.
        settings.notifications = false;
        assert_eq!(level_of(&settings, NoticeKind::NeedsYou), None);
    }

    #[test]
    fn a_tried_notice_sounds_as_chosen() {
        let notice = Core::notice_try("none");
        assert_eq!(notice.session_id, 0);
        assert_eq!(notice.kind, NoticeKind::NeedsYou);
        assert_eq!(notice.loudness, Loudness::Sound(Tone::Silent));
        assert_eq!(notice.title, "Swarmed can notify you");
        assert_eq!(
            Core::notice_try("default").loudness,
            Loudness::Sound(Tone::SystemDefault)
        );
    }
}
