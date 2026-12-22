//! The task's own Android virtual device, made from the picked one's two files (`android.rs`
//! says what they hold and why only they are copied).

use std::path::{Path, PathBuf};

/// Whether `name` can be an AVD's: letters, digits, `.`, `_` and `-`, not starting with a dot.
pub(super) fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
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
/// the same, but for its own id and shown name where it has them, and without any line that
/// names a file in the picked one's folder.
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
    lines.join("\n") + "\n"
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
            config,
            "the same, byte for byte"
        );
        // As Android Studio writes them: its own id and name, and perhaps a card of its own.
        let studio = "AvdId=Pixel_9\nhw.ramSize=4096\navd.ini.displayname=Pixel 9\n\
                      sdcard.path=/Users/a/.android/avd/Pixel_9_API_37.2.avd/sdcard.img\n";
        let own = config_for(studio, picked_folder, "swarmed_7", display);
        assert_eq!(
            own,
            "AvdId=swarmed_7\nhw.ramSize=4096\navd.ini.displayname=demo/one (Swarmed)\n"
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
    fn only_a_plain_name_is_taken_for_an_avd() {
        assert!(plain_name("Pixel_9_API_36"));
        assert!(plain_name("my-phone.2"));
        for odd in ["", ".hidden", "../x", "a b", "INFO    | Storing crashdata"] {
            assert!(!plain_name(odd), "{odd}");
        }
    }
}
