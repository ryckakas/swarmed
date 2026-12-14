//! `swarmed inbox`: what waits for you and what runs, across every repository and the chats,
//! as the menu bar's icon lists it (`Core::inbox`).
//!
//! The core decides the order and the words, so the two say the same. Here each session's id
//! goes first, as `session list` puts it, and every session is said: the menu stops at a few
//! in each section.

use anyhow::Result;
use swarmed_core::{Core, Inbox, InboxLine};

use crate::limits::seconds_now;
use crate::say;

/// What is said while nothing is listed.
const NOTHING: &str = "Nothing waits for you and nothing runs.";

/// Prints what waits for the user and what runs now.
pub(crate) fn run(core: &Core) -> Result<()> {
    for line in printed(&core.inbox()?, seconds_now()) {
        say(&line);
    }
    Ok(())
}

/// What `inbox` says at `now`, in seconds since 1970, one line each: each section's heading,
/// then its sessions, each with its id first.
fn printed(inbox: &Inbox, now: i64) -> Vec<String> {
    let lines = inbox.lines(now, None);
    if lines.is_empty() {
        return vec![NOTHING.to_string()];
    }
    lines
        .iter()
        .map(|line| match line {
            InboxLine::Session { id, said } => format!("{id}\t{said}"),
            other => other.said(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use swarmed_core::{BackgroundCount, InboxItem, InboxKind};

    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn item(session_id: i64, kind: InboxKind, title: &str) -> InboxItem {
        InboxItem {
            session_id,
            kind,
            title: title.to_string(),
            project: "demo".to_string(),
            task: "login".to_string(),
            since: NOW - 2 * 3600,
            background: BackgroundCount {
                agents: 2,
                commands: 0,
            },
        }
    }

    #[test]
    fn every_session_is_said_under_its_heading_with_its_id_first() {
        let inbox = Inbox {
            waits: vec![
                item(3, InboxKind::NeedsYou, "Allow the migration"),
                item(9, InboxKind::Unread, "Review the diff"),
            ],
            runs: vec![
                item(4, InboxKind::Works, "Write the tests"),
                item(5, InboxKind::InBackground, "Look around"),
            ],
            count: 2,
            wakes_at: None,
        };
        assert_eq!(
            printed(&inbox, NOW),
            [
                "Needs you",
                "3\tAllow the migration, demo / login · 2h",
                "Unread",
                "9\tReview the diff, demo / login · 2h",
                "Runs",
                "4\tWrite the tests, demo / login · runs",
                "5\tLook around, demo / login · 2 sub-agents in the background",
            ]
        );
    }

    #[test]
    fn nothing_listed_is_said_so() {
        assert_eq!(printed(&Inbox::default(), NOW), [NOTHING]);
    }
}
