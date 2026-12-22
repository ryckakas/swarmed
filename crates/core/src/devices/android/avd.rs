//! The task's own Android virtual device, made from the picked one's two files (`android.rs`
//! says what they hold and why only they are copied).
//!
//! - **It has a hardware keyboard** (`hw.keyboard=yes`), whatever the picked one says. Android
//!   Studio makes a phone with `hw.keyboard=no`, and an emulator without one passes on none of
//!   the keys it is sent, its hardware buttons' included: the Device pane, over the emulator's
//!   gRPC, could neither type a letter nor press Home or Back (seen on API 37). With one, the
//!   Mac's keyboard also types into its window, and Android hides its soft keyboard by
//!   default, which suits both. Written as the AVD is copied, and made sure of at each start
//!   for one copied before ([`keyboard_on`]): its `config.ini` is written again only where it
//!   says otherwise. The user's own AVD is never touched.

use std::path::{Path, PathBuf};

/// The line of a task's AVD's `config.ini` that lets its emulator take every key it is sent
/// (see the module's doc).
const KEYBOARD: &str = "hw.keyboard=yes";

/// Whether `name` can be an AVD's: letters, digits, `.`, `_` and `-`, not starting with a dot.
pub(super) fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// The key a line of an AVD's `.ini` or `config.ini` sets, if it sets one.
fn key_of(line: &str) -> Option<&str> {
    line.split_once('=').map(|(key, _)| key.trim())
}

/// The value of `key` in an AVD's `.ini` or `config.ini`.
fn value<'a>(ini: &'a str, key: &str) -> Option<&'a str> {
    ini.lines().find_map(|line| {
        let (named, value) = line.split_once('=')?;
        (named.trim() == key).then(|| value.trim())
    })
}

/// Makes the AVD `id` in `to_home` from the user's AVD `picked` in `from_home`, shown as
/// `display`: its two files copied, not its data.
pub(super) fn copy_avd(
    from_home: &Path,
    picked: &str,
    to_home: &Path,
    id: &str,
    display: &str,
) -> Result<(), String> {
    if !plain_name(picked) {
        return Err(format!(
            "`{picked}` is not the name of an Android virtual device"
        ));
    }
    let not_found = |error: std::io::Error| {
        format!(
            "the Android virtual device {picked} was not found in {}: {error}",
            from_home.display()
        )
    };
    let ini =
        std::fs::read_to_string(from_home.join(format!("{picked}.ini"))).map_err(not_found)?;
    let folder = value(&ini, "path")
        .map(PathBuf::from)
        .filter(|folder| folder.is_dir())
        .unwrap_or_else(|| from_home.join(format!("{picked}.avd")));
    let config = std::fs::read_to_string(folder.join("config.ini")).map_err(not_found)?;
    let own = to_home.join(format!("{id}.avd"));
    let written = |error: std::io::Error| format!("its virtual device could not be made: {error}");
    crate::pasted::private_folder(&own)
        .map_err(|error| format!("its virtual device could not be made: {error}"))?;
    std::fs::write(
        own.join("config.ini"),
        config_for(&config, &folder, id, display),
    )
    .map_err(written)?;
    // Last: its being there says the AVD is made.
    std::fs::write(to_home.join(format!("{id}.ini")), ini_for(&ini, &own, id)).map_err(written)
}

/// The `.ini` of the AVD `id` in `folder`, from the picked one's: the same, but for its own
/// folder in `path`, and a `path.rel` that names no other AVD's.
fn ini_for(picked: &str, folder: &Path, id: &str) -> String {
    let path = format!("path={}", folder.display());
    let own = |line: &str| match line.split_once('=').map(|(key, _)| key.trim()) {
        Some("path") => path.clone(),
        Some("path.rel") => format!("path.rel=avd/{id}.avd"),
        _ => line.to_string(),
    };
    let mut lines: Vec<String> = picked.lines().map(own).collect();
    if !lines.contains(&path) {
        lines.push(path);
    }
    lines.join("\n") + "\n"
}

/// The `config.ini` of the AVD `id`, from the picked one's, whose folder is `picked_folder`:
/// the same, but for its own id and shown name where it has them, without any line that names
/// a file in the picked one's folder, and with a hardware keyboard ([`with_keyboard`]).
fn config_for(picked: &str, picked_folder: &Path, id: &str, display: &str) -> String {
    let theirs = picked_folder.to_string_lossy();
    let own = |line: &str| -> Option<String> {
        let Some((key, value)) = line.split_once('=') else {
            return Some(line.to_string());
        };
        match key.trim() {
            "AvdId" => Some(format!("AvdId={id}")),
            "avd.ini.displayname" => Some(format!("avd.ini.displayname={display}")),
            _ if value.contains(theirs.as_ref()) => None,
            _ => Some(line.to_string()),
        }
    };
    let lines: Vec<String> = picked.lines().filter_map(own).collect();
    with_keyboard(&(lines.join("\n") + "\n"))
}

