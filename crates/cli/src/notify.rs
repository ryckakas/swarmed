//! `swarmed notify`: how each kind of notice tells you, and the sound they play, as Settings
//! sets them (`notices.rs` in the core).
//!
//! Listed, `notifications` comes first, since off it tells none whatever the kinds say; then
//! each kind with its level, the sound, and the muted repositories, if any. A kind is named by
//! its key, `needs_you` or `needs-you` alike. A sound is `default`, `none` or one of the
//! system's, in any case, kept as the system lists it: one that is not there is refused here,
//! though the core would play the default for it. Muting a repository is `swarmed project
//! mute`.

use anyhow::{Result, bail};
use clap::{Args, ValueEnum};
use swarmed_core::{Core, NoticeKind, NotifyLevel, Settings, notify_sounds};

use crate::say;

/// What `swarmed notify` is given: nothing to list, a kind and its level, or a sound.
#[derive(Debug, Args)]
pub(crate) struct NotifyArgs {
    /// The kind of notice to set, such as `needs-you` or `finished`: listed by `swarmed
    /// notify`.
    #[arg(requires = "level", conflicts_with_all = ["sound", "sounds"])]
    kind: Option<String>,
    /// How notices of KIND tell you: `sound`; `quiet`, in the notification centre with no
    /// sound and no lit screen; or `off`.
    #[arg(value_enum)]
    level: Option<Level>,
    /// The sound every notice told with a sound plays: `default`, the system's; `none`; or
    /// one of those `--sounds` lists, such as `Glass`.
    #[arg(long, value_name = "NAME", conflicts_with = "sounds")]
    sound: Option<String>,
    /// List the sounds a notice can play on this system.
    #[arg(long)]
    sounds: bool,
}

/// How loudly a kind of notice tells you, as typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Level {
    Sound,
    Quiet,
    Off,
}

impl From<Level> for NotifyLevel {
    fn from(level: Level) -> Self {
        match level {
            Level::Sound => Self::Sound,
            Level::Quiet => Self::Quiet,
            Level::Off => Self::Off,
        }
    }
}

/// The sound `notify_sound` names for the system's own.
const DEFAULT_SOUND: &str = "default";
/// The sound `notify_sound` names for none.
const NO_SOUND: &str = "none";

/// Lists the sounds, sets the sound or a kind's level and says what it is now, or lists how
/// each kind tells.
pub(crate) fn run(core: &Core, args: NotifyArgs) -> Result<()> {
    if args.sounds {
        for sound in notify_sounds() {
            say(&sound);
        }
        return Ok(());
    }
    if let Some(sound) = args.sound {
        let notify_sound = sound_named(&sound, &notify_sounds())?;
        let settings = Settings {
            notify_sound,
            ..core.settings()?
        };
        core.set_settings(&settings)?;
        say(&format!("sound\t{}", core.settings()?.notify_sound));
        return Ok(());
    }
    if let (Some(kind), Some(level)) = (args.kind, args.level) {
        let kind = kind_named(&kind)?;
        let mut settings = core.settings()?;
        settings.notify.insert(kind.key().to_string(), level.into());
        core.set_settings(&settings)?;
        let now = core.settings()?.notify_level(kind);
        say(&format!("{}\t{}", kind.key(), level_word(now)));
        return Ok(());
    }
    let muted: Vec<String> = core
        .projects()?
        .into_iter()
        .filter(|project| project.muted)
        .map(|project| project.name)
        .collect();
    for line in listed(&core.settings()?, &muted) {
        say(&line);
    }
    Ok(())
}

/// The kind `word` names, by its key with `-` or `_` between words, or why there is none.
fn kind_named(word: &str) -> Result<NoticeKind> {
    let key = word.trim().to_ascii_lowercase().replace('-', "_");
    if let Some(kind) = NoticeKind::find(&key) {
        return Ok(kind);
    }
    let kinds: Vec<&str> = NoticeKind::ALL.iter().map(|kind| kind.key()).collect();
    bail!("no kind of notice is called `{word}`: {}", kinds.join(", "))
}

/// The sound `word` names, as `notify_sound` keeps it: `default` or `none`, or one of
/// `available` in any case, as it is listed. Any other is refused.
fn sound_named(word: &str, available: &[String]) -> Result<String> {
    let word = word.trim();
    if let Some(special) = [DEFAULT_SOUND, NO_SOUND]
        .into_iter()
        .find(|special| special.eq_ignore_ascii_case(word))
    {
        return Ok(special.to_string());
    }
    let listed = available
        .iter()
        .find(|sound| sound.eq_ignore_ascii_case(word));
    match listed {
        Some(sound) => Ok(sound.clone()),
        None => bail!(
            "no sound is called `{word}` here: `default`, `none` or one `swarmed notify \
             --sounds` lists"
        ),
    }
}

