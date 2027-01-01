//! What stays on the Mac, blanked before an answer or an event leaves for a browser elsewhere, and
//! the one setting that is another there.
//!
//! - **Claude Code's screens** (`AgentEvent::Screen`, such as `/usage`): what the user asked
//!   to look at on the Mac, never handed to an agent. While the user has `remote_shell` off, a
//!   browser is told that a screen was shown, by its command and title, and nothing of what was
//!   on it; with it on, it is given the screen whole, as it is given the terminals and the
//!   task's browser (`table.rs`). Both ways a browser hears of one go through [`passed`]:
//!   `session_events` (`table.rs`, [`Run::Screens`](crate::table::Run::Screens), through
//!   [`history_passed`]) and the event stream (`events.rs`), each told whether the setting is
//!   on.
//! - **An environment's variable values** (`Environment::env`): no agent is ever told them,
//!   only their names, and a browser choosing an environment for a task needs no more than
//!   that either. Each value is sent empty, whatever the settings.
//! - **The user's own relays** (`Settings::remote_relays`), which are there as the user wrote them:
//!   one with a password in it is left out of every use, and is still in the list. Nothing here
//!   shows them, and settings read here are never written back.
//! - **The default supervision** (`Settings::default_supervision`) is told as it counts for a paired
//!   device: Ask where the user has Bypass, which no device can choose (`from_device.rs` in the
//!   core, whose `supervision_from_device` says so). It is one value for all agents, as for Claude
//!   Code, which a session runs on unless another is chosen: Auto is told as Auto, though a device
//!   cannot choose it on every agent. A page starts sessions in the default it is told, one from
//!   before that rule too, so they start in Ask instead of being refused.

use std::collections::BTreeMap;

use swarmed_core::agent::AgentEvent;
use swarmed_core::{DEFAULT_AGENT, Environment, SessionHistory, Settings, supervision_from_device};

/// `event` as a browser elsewhere is given it: whole while Claude Code's screens are served,
/// `shell` (`remote_shell`), else with every screen in it blanked.
pub(crate) fn passed(event: AgentEvent, shell: bool) -> AgentEvent {
    if shell { event } else { blanked(event) }
}

/// A session's history as a browser elsewhere is given it: each event [`passed`], and how far
/// the read went as it was.
pub(crate) fn history_passed(history: SessionHistory, shell: bool) -> SessionHistory {
    let events = history.events.into_iter();
    SessionHistory {
        events: events.map(|event| passed(event, shell)).collect(),
        upto: history.upto,
    }
}

/// `event` with its screen blanked: it keeps its command and title, and loses its note and
/// sections, even inside a sub-agent's event.
fn blanked(event: AgentEvent) -> AgentEvent {
    match event {
        AgentEvent::Screen { command, title, .. } => AgentEvent::Screen {
            command,
            title,
            note: String::new(),
            sections: Vec::new(),
        },
        AgentEvent::Sub { parent, event } => AgentEvent::Sub {
            parent,
            event: Box::new(blanked(*event)),
        },
        other => other,
    }
}

/// `environments` with each variable's value empty and its name kept.
pub(crate) fn without_values(
    mut environments: BTreeMap<String, Environment>,
) -> BTreeMap<String, Environment> {
    let values = environments
        .values_mut()
        .flat_map(|environment| environment.env.values_mut());
    values.for_each(String::clear);
    environments
}

/// `settings` as a paired device is given them: without the relays the user names, as if they
/// named none, and with the default supervision that counts for a device.
pub(crate) fn settings_passed(settings: Settings) -> Settings {
    Settings {
        remote_relays: Vec::new(),
        default_supervision: supervision_from_device(DEFAULT_AGENT, settings.default_supervision),
        ..settings
    }
}

#[cfg(test)]
mod tests {
    use swarmed_core::agent::{ScreenRow, ScreenSection};

    use super::*;

    fn screen() -> AgentEvent {
        AgentEvent::Screen {
            command: "usage".to_owned(),
            title: "Usage".to_owned(),
            note: "Resets at noon".to_owned(),
            sections: vec![ScreenSection {
                title: "Session".to_owned(),
                rows: vec![ScreenRow {
                    label: "Used".to_owned(),
                    value: "41%".to_owned(),
                    ..ScreenRow::default()
                }],
            }],
        }
    }

    #[test]
    fn a_screen_keeps_its_name_and_loses_what_was_on_it_wherever_it_is() {
        let blank = AgentEvent::Screen {
            command: "usage".to_owned(),
            title: "Usage".to_owned(),
            note: String::new(),
            sections: Vec::new(),
        };
        assert_eq!(blanked(screen()), blank);
        let sub = |event| AgentEvent::Sub {
            parent: "tool-1".to_owned(),
            event: Box::new(event),
        };
        assert_eq!(blanked(sub(screen())), sub(blank));
        let text = AgentEvent::Text {
            text: "Resets at noon".to_owned(),
        };
        assert_eq!(blanked(text.clone()), text);
    }

    #[test]
    fn a_screen_passes_whole_only_while_shells_are_served() {
        assert_eq!(passed(screen(), true), screen());
        assert_eq!(passed(screen(), false), blanked(screen()));
        assert_ne!(passed(screen(), false), screen());
    }
}
