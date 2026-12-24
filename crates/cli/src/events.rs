//! `swarmed events`: what happens in every session, as it happens, whoever does it.

use std::time::Duration;

use anyhow::Result;
use serde_json::Value;
use swarmed_core::agent::AgentEvent;
use swarmed_core::{Core, SessionEvent};
use tokio::sync::broadcast::error::RecvError;

use crate::say;
use crate::session::described_in;

/// How often what other Swarmed processes wrote is looked for, as the app does.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// Prints every session's events until Ctrl-C: those of agents this command runs, which are
/// none, and those another Swarmed on the same data writes, noticed every second.
pub(crate) async fn run(core: &Core) -> Result<()> {
    let mut bus = core.subscribe();
    let mut looks = tokio::time::interval(LOOK_EVERY);
    loop {
        tokio::select! {
            published = bus.recv() => match published {
                Ok(published) => heard(core, &published),
                Err(RecvError::Lagged(missed)) => say(&format!("({missed} events missed)")),
                Err(RecvError::Closed) => return Ok(()),
            },
            // One that failed is made again at the next look.
            _ = looks.tick() => core.notice_others().ok().unwrap_or_default(),
            _ = tokio::signal::ctrl_c() => return Ok(()),
        }
    }
}

/// Prints the line of an event heard, if it has one.
fn heard(core: &Core, published: &SessionEvent) {
    let said = |event: &AgentEvent| described_in(core, published.session_id, event);
    if let Some(line) = line_of(published, said) {
        say(&line);
    }
}

/// The line an event is printed as: its session, or `-` for one that belongs to none, then
/// what happened, and the session's status if the event changed it. Nothing for the pieces of
/// a reply, whose whole follows, nor for the tokens a turn has used so far, a sub-agent's
/// too, whose totals the turn's end says, nor for how full the context is as each request
/// goes out, which the report after the turn says. What happened is said by `said`, as
/// `session::described_in` says it, else by the event's kind.
fn line_of(
    published: &SessionEvent,
    said: impl Fn(&AgentEvent) -> Option<String>,
) -> Option<String> {
    let said = match &published.event {
        AgentEvent::TextDelta { .. }
        | AgentEvent::TurnTokens { .. }
        | AgentEvent::ContextNow { .. } => return None,
        AgentEvent::Sub { event, .. } if matches!(**event, AgentEvent::TurnTokens { .. }) => {
            return None;
        }
        AgentEvent::Renamed { title } => format!("renamed: {title}"),
        AgentEvent::Marked { colour, label } => match colour {
            Some(colour) => format!("marked {}: {label}", colour.as_str()),
            None => "mark taken off".to_string(),
        },
        event => said(event).unwrap_or_else(|| kind_of(event)),
    };
    let session = match published.session_id {
        0 => "-".to_string(),
        id => id.to_string(),
    };
    let status = published
        .status
        .map_or_else(String::new, |status| format!(" [{}]", status.as_str()));
    Some(format!("{session}\t{said}{status}"))
}

/// What kind of event `event` is, by the name it is stored under, such as `tree_changed`.
fn kind_of(event: &AgentEvent) -> String {
    let value = serde_json::to_value(event).unwrap_or_default();
    let kind = value.get("type").and_then(Value::as_str);
    kind.unwrap_or("event").replace('_', " ")
}

#[cfg(test)]
mod tests {
    use swarmed_core::SessionStatus;
    use swarmed_core::agent::{TokenPhase, Tokens};

    use super::*;
    use crate::session::describe;

    fn published(session_id: i64, event: AgentEvent) -> SessionEvent {
        SessionEvent {
            session_id,
            event_id: None,
            status: None,
            unread: None,
            background: None,
            active_at: None,
            status_since: None,
            event,
            elsewhere: true,
        }
    }

    #[test]
    fn an_event_is_a_line_with_its_session_and_status() {
        let renamed = AgentEvent::Renamed {
            title: "Fix the login".to_string(),
        };
        assert_eq!(
            line_of(&published(4, renamed), describe).as_deref(),
            Some("4\trenamed: Fix the login")
        );
        let mut closed = published(4, AgentEvent::Closed);
        closed.status = Some(SessionStatus::Idle);
        assert_eq!(
            line_of(&closed, describe).as_deref(),
            Some("4\tclosed [idle]")
        );
        let tree = published(0, AgentEvent::TreeChanged);
        assert_eq!(line_of(&tree, describe).as_deref(), Some("-\ttree changed"));
        let piece = AgentEvent::TextDelta {
            text: "a".to_string(),
        };
        assert_eq!(line_of(&published(4, piece), describe), None);
        let so_far = AgentEvent::TurnTokens {
            tokens: Tokens {
                input: 1_200,
                output: 80,
            },
            phase: TokenPhase::Response,
        };
        assert_eq!(line_of(&published(4, so_far.clone()), describe), None);
        let sub = AgentEvent::Sub {
            parent: "toolu_agent".to_string(),
            event: Box::new(so_far),
        };
        assert_eq!(line_of(&published(4, sub), describe), None);
        let context = AgentEvent::ContextNow { used: 53_203 };
        assert_eq!(line_of(&published(4, context), describe), None);
    }
}
