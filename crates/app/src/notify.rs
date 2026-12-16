//! The system's notifications: a banner for a session that needs the user while they look
//! elsewhere. Only macOS is asked; anywhere else nothing is shown.
//!
//! An installed Swarmed, which is a bundle with an identity of its own, shows them as itself
//! through the system's notification centre: the user is asked once whether it may, and
//! clicking a banner opens the session it is about. A development build has no identity, and
//! falls back on the older way of showing them as the Terminal's, which newer systems may
//! not show at all.
//!
//! A notice is shown as loud as the core says (`Notice::loudness`, `notices.rs`): nothing here
//! decides it. With a sound, the system's default or one of its sounds by name, or none at all;
//! quiet, at the system's passive level, which only adds it to the notification centre, with no
//! sound and no lit screen. A development build's banners have no such level: a quiet one is
//! shown there as any other, without a sound.
//!
//! To see banners, try them in the built app: `pnpm app:build` makes the bundle, signed ad
//! hoc, which is enough; `pnpm app` does not. `open Swarmed.app --args notify-check` says
//! what the system allows and sends one banner with the system's sound;
//! `notify-check quiet` sends a quiet one, and `notify-check Glass` one with that sound.

use swarmed_core::{Core, Loudness, Notice};

/// What a click on a notification does: handed the session it was about.
pub(crate) type OnOpen = Box<dyn FnOnce(i64) + Send>;

#[cfg(target_os = "macos")]
mod mac {
    use std::path::Path;
    use std::time::Duration;

    use block2::RcBlock;
    use mac_usernotifications::{InterruptionLevel, Notification, check_bundle};
    use objc2::runtime::Bool;
    use objc2_foundation::NSError;
    use objc2_user_notifications::{UNAuthorizationOptions, UNUserNotificationCenter};
    use swarmed_core::{Loudness, Notice, Tone};

    use super::OnOpen;

    /// The application a development build's notifications are shown as. An app that was not
    /// installed has no identity of its own for the system to show.
    const DEVELOPMENT_SENDER: &str = "com.apple.Terminal";

    /// How long a banner nobody touched stays in the notification centre. It also bounds how
    /// long Swarmed waits to hear of a click, which the system reports for no longer anyway
    /// once its list has been cleared.
    const KEPT: Duration = Duration::from_hours(12);

    /// Whether `executable` is the program of an application bundle: `Name.app/Contents/MacOS/`
    /// is where it lies.
    pub(super) fn lies_in_bundle(executable: &Path) -> bool {
        let named = |folder: Option<&Path>, name: &str| {
            folder
                .and_then(Path::file_name)
                .is_some_and(|is| is == name)
        };
        let programs = executable.parent();
        let contents = programs.and_then(Path::parent);
        let bundle = contents.and_then(Path::parent);
        let is_app = bundle
            .and_then(Path::extension)
            .is_some_and(|extension| extension == "app");
        named(programs, "MacOS") && named(contents, "Contents") && is_app
    }

    /// Whether this is an installed Swarmed, which the notification centre knows by name.
    ///
    /// Having a bundle identifier is not enough, because a development build gets one the
    /// moment it shows its first notice: showing it as the Terminal's works by making the
    /// program answer to the Terminal's identifier from then on. Asked again, it looked like
    /// a bundle, the next notice went to the notification centre, and that ends the whole
    /// process with an exception that cannot be caught here. So the program also has to lie
    /// where a bundle keeps its own, which nothing changes while it runs.
    pub(crate) fn has_identity() -> bool {
        let bundled = std::env::current_exe().is_ok_and(|executable| lies_in_bundle(&executable));
        bundled && check_bundle().is_ok()
    }

