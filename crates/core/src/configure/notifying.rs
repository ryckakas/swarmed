//! The `notifications` kind of `configure`: how each kind of notice tells the user, the one
//! sound they play, and whether the session's own repository is muted (`notices.rs`,
//! `muting.rs`).
//!
//! Listing is done at once. Every change is proposed, never made at once: what notifies
//! decides what the user hears of agents' work, as hiding tool calls decides what they see, and
//! an agent that read something hostile must not quieten the requests it is about to make. The
//! proposal holds only what differs from what is set now, each part with what it was: a kind's
//! level, the sound, the mute. What cannot be made is refused before the user is asked: a kind
//! or a level there is not, a sound that is not on this Mac, and a mute from a chat, which has
//! no repository. There is nothing to remove, only levels to set, so `remove` is refused. The
//! switch that turns every notice off (`notifications`) is not offered.

use std::collections::BTreeMap;

use serde_json::Value;

use super::{Asked, Change, listed, refused};
use crate::settings::{DEFAULT_SOUND, NO_SOUND};
use crate::{Core, NoticeKind, NotifyLevel, Result, Settings, notify_sounds};

/// What an agent is told a save takes.
const SAVE_HELP: &str = "save with `levels`, an object of kinds by key and sound, quiet or off \
    ({\"finished\": \"quiet\"}), `sound` (default, none or a sound listed), or `muted` (true or \
    false, this repository); each change is proposed to the user";

/// A change of how notices notify, as the user is asked to agree to it: only what differs from
/// what is set now, each part with what it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Notifying {
    /// The kinds whose level changes, each with the level it has and the one it would have.
    levels: Vec<(NoticeKind, NotifyLevel, NotifyLevel)>,
    /// The sound as it is and as it would be, if it changes.
    sound: Option<(String, String)>,
    /// The session's repository, by name, and whether it would be muted, if that changes.
    mute: Option<(String, bool)>,
}

/// A level in the word `[notify]` keeps it as.
const fn level_word(level: NotifyLevel) -> &'static str {
    match level {
        NotifyLevel::Sound => "sound",
        NotifyLevel::Quiet => "quiet",
        NotifyLevel::Off => "off",
    }
}

/// A sound as the user is shown it.
fn sound_said(sound: &str) -> &str {
    match sound {
        DEFAULT_SOUND => "the system's",
        NO_SOUND => "none",
        named => named,
    }
}

/// What muting `project`, or letting it notify again, does, as the user is shown it.
fn mute_said(project: &str, muted: bool) -> String {
    if muted {
        format!(
            "{project}: muted, none of its notices shown. Its sessions still count on the Dock \
             and in the inbox."
        )
    } else {
        format!("{project}: notifies again, as the levels say.")
    }
}

impl Notifying {
    /// What the user is asked, in a line.
    pub(super) fn title(&self) -> String {
        match (&self.levels[..], &self.sound, &self.mute) {
            ([], None, Some((project, true))) => format!("Mute notifications of {project}?"),
            ([], None, Some((project, false))) => format!("Notify of {project} again?"),
            ([], Some(_), None) => "Change the sound notices play?".to_string(),
            ([], ..) => "Change how notices notify you?".to_string(),
            _ => "Change how these notices notify you?".to_string(),
        }
    }

    /// `settings` with the levels and the sound as this change sets them; every other kind's
    /// level as it is, one this version does not know included.
    fn applied_to(&self, mut settings: Settings) -> Settings {
        let levels = self.levels.iter();
        settings
            .notify
            .extend(levels.map(|(kind, _, to)| (kind.key().to_string(), *to)));
        if let Some((_, to)) = &self.sound {
            settings.notify_sound.clone_from(to);
        }
        settings
    }

