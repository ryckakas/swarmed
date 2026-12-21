//! `swarmed task device`: the task's own iOS Simulator or Android emulator, in a window of its
//! own, for tools that build and run a mobile app (`devices.rs` in the core).

use anyhow::{Result, anyhow};
use clap::Args;
use swarmed_core::{Core, DevicePlatform};

use crate::say;

#[derive(Debug, Args)]
pub(crate) struct DeviceArgs {
    project: String,
    name: String,
    #[command(flatten)]
    platform: Platform,
    /// Stop it instead. It stays the task's, with what was installed on it.
    #[arg(long)]
    stop: bool,
}

/// Which of the task's devices: one of the two.
#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
struct Platform {
    /// The task's iOS Simulator.
    #[arg(long)]
    ios: bool,
    /// The task's Android emulator.
    #[arg(long)]
    android: bool,
}

impl Platform {
    /// The platform asked for: clap has seen to it that it is one of the two.
    fn asked(&self) -> DevicePlatform {
        if self.ios {
            DevicePlatform::Ios
        } else {
            DevicePlatform::Android
        }
    }
}

/// Starts the task's device, making it on first use and opening its window, or stops it. Says
/// its id when started: the simulator's UDID, or the emulator's serial.
pub(crate) async fn run(core: &Core, args: &DeviceArgs) -> Result<()> {
    let (_, task) = core.task(&args.project, &args.name)?;
    let platform = args.platform.asked();
    if args.stop {
        core.device_stop(task.id, platform).await?;
        say("stopped");
        return Ok(());
    }
    let state = core.device_open(task.id, platform).await?;
    let id = state
        .id
        .ok_or_else(|| anyhow!("the task's {platform} device started without an id"))?;
    say(&id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;

    #[derive(Debug, Parser)]
    struct Cli {
        #[command(flatten)]
        args: DeviceArgs,
    }

    /// `swarmed task device` with `words` after it, as read, or `None` if it is refused.
    fn parsed(words: &[&str]) -> Option<DeviceArgs> {
        let words = ["device"].iter().chain(words);
        Cli::try_parse_from(words).ok().map(|cli| cli.args)
    }

    #[test]
    fn a_tasks_device_is_named_by_its_platform_one_of_the_two() {
        let ios = parsed(&["demo", "one", "--ios"]).expect("reads");
        let said = (ios.project.as_str(), ios.name.as_str(), ios.stop);
        assert_eq!(said, ("demo", "one", false));
        assert_eq!(ios.platform.asked(), DevicePlatform::Ios);
        let android = parsed(&["demo", "one", "--android", "--stop"]).expect("reads");
        assert_eq!(android.platform.asked(), DevicePlatform::Android);
        assert!(android.stop);
        // Always one of the two, never both.
        assert!(parsed(&["demo", "one"]).is_none());
        assert!(parsed(&["demo", "one", "--stop"]).is_none());
        assert!(parsed(&["demo", "one", "--ios", "--android"]).is_none());
        assert!(parsed(&["demo", "--ios"]).is_none());
    }
}
