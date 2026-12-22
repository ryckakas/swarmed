//! The `devices` kind of `configure`: which iOS Simulator and which Android virtual device each
//! task's own are made from (`devices.rs`), by the settings that keep them: `ios_device_type`,
//! `ios_runtime` and `android_avd`.
//!
//! Listing is done at once. A pick is proposed, never made at once: it decides what boots on the
//! user's machine, a simulator or an emulator of gigabytes of memory, what is made in their own
//! set of simulators, and what every agent of a task is told and given in its variables. The
//! proposal holds only what differs from what is picked now, each with what it was. What cannot
//! be made is refused before the user is asked: a device type or a runtime not written as its
//! identifier, and an AVD that is not among those in the folder the emulator lists them from,
//! which is read at once. The picks are not checked against `Core::device_choices`: that asks
//! `simctl` and the emulator, which can take a minute, while a `configure` call is answered at
//! once. A device type or runtime this Mac does not have is refused by `simctl` as the task's
//! simulator is first made, with why. A task's device already made stays what it was made as.
//! Nothing is removed: an empty text picks none, or for the runtime the newest.
//!
//! How many devices may run at once (`max_devices`), how long one may sit unused
//! (`device_idle_minutes`), where the Android SDK is (`android_sdk`), whether an emulator
//! keeps a quick-boot snapshot (`android_quick_boot`) and whether it is drawn in the Device pane
//! or a window of its own (`android_display`) are not reachable, and a call that names them is
//! refused: see `configure.rs`.

use serde_json::Value;

use super::{Asked, Change, listed, refused};
use crate::{Core, Result, Settings};

/// What an agent is told a save takes.
const SAVE_HELP: &str = "save with any of `ios_device_type` (a device type's identifier, as \
    `xcrun simctl list devicetypes` writes it: \
    com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro), `ios_runtime` (a runtime's \
    identifier: com.apple.CoreSimulator.SimRuntime.iOS-27-0) and \
    `android_avd` (an Android virtual device's name, as `emulator -list-avds` writes it); an \
    empty text picks none, or for the runtime the newest installed; each change is proposed to \
    the user";

/// The settings of the devices that an agent cannot reach, not even as a proposal.
const OUT_OF_REACH: [&str; 5] = [
    "max_devices",
    "device_idle_minutes",
    "android_sdk",
    "android_quick_boot",
    "android_display",
];

/// What a device type's identifier begins with.
const DEVICE_TYPE: &str = "com.apple.CoreSimulator.SimDeviceType.";

/// What an iOS runtime's identifier begins with.
const IOS_RUNTIME: &str = "com.apple.CoreSimulator.SimRuntime.iOS-";

/// One of the picks of what tasks' devices are made from, by the setting that keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    IosDeviceType,
    IosRuntime,
    AndroidAvd,
}

impl Pick {
    const ALL: [Self; 3] = [Self::IosDeviceType, Self::IosRuntime, Self::AndroidAvd];

    /// The setting's name, which is the argument's too.
    const fn key(self) -> &'static str {
        match self {
            Self::IosDeviceType => "ios_device_type",
            Self::IosRuntime => "ios_runtime",
            Self::AndroidAvd => "android_avd",
        }
    }

    /// What the user reads it as.
    const fn label(self) -> &'static str {
        match self {
            Self::IosDeviceType => "iOS device type",
            Self::IosRuntime => "iOS runtime",
            Self::AndroidAvd => "Android virtual device",
        }
    }

    /// What is picked now.
    fn of(self, settings: &Settings) -> &str {
        match self {
            Self::IosDeviceType => &settings.ios_device_type,
            Self::IosRuntime => &settings.ios_runtime,
            Self::AndroidAvd => &settings.android_avd,
        }
    }

    fn set(self, settings: &mut Settings, value: &str) {
        let kept = match self {
            Self::IosDeviceType => &mut settings.ios_device_type,
            Self::IosRuntime => &mut settings.ios_runtime,
            Self::AndroidAvd => &mut settings.android_avd,
        };
        value.clone_into(kept);
    }

    /// A value of it as the user reads it: an empty one says what it means.
    fn said(self, value: &str) -> &str {
        match (self, value) {
            (Self::IosRuntime, "") => "the newest installed",
            (_, "") => "none",
            (_, value) => value,
        }
    }

    /// Why `value` cannot be picked, if it cannot; `avds` are the user's own AVDs, or why they
    /// could not be read.
    fn refusal(
        self,
        value: &str,
        avds: &std::result::Result<Vec<String>, String>,
    ) -> Option<String> {
        let key = self.key();
        let written_as = |prefix: &str| {
            let rest = value.strip_prefix(prefix).unwrap_or_default();
            !rest.is_empty() && !rest.contains(char::is_whitespace)
        };
        match self {
            _ if value.is_empty() => None,
            Self::IosDeviceType => (!written_as(DEVICE_TYPE)).then(|| {
                format!("`{key}` is a device type's identifier, {DEVICE_TYPE}…, not `{value}`")
            }),
            Self::IosRuntime => (!written_as(IOS_RUNTIME)).then(|| {
                format!("`{key}` is an iOS runtime's identifier, {IOS_RUNTIME}…, not `{value}`")
            }),
            Self::AndroidAvd => match avds {
                Ok(avds) if avds.iter().any(|avd| avd == value) => None,
                Ok(avds) => Some(format!(
                    "there is no Android virtual device `{value}`; there are: {}",
                    listed(avds, "none").replace('\n', ", ")
                )),
                Err(why) => Some(format!("`{value}` cannot be picked: {why}")),
            },
        }
    }
}