    /// Exactly what changes, a line each: a kind's level and the sound from what they are to
    /// what they would be, and the mute.
    pub(super) fn detail(&self) -> String {
        let levels = self.levels.iter().map(|(kind, from, to)| {
            let (from, to) = (level_word(*from), level_word(*to));
            format!("{}: {from} → {to}", kind.label())
        });
        let sound = self
            .sound
            .iter()
            .map(|(from, to)| format!("Sound: {} → {}", sound_said(from), sound_said(to)));
        let mute = self
            .mute
            .iter()
            .map(|(project, muted)| mute_said(project, *muted));
        levels
            .chain(sound)
            .chain(mute)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// The kind a key an agent gave stands for, in any case, with dashes or spaces for underscores.
fn kind_asked(key: &str) -> Result<NoticeKind> {
    let key = key.trim().to_lowercase().replace(['-', ' '], "_");
    NoticeKind::find(&key).ok_or_else(|| {
        let kinds: Vec<&str> = NoticeKind::ALL.iter().map(|kind| kind.key()).collect();
        refused(format!(
            "there is no kind of notice `{key}`; the kinds are {}",
            kinds.join(", ")
        ))
    })
}

/// The levels a `configure` call gives, by kind.
fn levels_asked(asked: &Asked<'_>) -> Result<BTreeMap<NoticeKind, NotifyLevel>> {
    let level = |(key, value): (&String, &Value)| {
        let kind = kind_asked(key)?;
        let word = value.as_str().map(|word| word.trim().to_lowercase());
        let level = word.and_then(|word| serde_json::from_value(Value::String(word)).ok());
        let level =
            level.ok_or_else(|| refused(format!("`levels.{key}` is one of sound, quiet, off")))?;
        Ok((kind, level))
    };
    asked.entries("levels")?.into_iter().map(level).collect()
}

/// The sound a `configure` call gives, as it would be kept: `default`, `none`, or a sound on
/// this Mac by its name as listed, in any case. `None` if none is given.
fn sound_asked(asked: &Asked<'_>) -> Result<Option<String>> {
    if !asked.has("sound") {
        return Ok(None);
    }
    let given = asked.word("sound");
    if given.eq_ignore_ascii_case(DEFAULT_SOUND) {
        return Ok(Some(DEFAULT_SOUND.to_string()));
    }
    if given.eq_ignore_ascii_case(NO_SOUND) {
        return Ok(Some(NO_SOUND.to_string()));
    }
    let sounds = notify_sounds();
    let found = sounds.iter().find(|name| name.eq_ignore_ascii_case(given));
    let found = found.ok_or_else(|| {
        refused(format!(
            "there is no sound `{given}` here; `sound` is default, none, or one of: {}",
            listed(&sounds, "no others here").replace('\n', ", ")
        ))
    })?;
    Ok(Some(found.clone()))
}

/// Whether a `configure` call mutes the session's repository, or lets it notify again. `None`
/// if it does not say.
fn muted_asked(asked: &Asked<'_>) -> Result<Option<bool>> {
    if !asked.has("muted") {
        return Ok(None);
    }
    let muted = asked.0.get("muted").and_then(Value::as_bool);
    muted
        .map(Some)
        .ok_or_else(|| refused("`muted` is true or false"))
}

impl Core {
    /// Lists how notices notify, or proposes a change of it, for session `from`.
    pub(super) fn configure_notifications(
        &self,
        from: i64,
        op: &str,
        asked: &Asked<'_>,
    ) -> Result<String> {
        match op {
            "list" => self.notifications_listed(from),
            "save" => self.configure_notifications_save(from, asked),
            _ => Err(refused(format!(
                "notifications are set, not removed: {SAVE_HELP}"
            ))),
        }
    }

    /// How notices notify, for an agent: the switch, each kind's level, the sound and the
    /// sounds there are, and whether the session's repository is muted.
    fn notifications_listed(&self, from: i64) -> Result<String> {
        let settings = self.settings()?;
        let switch = if settings.notifications {
            "Notifications are on."
        } else {
            "Notifications are off: none is shown, whatever the levels say."
        };
        let lines: Vec<String> = NoticeKind::ALL
            .iter()
            .map(|kind| {
                let level = level_word(settings.notify_level(*kind));
                format!("{} ({}): {level}", kind.key(), kind.label())
            })
            .collect();
        let sounds = notify_sounds();
        let sounds = listed(&sounds, "no others here").replace('\n', ", ");
        let project = self.project_of_session(from)?;
        let mute = match (project.chats, project.muted) {
            (true, _) => "This session is a chat: it has no repository to mute.".to_string(),
            (false, true) => format!("This repository, {}, is muted.", project.name),
            (false, false) => format!("This repository, {}, is not muted.", project.name),
        };
        Ok(format!(
            "{switch} Each kind by key (label): level.\n{}\nSound: {} (default, none, or one \
             of: {sounds}).\n{mute}\nTo change it, {SAVE_HELP}.",
            lines.join("\n"),
            settings.notify_sound
        ))
    }

    /// Proposes what a `configure` call changes of how notices notify; says so if it changes
    /// nothing.
    fn configure_notifications_save(&self, from: i64, asked: &Asked<'_>) -> Result<String> {
        let levels = levels_asked(asked)?;
        let sound = sound_asked(asked)?;
        let muted = muted_asked(asked)?;
        if levels.is_empty() && sound.is_none() && muted.is_none() {
            return Err(refused(format!("nothing to change: {SAVE_HELP}")));
        }
        let mute = match muted {
            Some(muted) => self.mute_asked(from, muted)?,
            None => None,
        };
        let settings = self.settings()?;
        let levels: Vec<_> = levels
            .into_iter()
            .map(|(kind, to)| (kind, settings.notify_level(kind), to))
            .filter(|(_, from, to)| from != to)
            .collect();
        let sound = sound
            .filter(|to| *to != settings.notify_sound)
            .map(|to| (settings.notify_sound.clone(), to));
        let change = Notifying {
            levels,
            sound,
            mute,
        };
        if change.levels.is_empty() && change.sound.is_none() && change.mute.is_none() {
            return Ok("Notices notify so already: there is nothing to change.".to_string());
        }
        self.propose(from, Change::Notify(change))
    }

    /// The mute of session `from`'s repository a call asks for, with the repository's name, if
    /// it changes anything; refused from a chat, which has no repository.
    fn mute_asked(&self, from: i64, muted: bool) -> Result<Option<(String, bool)>> {
        let project = self.project_of_session(from)?;
        if project.chats {
            return Err(refused(
                "a chat has no repository to mute: ask from a session of a repository's task",
            ));
        }
        Ok((project.muted != muted).then_some((project.name, muted)))
    }

    /// Makes a change of how notices notify that the user agreed to: the levels and the sound
    /// into the settings as they are now, and the mute. Whole or not at all: a repository to
    /// mute that was removed or renamed since it was proposed refuses the change before the
    /// settings are written.
    pub(super) fn notify_apply(&self, change: &Notifying) -> Result<()> {
        if let Some((project, _)) = &change.mute {
            self.project(project)?;
        }
        if !change.levels.is_empty() || change.sound.is_some() {
            self.set_settings(&change.applied_to(self.settings()?))?;
        }
        match &change.mute {
            Some((project, muted)) => self.project_mute(project, *muted),
            None => Ok(()),
        }
    }
}
