//! `swarmed agent updates`: whether the agents are kept up to date by themselves, and how each
//! stands. The Swarmed that keeps running does it, the app or `swarmed serve`; this only says so.
//!
//! Only the user turns it on or off, since it runs programs: refused in an agent's shell, as a
//! change of the sites agents may open is (`sites.rs`).

use anyhow::Result;
use swarmed_core::{
    AgentSetup, Core, Settings, UpdateMethod, UpkeepHeld, UpkeepLook, UpkeepOutcome, UpkeepWhy,
};

use crate::limits::{ago, seconds_now, span};
use crate::sites::changed_by_user_here;
use crate::{Switch, say};

/// Turns the agents' updates on or off, if `state` is given, then says how they stand.
pub(crate) fn updates(core: &Core, state: Option<Switch>) -> Result<()> {
    if let Some(state) = state {
        changed_by_user_here("whether agents are updated by themselves")?;
        let settings = Settings {
            agent_updates: state == Switch::On,
            ..core.settings()?
        };
        core.set_settings(&settings)?;
    }
    let on = core.settings()?.agent_updates;
    say(if on { "on" } else { "off" });
    let now = seconds_now();
    for setup in core.agent_setups()? {
        say(&row(&setup, on, now));
    }
    Ok(())
}

/// How one agent stands: its id, its program, and its models.
fn row(setup: &AgentSetup, on: bool, now: i64) -> String {
    let models = setup.upkeep.models.as_ref();
    let models = models.map_or_else(|| "-".to_string(), |look| looked(look, on, now));
    format!("{}\t{}\t{models}", setup.id, program(setup, on, now))
}

/// How an agent's program stands: why it is left alone, else how the last look went.
fn program(setup: &AgentSetup, on: bool, now: i64) -> String {
    let upkeep = &setup.upkeep;
    if setup.installed.is_none() && upkeep.held.is_none() {
        return "not installed".to_string();
    }
    if let Some(held) = &upkeep.held {
        return left_alone(held);
    }
    if !setup.configured {
        return "left alone until it is set up".to_string();
    }
    let by = match upkeep.method {
        Some(UpdateMethod::Homebrew) => "not looked at yet, updated by Homebrew",
        _ => "not looked at yet",
    };
    let look = upkeep.update.as_ref();
    look.map_or_else(|| by.to_string(), |look| looked(look, on, now))
}

/// Why an agent's program is left alone.
fn left_alone(held: &UpkeepHeld) -> String {
    match (held.why, &held.place) {
        (UpkeepWhy::OwnSetting, Some(place)) => {
            format!("left alone: its own updates are turned off by {place}")
        }
        (UpkeepWhy::OwnSetting, None) => "left alone: its own updates are turned off".to_string(),
        (UpkeepWhy::CustomCommand, _) => {
            "left alone: it runs on a command of your own in agents.toml".to_string()
        }
        (UpkeepWhy::UnknownInstall, _) => {
            "left alone: installed in a way Swarmed does not know how to update".to_string()
        }
    }
}

/// How a look at an agent's program or models went, `on` being whether another follows.
fn looked(look: &UpkeepLook, on: bool, now: i64) -> String {
    let when = ago(look.at, now);
    match &look.outcome {
        UpkeepOutcome::Running => format!("running, begun {when}"),
        UpkeepOutcome::Current { version } => format!("up to date at {version}, {when}"),
        UpkeepOutcome::Updated { from, to } => format!("updated from {from} to {to}, {when}"),
        UpkeepOutcome::Waiting { version } if on => {
            format!("{version} is out, and waits until no session runs on it")
        }
        UpkeepOutcome::Waiting { version } => format!("{version} is out"),
        UpkeepOutcome::Pinned { version } => format!("pinned at {version} in Homebrew"),
        UpkeepOutcome::Read => format!("models read {when}"),
        UpkeepOutcome::Failed { reason, retry_at } => {
            let again = match retry_at - now {
                left if on && left > 0 => format!(", tried again in {}", span(left)),
                _ if on => ", tried again soon".to_string(),
                _ => String::new(),
            };
            format!("failed {when}{again}: {reason}")
        }
        UpkeepOutcome::Other => format!("looked at {when}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn said(outcome: UpkeepOutcome, on: bool) -> String {
        let look = UpkeepLook {
            at: NOW - 7200,
            outcome,
        };
        looked(&look, on, NOW)
    }

    #[test]
    fn how_a_look_went_is_said_with_when_and_whether_it_is_tried_again() {
        let updated = UpkeepOutcome::Updated {
            from: "1.0".into(),
            to: "1.1".into(),
        };
        assert_eq!(said(updated, true), "updated from 1.0 to 1.1, 2h 0m ago");
        let failed = || UpkeepOutcome::Failed {
            reason: "no network".into(),
            retry_at: NOW + 7200,
        };
        assert_eq!(
            said(failed(), true),
            "failed 2h 0m ago, tried again in 2h 0m: no network"
        );
        assert_eq!(said(failed(), false), "failed 2h 0m ago: no network");
        assert_eq!(said(UpkeepOutcome::Read, true), "models read 2h 0m ago");
    }

    #[test]
    fn an_agent_left_alone_says_what_turned_its_updates_off() {
        let held = |why, place: Option<&str>| UpkeepHeld {
            why,
            place: place.map(String::from),
        };
        assert_eq!(
            left_alone(&held(UpkeepWhy::OwnSetting, Some("~/.grok/config.toml"))),
            "left alone: its own updates are turned off by ~/.grok/config.toml"
        );
        assert_eq!(
            left_alone(&held(UpkeepWhy::CustomCommand, None)),
            "left alone: it runs on a command of your own in agents.toml"
        );
    }
}