/// A change of what tasks' devices are made from, as the user is asked to agree to it: only
/// the picks that differ from what is picked now, each with what it is and what it would be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Picks {
    changes: Vec<(Pick, String, String)>,
}

impl Picks {
    /// What the user is asked, in a line.
    pub(super) fn title(&self) -> String {
        let ios = self
            .changes
            .iter()
            .any(|(pick, ..)| *pick != Pick::AndroidAvd);
        let android = self
            .changes
            .iter()
            .any(|(pick, ..)| *pick == Pick::AndroidAvd);
        match (ios, android) {
            (true, false) => "Change the iOS Simulator tasks get?".to_string(),
            (false, true) => "Change the Android emulator tasks get?".to_string(),
            _ => "Change the devices tasks get?".to_string(),
        }
    }

    /// Exactly what changes, a line each, from what is picked to what would be, and what that
    /// does.
    pub(super) fn detail(&self) -> String {
        let lines = self.changes.iter().map(|(pick, from, to)| {
            format!("{}: {} → {}", pick.label(), pick.said(from), pick.said(to))
        });
        let mut lines: Vec<String> = lines.collect();
        lines.push(
            "A task's own is made from this when it is first used, by you or an agent, and runs \
             in a window of its own; one made already stays what it was made as."
                .to_string(),
        );
        lines.join("\n")
    }

    /// `settings` with these picks.
    fn applied_to(&self, mut settings: Settings) -> Settings {
        for (pick, _, to) in &self.changes {
            pick.set(&mut settings, to);
        }
        settings
    }
}

/// The picks a `configure` call gives, each as it would be kept; refused for one that is not a
/// text.
fn picks_asked(asked: &Asked<'_>) -> Result<Vec<(Pick, String)>> {
    let given = Pick::ALL.into_iter().filter(|pick| asked.has(pick.key()));
    given
        .map(|pick| {
            let text = asked.0.get(pick.key()).and_then(Value::as_str);
            let text = text.ok_or_else(|| refused(format!("`{}` is a text", pick.key())))?;
            Ok((pick, text.trim().to_string()))
        })
        .collect()
}

impl Core {
    /// Lists what tasks' devices are made from, or proposes other picks, for session `from`.
    pub(super) fn configure_devices(
        &self,
        from: i64,
        op: &str,
        asked: &Asked<'_>,
    ) -> Result<String> {
        match op {
            "list" => self.devices_listed(),
            "save" => self.configure_devices_save(from, asked),
            _ => Err(refused(format!(
                "devices are picked, not removed: {SAVE_HELP}"
            ))),
        }
    }

    /// What is picked now, for an agent, with the AVDs there are and where the rest is listed.
    fn devices_listed(&self) -> Result<String> {
        let settings = self.settings()?;
        let picked: Vec<String> = Pick::ALL
            .iter()
            .map(|pick| {
                format!(
                    "{} ({}): {}",
                    pick.key(),
                    pick.label(),
                    pick.said(pick.of(&settings))
                )
            })
            .collect();
        let avds = match self.avds_kept() {
            Ok(avds) => format!(
                "The Android virtual devices here: {}.",
                listed(&avds, "none").replace('\n', ", ")
            ),
            Err(why) => format!("No Android virtual devices can be listed: {why}."),
        };
        Ok(format!(
            "Each task's own device is made from these on first use. Picked now:\n{}\n{avds} \
             The device types are those `xcrun simctl list devicetypes` lists and the iOS \
             runtimes those `xcrun simctl list runtimes` lists, by identifier. To change them, \
             {SAVE_HELP}.",
            picked.join("\n")
        ))
    }