    /// Asks the user, the first time, whether Swarmed may show notifications. Whatever they
    /// say is theirs to change in the system's settings; a refusal only means no banners.
    ///
    /// The count on the icon is asked for along with banners and sounds: an app the
    /// notification centre knows is only allowed a badge if it asked for one.
    pub(crate) fn ask_permission() {
        if !has_identity() {
            return;
        }
        let wanted = UNAuthorizationOptions::Alert
            | UNAuthorizationOptions::Sound
            | UNAuthorizationOptions::Badge;
        // The answer is the system's to keep: every notice finds out for itself.
        let heard = RcBlock::new(|_granted: Bool, _error: *mut NSError| {});
        UNUserNotificationCenter::currentNotificationCenter()
            .requestAuthorizationWithOptions_completionHandler(wanted, &heard);
    }

    /// `notice` as a notification of Swarmed's own, as loud as it says.
    pub(super) fn notification_of(notice: &Notice) -> Notification {
        let notification = Notification::new()
            .title(&notice.title)
            .message(&notice.body)
            // The notices of one session are kept together in the notification centre.
            .thread_id(format!("session-{}", notice.session_id))
            .timeout(KEPT);
        match &notice.loudness {
            Loudness::Quiet => notification.interruption_level(InterruptionLevel::Passive),
            Loudness::Sound(Tone::SystemDefault) => notification.default_sound(),
            Loudness::Sound(Tone::Named(name)) => notification.sound(name.as_str()),
            // Given no sound, it plays none.
            Loudness::Sound(Tone::Silent) => notification,
        }
    }

    /// Shows `notice` as Swarmed's own and waits to hear whether it was clicked.
    async fn show_as_swarmed(notice: Notice, on_open: OnOpen) {
        let sent = notification_of(&notice).send().await;
        super::trace(&format!("{}: sent={}", notice.title, sent.is_ok()));
        let Ok(shown) = sent else {
            return;
        };
        if shown
            .response()
            .await
            .is_ok_and(|said| said.is_default_action())
        {
            on_open(notice.session_id);
        }
    }

    /// Shows `notice` as the Terminal's, since this build is nobody the system knows. That way
    /// has no quiet level: a quiet notice is shown as any other, without a sound.
    fn show_as_terminal(notice: &Notice) {
        use mac_notification_sys::{Notification, set_application};

        // Only the first call sets it; every later one reports that it is set already.
        set_application(DEVELOPMENT_SENDER).ok();
        let mut notification = Notification::new();
        let notification = notification.title(&notice.title).message(&notice.body);
        let notification = match &notice.loudness {
            Loudness::Sound(Tone::SystemDefault) => notification.default_sound(),
            Loudness::Sound(Tone::Named(name)) => notification.sound(name),
            Loudness::Sound(Tone::Silent) | Loudness::Quiet => notification,
        };
        notification.asynchronous(true).send().ok();
    }

    pub(crate) fn show(notice: &Notice, on_open: OnOpen) {
        if has_identity() {
            let showing = show_as_swarmed(notice.clone(), on_open);
            drop(tauri::async_runtime::spawn(showing));
        } else {
            show_as_terminal(notice);
        }
    }
}

/// The variable that names a file to note in what became of each notice. For finding out why
/// one did not appear: nobody can look into the notification centre from outside.
const TRACE_VARIABLE: &str = "SWARMED_NOTIFY_TRACE";

/// Notes `line` in the file `SWARMED_NOTIFY_TRACE` names, if it names one. A notice's title
/// is the session's title and what happened, never what a tool was given.
pub(crate) fn trace(line: &str) {
    use std::io::Write;

    let Some(path) = std::env::var_os(TRACE_VARIABLE) else {
        return;
    };
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path);
    if let Ok(mut file) = file {
        writeln!(file, "{line}").ok();
    }
}

/// Asks the user, the first time, whether Swarmed may show notifications.
#[cfg(target_os = "macos")]
pub(crate) fn ask_permission() {
    mac::ask_permission();
}

/// Asks nothing: this system's notifications are not known here.
#[cfg(not(target_os = "macos"))]
pub(crate) fn ask_permission() {}