/// `config` with a hardware keyboard: [`KEYBOARD`] in place of its first `hw.keyboard` line,
/// any other left out, or last where it has none.
fn with_keyboard(config: &str) -> String {
    let mut lines = Vec::new();
    let mut said = false;
    for line in config.lines() {
        if key_of(line) != Some("hw.keyboard") {
            lines.push(line);
        } else if !said {
            lines.push(KEYBOARD);
            said = true;
        }
    }
    if !said {
        lines.push(KEYBOARD);
    }
    lines.join("\n") + "\n"
}

/// Makes sure the task's AVD in `folder` has a hardware keyboard, for one copied before Swarmed
/// gave it one: its `config.ini` is written again only where it says otherwise.
pub(super) fn keyboard_on(folder: &Path) -> Result<(), String> {
    let path = folder.join("config.ini");
    let failed = |error: std::io::Error| {
        format!("its virtual device could not be given a keyboard to type with: {error}")
    };
    let config = std::fs::read_to_string(&path).map_err(failed)?;
    let keyed = with_keyboard(&config);
    if keyed == config {
        return Ok(());
    }
    std::fs::write(&path, keyed).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tasks_avd_is_the_picked_ones_two_files_with_its_own_folder() {
        // As `avdmanager` writes them: no absolute path in `config.ini`, and placeholders the
        // emulator fills from the `.ini`'s name.
        let picked_folder = Path::new("/Users/a/.android/avd/Pixel_9_API_37.2.avd");
        let config = "PlayStore.enabled=false\nabi.type=arm64-v8a\navd.id=<build>\n\
                      avd.ini.encoding=UTF-8\navd.name=<build>\n\
                      disk.dataPartition.path=<temp>\nhw.ramSize=4096\n\
                      image.sysdir.1=system-images/android-37.2/google_apis/arm64-v8a/\n\
                      target=android-37.2\n";
        let display = "demo/one (Swarmed)";
        assert_eq!(
            config_for(config, picked_folder, "swarmed_7", display),
            format!("{config}hw.keyboard=yes\n"),
            "the same, byte for byte, but for a keyboard"
        );
        // As Android Studio writes them: its own id and name, no keyboard, and perhaps a card of
        // its own.
        let studio = "AvdId=Pixel_9\nhw.keyboard=no\nhw.ramSize=4096\n\
                      avd.ini.displayname=Pixel 9\n\
                      sdcard.path=/Users/a/.android/avd/Pixel_9_API_37.2.avd/sdcard.img\n";
        let own = config_for(studio, picked_folder, "swarmed_7", display);
        assert_eq!(
            own,
            "AvdId=swarmed_7\nhw.keyboard=yes\nhw.ramSize=4096\n\
             avd.ini.displayname=demo/one (Swarmed)\n"
        );

        let ini = "avd.ini.encoding=UTF-8\npath=/Users/a/.android/avd/Pixel_9_API_37.2.avd\n\
                   path.rel=avd/Pixel_9_API_37.2.avd\ntarget=android-37.2\n";
        let folder = Path::new("/data/devices/7/android/avd/swarmed_7.avd");
        assert_eq!(
            ini_for(ini, folder, "swarmed_7"),
            "avd.ini.encoding=UTF-8\npath=/data/devices/7/android/avd/swarmed_7.avd\n\
             path.rel=avd/swarmed_7.avd\ntarget=android-37.2\n"
        );
    }

    #[test]
    fn a_tasks_avd_has_a_keyboard_written_once_and_left_as_it_is_since() {
        assert_eq!(with_keyboard("a=1\n"), "a=1\nhw.keyboard=yes\n");
        assert_eq!(
            with_keyboard("a=1\nhw.keyboard = no\nb=2\nhw.keyboard=no\n"),
            "a=1\nhw.keyboard=yes\nb=2\n",
            "in place of the first, once"
        );
        let keyed = "a=1\nhw.keyboard=yes\n";
        assert_eq!(with_keyboard(keyed), keyed);
        assert_eq!(with_keyboard(""), "hw.keyboard=yes\n");

        // A task's AVD copied before: given one at its next start, then left alone.
        let folder = tempfile::tempdir().expect("a folder");
        let config = folder.path().join("config.ini");
        std::fs::write(&config, "hw.keyboard=no\nhw.ramSize=4096\n").expect("writes");
        keyboard_on(folder.path()).expect("given one");
        let written = std::fs::read_to_string(&config).expect("reads");
        assert_eq!(written, "hw.keyboard=yes\nhw.ramSize=4096\n");
        let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        let file = std::fs::File::options()
            .write(true)
            .open(&config)
            .expect("opens");
        file.set_modified(long_ago).expect("dates it");
        keyboard_on(folder.path()).expect("has one");
        let modified = config.metadata().and_then(|meta| meta.modified());
        assert_eq!(modified.expect("dated"), long_ago, "not written again");
        let gone = folder.path().join("gone");
        assert!(keyboard_on(&gone).is_err(), "no settings to give it one in");
    }

    #[test]
    fn only_a_plain_name_is_taken_for_an_avd() {
        assert!(plain_name("Pixel_9_API_36"));
        assert!(plain_name("my-phone.2"));
        for odd in ["", ".hidden", "../x", "a b", "INFO    | Storing crashdata"] {
            assert!(!plain_name(odd), "{odd}");
        }
    }
}
