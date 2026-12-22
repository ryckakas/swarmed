//! What stays on the Mac, blanked before an answer or an event leaves for a browser elsewhere.
//!
//! - **Claude Code's screens** (`AgentEvent::Screen`, such as `/usage`): what the user asked
//!   to look at on the Mac, never handed to an agent. A browser is told that a screen was shown,
//!   by its command and title, and nothing of what was on it: in this step the screens stay on
//!   the Mac. Both ways a browser hears of one are blanked: `session_events` (`table.rs`) and
//!   the event stream (`events.rs`).
//! - **An environment's variable values** (`Environment::env`): no agent is ever told them,
//!   only their names, and a browser choosing an environment for a task needs no more than
//!   that either. Each value is sent empty.

use std::collections::BTreeMap;

use swarmed_core::Environment;
use swarmed_core::agent::AgentEvent;

/// `event` as a browser elsewhere is given it: a screen keeps its command and title, and
/// loses its note and sections, even inside a sub-agent's event.
pub(crate) fn blanked(event: AgentEvent) -> AgentEvent {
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
}