/// Shows `notice` and returns at once. `on_open` is called if the user clicks it, which only
/// an installed Swarmed gets to hear of. A notification that cannot be shown is not an error:
/// the app itself shows the same.
#[cfg(target_os = "macos")]
pub(crate) fn show(notice: &Notice, on_open: OnOpen) {
    // The tests call the commands that show one, and show nothing on the Mac they run on.
    if cfg!(test) {
        return;
    }
    mac::show(notice, on_open);
}

/// Shows nothing: this system's notifications are not known here.
#[cfg(not(target_os = "macos"))]
pub(crate) fn show(_notice: &Notice, _on_open: OnOpen) {}

/// The word after `notify-check` that has it send a quiet notice.
const QUIET_WORD: &str = "quiet";

/// The notice `notify-check` sends, as the word after it asks: `quiet` a quiet one, a sound's
/// name (or `none`) one with that sound, and none one with the system's sound.
pub(crate) fn sample(word: Option<&str>) -> Notice {
    match word {
        Some(word) if word.eq_ignore_ascii_case(QUIET_WORD) => Notice {
            loudness: Loudness::Quiet,
            ..Core::notice_try("")
        },
        word => Core::notice_try(word.unwrap_or_default()),
    }
}

/// What a check of the notifications found, having sent `notice`, in words for a terminal.
#[cfg(target_os = "macos")]
pub(crate) async fn check(notice: &Notice) -> String {
    use mac_usernotifications::{get_notification_settings, request_auth};

    if !mac::has_identity() {
        return "not a bundle: run the built Swarmed.app, not a development build".to_string();
    }
    mac::ask_permission();
    let allowed = request_auth().await;
    let settings = get_notification_settings().await;
    let sent = mac::notification_of(notice).send().await;
    format!(
        "allowed: {allowed:?}\nsettings: {settings:?}\nloudness: {:?}\nsent: {:?}",
        notice.loudness,
        sent.map(|shown| shown.notification_id().to_string())
    )
}

/// Says that there is nothing to check here. A future, as on macOS, though nothing is waited for.
#[cfg(not(target_os = "macos"))]
pub(crate) fn check(_notice: &Notice) -> std::future::Ready<String> {
    std::future::ready("notifications are only shown on macOS".to_string())
}

#[cfg(test)]
mod sample_tests {
    use swarmed_core::{Loudness, Tone};

    use super::sample;

    #[test]
    fn a_check_sends_the_system_s_sound_unless_its_word_asks_for_quiet_or_another() {
        assert_eq!(sample(None).loudness, Loudness::Sound(Tone::SystemDefault));
        assert_eq!(sample(Some("quiet")).loudness, Loudness::Quiet);
        assert_eq!(sample(Some("Quiet")).loudness, Loudness::Quiet);
        assert_eq!(sample(Some("none")).loudness, Loudness::Sound(Tone::Silent));
        // A sound this system does not have plays its own.
        let unheard = sample(Some("swarmed-no-such-sound")).loudness;
        assert_eq!(unheard, Loudness::Sound(Tone::SystemDefault));
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::path::Path;

    use super::mac::{has_identity, lies_in_bundle};

    #[test]
    fn only_a_program_inside_an_application_bundle_is_one_the_system_knows() {
        let installed = "/Applications/Swarmed.app/Contents/MacOS/swarmed-app";
        assert!(lies_in_bundle(Path::new(installed)));
        // A development build, which carries a bundle identifier all the same.
        assert!(!lies_in_bundle(Path::new("/repo/target/debug/swarmed-app")));
        assert!(!lies_in_bundle(Path::new("/repo/Swarmed.app/swarmed-app")));
        assert!(!lies_in_bundle(Path::new("/MacOS/swarmed-app")));
        assert!(!lies_in_bundle(Path::new("swarmed-app")));
    }

    #[test]
    fn a_build_shown_as_the_terminal_does_not_come_to_look_like_a_bundle() {
        assert!(!has_identity());
        // What showing a notice as the Terminal's does first.
        mac_notification_sys::set_application("com.apple.Terminal").ok();
        // The program now answers to an identifier, which used to pass for an identity.
        assert!(mac_usernotifications::check_bundle().is_ok());
        assert!(!has_identity());
    }
}
