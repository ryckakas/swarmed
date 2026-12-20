//! How full a Claude Code session's context window is: asked of Claude Code at a few moments,
//! and counted from each of its requests in between.
//!
//! - **Asked** with `get_context_usage` ([`request`]): as a run's first turn starts, so the
//!   window's size and what fills it before any message (system prompt, tools, memory, skills)
//!   are known within seconds of the first message rather than once that turn ends; after every
//!   turn; and after a compaction, which an automatic one in the middle of a turn changes long
//!   before the turn ends (`questions_after` in `claude.rs`). Claude Code says `init` with every
//!   turn, so the start's question is put once a run, at the first. The answer
//!   ([`AgentEvent::ContextUsage`], stored) has the window's size, the breakdown and where
//!   Claude Code compacts.
//! - **Counted in between** ([`now`]), as Claude Code's own status line counts it: each request
//!   of the session's own agent says, as its answer starts (`message_start`), what it was sent,
//!   and `input_tokens`, `cache_creation_input_tokens` and `cache_read_input_tokens` together
//!   are the whole context it went out with. A turn of many tool calls makes a request for
//!   each, so the figure moves as the turn goes on. [`AgentEvent::ContextNow`] says it, only
//!   shown (`shown_only` in `sessions.rs`): the next answer to [`request`] stands for it, and
//!   front ends take the window's size and the breakdown from the last one. A sub-agent's
//!   requests (`parent_tool_use_id`) fill a context of its own and are left out.
//!
//! The figure counted is what the last request was sent, never what it wrote: its answer is in
//! the context the next request is sent, which says it. Claude Code's own `get_context_usage`
//! adds an estimate of what came after its last request, so the count can read a little lower
//! than the answer before it.

use serde_json::{Value, json};

use super::{kind_of, str_of};
use crate::agent::{AgentEvent, ContextCategory};

/// The id of the request that asks how full the context window is.
pub(super) const REQUEST_ID: &str = "swarmed-context";

/// The question how full the context window is.
pub(super) fn request() -> Value {
    json!({
        "type": "control_request",
        "request_id": REQUEST_ID,
        "request": { "subtype": "get_context_usage" },
    })
}

/// The answer to [`request`], if `message` is one.
pub(super) fn answer(message: &Value) -> Option<AgentEvent> {
    let response = message.get("response")?;
    if kind_of(response, "request_id") != Some(REQUEST_ID) {
        return None;
    }
    let usage = response.get("response")?;
    let categories = usage.get("categories").and_then(Value::as_array);
    let category = |c: &Value| ContextCategory {
        name: str_of(c, "name"),
        tokens: c.get("tokens").and_then(Value::as_u64).unwrap_or(0),
        kind: str_of(c, "kind"),
    };
    // Near what it compacts, said only while it compacts by itself at all.
    let auto_compact = usage.get("isAutoCompactEnabled").and_then(Value::as_bool);
    let compact_at = usage
        .get("autoCompactThreshold")
        .and_then(Value::as_u64)
        .filter(|_| auto_compact == Some(true));
    Some(AgentEvent::ContextUsage {
        used: usage.get("totalTokens").and_then(Value::as_u64)?,
        max: usage.get("maxTokens").and_then(Value::as_u64)?,
        categories: categories.map_or_else(Vec::new, |c| c.iter().map(category).collect()),
        compact_at,
        auto_compact,
    })
}

/// How full the context is as a request of the session's own agent goes out, if `message`
/// starts the answer to one: all it was sent, cached or not. Nothing for a sub-agent's
/// request, nor for one that says no usage.
pub(super) fn now(message: &Value) -> Option<AgentEvent> {
    let own = message.get("parent_tool_use_id").is_none_or(Value::is_null);
    let event = message.get("event").filter(|_| own)?;
    if kind_of(event, "type") != Some("message_start") {
        return None;
    }
    let usage = event.pointer("/message/usage")?;
    let sent = [
        "input_tokens",
        "cache_creation_input_tokens",
        "cache_read_input_tokens",
    ];
    let used: u64 = sent
        .iter()
        .filter_map(|field| usage.get(*field).and_then(Value::as_u64))
        .sum();
    (used > 0).then_some(AgentEvent::ContextNow { used })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started(usage: &Value, parent: &Value) -> Value {
        json!({
            "type": "stream_event",
            "parent_tool_use_id": parent,
            "event": { "type": "message_start", "message": { "usage": usage } },
        })
    }

    #[test]
    fn a_request_of_the_agents_own_says_all_it_was_sent_cached_or_not() {
        let usage = json!({
            "input_tokens": 12, "cache_creation_input_tokens": 3_400,
            "cache_read_input_tokens": 41_000, "output_tokens": 1,
        });
        let used = 12 + 3_400 + 41_000;
        assert_eq!(
            now(&started(&usage, &Value::Null)),
            Some(AgentEvent::ContextNow { used })
        );
        // Without the field at all, as Claude Code says it for the session's own agent.
        let mut bare = started(&usage, &Value::Null);
        bare.as_object_mut()
            .expect("an object")
            .remove("parent_tool_use_id");
        assert_eq!(now(&bare), Some(AgentEvent::ContextNow { used }));
        // A sub-agent's request fills a context of its own.
        assert_eq!(now(&started(&usage, &json!("toolu_1"))), None);
    }

    #[test]
    fn only_the_start_of_an_answer_with_usage_is_a_count() {
        let delta = json!({
            "type": "stream_event", "parent_tool_use_id": null,
            "event": { "type": "message_delta", "usage": { "output_tokens": 80 } },
        });
        assert_eq!(now(&delta), None);
        assert_eq!(now(&started(&json!({}), &Value::Null)), None);
        let no_usage = json!({
            "type": "stream_event",
            "event": { "type": "message_start", "message": {} },
        });
        assert_eq!(now(&no_usage), None);
        assert_eq!(now(&json!({ "type": "assistant" })), None);
    }
}