    /// Proposes the picks a `configure` call changes; says so if it changes nothing. Refused,
    /// before the user is asked, for a pick that cannot be made and for a setting out of reach.
    fn configure_devices_save(&self, from: i64, asked: &Asked<'_>) -> Result<String> {
        if let Some(key) = OUT_OF_REACH.into_iter().find(|key| asked.has(key)) {
            return Err(refused(format!(
                "`{key}` cannot be changed by an agent: how many devices run at once, how long \
                 an unused one is left running, where the Android SDK is, whether an \
                 emulator keeps a quick-boot snapshot and where it is shown are the user's to \
                 set, in Settings"
            )));
        }
        let given = picks_asked(asked)?;
        if given.is_empty() {
            return Err(refused(format!("nothing to change: {SAVE_HELP}")));
        }
        let android = given
            .iter()
            .any(|(pick, value)| *pick == Pick::AndroidAvd && !value.is_empty());
        let avds = if android {
            self.avds_kept()
        } else {
            Ok(vec![])
        };
        if let Some(why) = given
            .iter()
            .find_map(|(pick, value)| pick.refusal(value, &avds))
        {
            return Err(refused(why));
        }
        let settings = self.settings()?;
        let changes: Vec<(Pick, String, String)> = given
            .into_iter()
            .map(|(pick, to)| (pick, pick.of(&settings).to_string(), to))
            .filter(|(_, from, to)| from != to)
            .collect();
        if changes.is_empty() {
            return Ok("Those devices are picked already: there is nothing to change.".to_string());
        }
        self.propose(from, Change::DevicesPick(Picks { changes }))
    }

    /// Makes a change of the picks that the user agreed to, into the settings as they are now.
    pub(super) fn devices_apply(&self, picks: &Picks) -> Result<()> {
        self.set_settings(&picks.applied_to(self.settings()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IPHONE: &str = "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro";

    #[test]
    fn a_pick_is_refused_unless_it_is_written_as_what_it_names() {
        let avds: std::result::Result<Vec<String>, String> = Ok(vec!["Pixel_9".to_string()]);
        assert_eq!(Pick::IosDeviceType.refusal(IPHONE, &avds), None);
        assert_eq!(Pick::IosDeviceType.refusal("", &avds), None);
        let named = Pick::IosDeviceType.refusal("iPhone 17 Pro", &avds);
        assert!(named.is_some_and(|why| why.contains("identifier")));
        let bare = Pick::IosDeviceType.refusal(DEVICE_TYPE, &avds);
        assert!(bare.is_some());
        let runtime = "com.apple.CoreSimulator.SimRuntime.iOS-27-0";
        assert_eq!(Pick::IosRuntime.refusal(runtime, &avds), None);
        let watch = "com.apple.CoreSimulator.SimRuntime.watchOS-12-0";
        assert!(Pick::IosRuntime.refusal(watch, &avds).is_some());
        assert_eq!(Pick::AndroidAvd.refusal("Pixel_9", &avds), None);
        let other = Pick::AndroidAvd.refusal("Pixel_8", &avds);
        assert!(other.is_some_and(|why| why.contains("Pixel_9")));
        let unread = Err("no folder".to_string());
        let unread = Pick::AndroidAvd.refusal("Pixel_9", &unread);
        assert!(unread.is_some_and(|why| why.contains("no folder")));
    }

    #[test]
    fn a_change_of_picks_says_each_from_and_to_and_is_made_as_said() {
        let picks = Picks {
            changes: vec![
                (Pick::IosDeviceType, String::new(), IPHONE.to_string()),
                (Pick::IosRuntime, "x".to_string(), String::new()),
            ],
        };
        assert_eq!(picks.title(), "Change the iOS Simulator tasks get?");
        let detail = picks.detail();
        assert!(
            detail.starts_with(&format!(
                "iOS device type: none → {IPHONE}\niOS runtime: x → the newest installed\n"
            )),
            "{detail}"
        );
        let settings = picks.applied_to(Settings {
            android_avd: "Pixel_9".to_string(),
            ..Settings::default()
        });
        assert_eq!(
            (
                settings.ios_device_type.as_str(),
                settings.ios_runtime.as_str(),
                settings.android_avd.as_str()
            ),
            (IPHONE, "", "Pixel_9")
        );
        let both = Picks {
            changes: vec![
                (Pick::IosDeviceType, String::new(), IPHONE.to_string()),
                (Pick::AndroidAvd, String::new(), "Pixel_9".to_string()),
            ],
        };
        assert_eq!(both.title(), "Change the devices tasks get?");
    }
}