/// A level as it is typed and listed.
fn level_word(level: NotifyLevel) -> &'static str {
    match level {
        NotifyLevel::Sound => "sound",
        NotifyLevel::Quiet => "quiet",
        NotifyLevel::Off => "off",
    }
}

/// What `swarmed notify` lists, one line each: the switch, each kind with its level, the
/// sound, and the `muted` repositories if there are any.
fn listed(settings: &Settings, muted: &[String]) -> Vec<String> {
    let switch = if settings.notifications { "on" } else { "off" };
    let mut lines = vec![format!("notifications\t{switch}")];
    lines.extend(NoticeKind::ALL.iter().map(|&kind| {
        format!(
            "{}\t{}",
            kind.key(),
            level_word(settings.notify_level(kind))
        )
    }));
    lines.push(format!("sound\t{}", settings.notify_sound));
    if !muted.is_empty() {
        lines.push(format!("muted\t{}", muted.join(", ")));
    }
    lines
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;

    #[derive(Debug, Parser)]
    struct Cli {
        #[command(flatten)]
        args: NotifyArgs,
    }

    /// `swarmed notify` with `words` after it, as read, or `None` if it is refused.
    fn parsed(words: &[&str]) -> Option<NotifyArgs> {
        let words = ["notify"].iter().chain(words);
        Cli::try_parse_from(words).ok().map(|cli| cli.args)
    }

    #[test]
    fn a_kind_is_set_with_its_level_and_a_sound_or_the_sounds_alone() {
        let listing = parsed(&[]).expect("reads");
        assert!(listing.kind.is_none() && listing.sound.is_none() && !listing.sounds);
        let set = parsed(&["needs-you", "quiet"]).expect("reads");
        assert_eq!(
            (set.kind.as_deref(), set.level),
            (Some("needs-you"), Some(Level::Quiet))
        );
        let sound = parsed(&["--sound", "Glass"]).expect("reads");
        assert_eq!(sound.sound.as_deref(), Some("Glass"));
        assert!(parsed(&["--sounds"]).expect("reads").sounds);
        // A kind needs its level, a level is one of three, and one thing is set at a time.
        assert!(parsed(&["finished"]).is_none());
        assert!(parsed(&["finished", "loud"]).is_none());
        assert!(parsed(&["finished", "off", "--sound", "Glass"]).is_none());
        assert!(parsed(&["--sound", "Glass", "--sounds"]).is_none());
    }

    #[test]
    fn a_kind_is_named_by_its_key_with_dashes_or_underscores() {
        assert_eq!(
            kind_named("needs-you").expect("known"),
            NoticeKind::NeedsYou
        );
        assert_eq!(
            kind_named("needs_you").expect("known"),
            NoticeKind::NeedsYou
        );
        assert_eq!(
            kind_named("Merged-Or-Closed").expect("known"),
            NoticeKind::MergedOrClosed
        );
        let said = kind_named("loud").expect_err("unknown").to_string();
        assert!(said.starts_with("no kind of notice is called `loud`: needs_you, finished"));
        assert!(said.ends_with("removed, paused"), "{said}");
    }

    #[test]
    fn a_sound_is_kept_as_the_system_lists_it_and_one_it_has_not_is_refused() {
        let available = vec!["Glass".to_string(), "Submarine".to_string()];
        let named = |word: &str| sound_named(word, &available);
        assert_eq!(named("glass").expect("listed"), "Glass");
        assert_eq!(named("SUBMARINE").expect("listed"), "Submarine");
        assert_eq!(named("Default").expect("the system's"), DEFAULT_SOUND);
        assert_eq!(named("none").expect("no sound"), NO_SOUND);
        assert!(named("Glas").is_err());
        // Where the system has none, only its own and none are there.
        assert!(sound_named("Glass", &[]).is_err());
    }

    #[test]
    fn the_listing_has_the_switch_every_kind_the_sound_and_the_muted_repositories() {
        let mut settings = Settings::default();
        settings
            .notify
            .insert("finished".to_string(), NotifyLevel::Quiet);
        settings
            .notify
            .insert("checks_passed".to_string(), NotifyLevel::Off);
        settings.notify_sound = "Glass".to_string();
        let lines = listed(&settings, &[]);
        assert_eq!(lines.len(), 1 + NoticeKind::ALL.len() + 1);
        assert_eq!(lines[0], "notifications\ton");
        assert_eq!(lines[1], "needs_you\tsound");
        assert_eq!(lines[2], "finished\tquiet");
        assert!(lines.contains(&"checks_passed\toff".to_string()));
        assert_eq!(lines.last().map(String::as_str), Some("sound\tGlass"));

        settings.notifications = false;
        let muted = ["demo".to_string(), "side".to_string()];
        let lines = listed(&settings, &muted);
        assert_eq!(lines[0], "notifications\toff");
        assert_eq!(lines.last().map(String::as_str), Some("muted\tdemo, side"));
    }
}
