//! What the user can pick a task's devices from, as the settings offer it.

use std::path::PathBuf;

use serde::Serialize;

use super::ios;
use crate::Core;
use crate::error::Result;

/// The devices the user can pick, per platform, or why a platform offers none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceChoices {
    /// What an iOS Simulator can be made of; `None` where `simctl` is not there.
    pub ios: Option<IosChoices>,
    /// The Android virtual devices a task's own can be copied from; `None` where the SDK or its
    /// emulator is not there.
    pub android: Option<AndroidChoices>,
    /// Why there is nothing to pick for iOS, in words.
    pub ios_missing: Option<String>,
    /// Why there is nothing to pick for Android, in words.
    pub android_missing: Option<String>,
}

/// What an iOS Simulator can be made of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IosChoices {
    /// The iPhones and iPads, as `simctl` lists them.
    pub device_types: Vec<DeviceChoice>,
    /// The iOS runtimes installed whole, newest first.
    pub runtimes: Vec<DeviceChoice>,
}

/// The Android virtual devices the user has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AndroidChoices {
    /// Their names, as the emulator lists them (`emulator -list-avds`).
    pub avds: Vec<String>,
    /// The SDK whose emulator runs them.
    pub sdk: PathBuf,
}

/// A device type or a runtime of the iOS Simulator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceChoice {
    /// What the settings keep, such as `com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro`.
    pub id: String,
    /// What the user reads, such as `iPhone 17 Pro`.
    pub name: String,
}

impl Core {
    /// What the user can pick each platform's device from, asked of `simctl` and the Android
    /// emulator; for each platform where that cannot be asked, why not.
    pub async fn device_choices(&self) -> Result<DeviceChoices> {
        let (ios, android) = tokio::join!(self.ios_choices(), self.android_choices());
        let (ios, ios_missing) = split(ios);
        let android = android.map(|(avds, sdk)| AndroidChoices { avds, sdk });
        let (android, android_missing) = split(android);
        Ok(DeviceChoices {
            ios,
            android,
            ios_missing,
            android_missing,
        })
    }

    async fn ios_choices(&self) -> std::result::Result<IosChoices, String> {
        let simctl =
            ios::Simctl::find(&self.tool_dirs).ok_or_else(|| ios::missing().to_string())?;
        simctl.choices().await
    }
}

fn split<T>(found: std::result::Result<T, String>) -> (Option<T>, Option<String>) {
    match found {
        Ok(found) => (Some(found), None),
        Err(why) => (None, Some(why)),
    }
}
