//! The claude.ai artifacts a session works with, for the window to open them from the
//! session's header (#614).
//!
//! Claude Code's `Artifact` tool reads, publishes, opens and pins a claude.ai artifact by its
//! link (`ARTIFACTS` in `claude.rs` says how a session is told of it). [`Calls`] remembers
//! each call of it, from the answer that makes it until its result, and reports a result that
//! is not an error as an [`AgentEvent::Artifact`] after it: the artifact's link and, where
//! Claude Code says it, its title. Both are read from the structured result Claude Code sends
//! beside the result, as `tool_use_result` on the message that holds it:
//!
//! - **a publish** says `url` and `title` at its top, the link without a share key;
//! - **a read** says them in `read`, or in `files_read` for a read of its files, the link as
//!   the call gave it; one refused (HTTP 403) says no title;
//! - **a list of an artifact's files** says `url` in `file_list`.
//!
//! A result that names none, such as that of `open` or `pin`, takes the link the call gave as
//! its `url`. Not remembered: a `delete`, whose link opens nothing any more. Not reported: a
//! list of the user's gallery, whose artifacts the session only listed and whose result names
//! them in an array, which is not looked into. A link is taken only as claude.ai gives one
//! ([`LINKS`]), so that nothing else is offered to open. A sub-agent's call is reported as its
//! own, under [`AgentEvent::Sub`]. Recorded like any event, the same link is offered again
//! when the conversation is read back.
//!
//! The structured results' shapes were read from Claude Code's own records of its calls; that
//! it sends them headless, on `stream-json`, was tried with Claude Code 2.1.333.

use std::collections::VecDeque;

use serde_json::Value;

use super::{content_blocks, kind_of, of_sub_agent};
use crate::agent::AgentEvent;

/// The tool, as Claude Code names it.
const TOOL: &str = "Artifact";

/// How many calls are remembered until their result: a turn has a few waiting at most.
const CALLS_KEPT: usize = 256;

/// How the links claude.ai gives an artifact start, before its id.
const LINKS: [&str; 2] = [
    "https://claude.ai/artifact/",
    "https://claude.ai/code/artifact/",
];

/// The parts of a structured result that name the one artifact a read worked on.
const NAMED_IN: [&str; 3] = ["read", "files_read", "file_list"];

/// A call of the `Artifact` tool, until its result.
#[derive(Debug)]
struct Call {
    /// The id its result names.
    id: String,
    /// The link it gave as its `url`, if it gave one.
    url: Option<String>,
}

/// The calls of the `Artifact` tool that have no result yet.
#[derive(Debug, Default)]
pub(super) struct Calls {
    /// Oldest first.
    waiting: VecDeque<Call>,
}

impl Calls {
    /// Takes in what Claude Code said in `message`: remembers the calls of the tool it makes,
    /// and adds an [`AgentEvent::Artifact`] to `events` for each result of one it holds that
    /// names an artifact.
    pub(super) fn read(&mut self, message: &Value, events: &mut Vec<AgentEvent>) {
        match kind_of(message, "type") {
            Some("assistant") => self.called(message),
            Some("user") => events.extend(self.answered(message)),
            _ => {}
        }
    }

    fn called(&mut self, message: &Value) {
        for call in content_blocks(message).filter_map(call_of) {
            self.remember(call);
        }
    }

    fn remember(&mut self, call: Call) {
        if self.waiting.len() == CALLS_KEPT {
            self.waiting.pop_front();
        }
        self.waiting.push_back(call);
    }

    fn answered(&mut self, message: &Value) -> Vec<AgentEvent> {
        let results: Vec<&Value> = content_blocks(message)
            .filter(|block| kind_of(block, "type") == Some("tool_result"))
            .collect();
        // The structured result is the message's, not a block's: read only where the message
        // holds one result, as Claude Code sends each.
        let said = message
            .get("tool_use_result")
            .filter(|_| results.len() == 1);
        results
            .into_iter()
            .filter_map(|result| self.artifact_of(result, said))
            .map(|event| of_sub_agent(message, event))
            .collect()
    }

    /// The artifact that `result` says a call of the tool worked on, by the structured result
    /// `said` or else by the link the call gave; `None` for the result of any other call, a
    /// failure, or one that names none.
    fn artifact_of(&mut self, result: &Value, said: Option<&Value>) -> Option<AgentEvent> {
        let call = self.take(kind_of(result, "tool_use_id")?)?;
        if result.get("is_error").and_then(Value::as_bool) == Some(true) {
            return None;
        }
        let given = || call.url.map(|url| (url, None));
        let (url, title) = said.and_then(named_in).or_else(given)?;
        Some(AgentEvent::Artifact { url, title })
    }

    /// Forgets the call `id`, giving it back; `None` if it is no call of the tool.
    fn take(&mut self, id: &str) -> Option<Call> {
        let at = self.waiting.iter().position(|call| call.id == id)?;
        self.waiting.remove(at)
    }
}

/// A call of the tool in an answer's `block`; `None` for anything else, and for a `delete`.
fn call_of(block: &Value) -> Option<Call> {
    if kind_of(block, "type") != Some("tool_use") || kind_of(block, "name") != Some(TOOL) {
        return None;
    }
    let input = block.get("input").unwrap_or(&Value::Null);
    if kind_of(input, "action") == Some("delete") {
        return None;
    }
    Some(Call {
        id: kind_of(block, "id")?.to_string(),
        url: kind_of(input, "url").and_then(link),
    })
}

/// The artifact a structured result names, with its title if it says one.
fn named_in(said: &Value) -> Option<(String, Option<String>)> {
    let parts = NAMED_IN.iter().filter_map(|key| said.get(key));
    std::iter::once(said).chain(parts).find_map(|part| {
        let url = link(kind_of(part, "url")?)?;
        let title = kind_of(part, "title").map(str::trim);
        Some((
            url,
            title.filter(|title| !title.is_empty()).map(String::from),
        ))
    })
}

/// `url` if it is a link claude.ai gives an artifact: one of [`LINKS`], an id, and nothing
/// but a query or a fragment after it.
fn link(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = LINKS.iter().find_map(|start| url.strip_prefix(start))?;
    let id = rest.split(['?', '#']).next().unwrap_or_default();
    let id_char = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let fine = !id.is_empty() && id.chars().all(id_char) && !url.contains(char::is_whitespace);
    fine.then(|| url.to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    // Made up, in the shapes claude.ai gives.
    const PAGE: &str = "https://claude.ai/artifact/SamplePricingTable";
    const SHARED: &str = "https://claude.ai/artifact/SamplePricingTable?sk=made-up";

    /// An answer that calls the tool with `input`, by a sub-agent's call `parent` or none.
    fn call(id: &str, input: &Value, parent: Option<&str>) -> Value {
        json!({
            "type": "assistant",
            "parent_tool_use_id": parent,
            "message": { "content": [
                { "type": "tool_use", "id": id, "name": TOOL, "input": input },
            ]},
        })
    }

    /// The result of call `id`, with the structured result `said`, as Claude Code 2.1.333
    /// sends it headless, cut down.
    fn result(id: &str, said: &Value, is_error: bool, parent: Option<&str>) -> Value {
        json!({
            "type": "user",
            "parent_tool_use_id": parent,
            "message": { "role": "user", "content": [{
                "type": "tool_result", "tool_use_id": id, "content": "words", "is_error": is_error,
            }]},
            "tool_use_result": said,
            "tool_result_meta": [{ "id": id }],
        })
    }

    /// What `calls` reports for `messages`, read in turn.
    fn reported(calls: &mut Calls, messages: &[Value]) -> Vec<AgentEvent> {
        let mut events = Vec::new();
        for message in messages {
            calls.read(message, &mut events);
        }
        events
    }

    fn artifact(url: &str, title: Option<&str>) -> AgentEvent {
        AgentEvent::Artifact {
            url: url.to_string(),
            title: title.map(String::from),
        }
    }

    #[test]
    fn a_new_page_is_named_by_its_publish_with_its_title() {
        // Its link is only in the result: the call names a file.
        let published = json!({
            "url": PAGE, "path": "/tmp/pricing.html", "artifact_id": "0000-made-up",
            "title": "Pricing table", "owned": true, "version": "1-made-up",
        });
        let events = reported(
            &mut Calls::default(),
            &[
                call("t1", &json!({ "file_path": "/tmp/pricing.html" }), None),
                result("t1", &published, false, None),
            ],
        );
        assert_eq!(events, [artifact(PAGE, Some("Pricing table"))]);
    }

    #[test]
    fn a_read_names_the_link_it_was_given_with_the_title_read() {
        let read = json!({
            "read": { "code": 200, "url": SHARED, "title": "Pricing table" },
            "artifactRead": { "slug": "0000-made-up" }, "owned": true,
        });
        let files = json!({ "files_read": { "url": PAGE, "title": "  Pricing table  " } });
        let listed = json!({ "file_list": { "url": PAGE, "files": [] } });
        let events = reported(
            &mut Calls::default(),
            &[
                call("t1", &json!({ "action": "read", "url": SHARED }), None),
                result("t1", &read, false, None),
                call(
                    "t2",
                    &json!({ "action": "read", "url": PAGE, "paths": ["a.js"] }),
                    None,
                ),
                result("t2", &files, false, None),
                call(
                    "t3",
                    &json!({ "action": "list", "scope": "files", "url": PAGE }),
                    None,
                ),
                result("t3", &listed, false, None),
            ],
        );
        assert_eq!(
            events,
            [
                artifact(SHARED, Some("Pricing table")),
                artifact(PAGE, Some("Pricing table")),
                artifact(PAGE, None),
            ]
        );
    }

    #[test]
    fn a_result_that_names_none_takes_the_link_the_call_gave() {
        // A read claude.ai refused still has a link, where access is asked for.
        let refused = json!({ "read": { "code": 403, "url": "", "result": "" } });
        let events = reported(
            &mut Calls::default(),
            &[
                call("t1", &json!({ "action": "open", "url": PAGE }), None),
                result("t1", &json!("Opened."), false, None),
                call("t2", &json!({ "action": "read", "url": SHARED }), None),
                result("t2", &refused, false, None),
            ],
        );
        assert_eq!(events, [artifact(PAGE, None), artifact(SHARED, None)]);
    }

    #[test]
    fn nothing_is_named_by_a_failure_a_delete_a_gallery_or_another_tool() {
        let gallery = json!({ "artifacts": [{ "title": "Pricing", "url": PAGE }], "total": 17 });
        let fetched = json!({ "code": 200, "url": PAGE, "title": "Pricing" });
        let other = json!({
            "type": "assistant",
            "message": { "content": [
                { "type": "tool_use", "id": "t5", "name": "WebFetch", "input": { "url": PAGE } },
            ]},
        });
        let events = reported(
            &mut Calls::default(),
            &[
                call("t1", &json!({ "action": "read", "url": PAGE }), None),
                result("t1", &json!("Error: denied"), true, None),
                call("t2", &json!({ "action": "delete", "url": PAGE }), None),
                result("t2", &json!({ "url": PAGE }), false, None),
                call("t3", &json!({ "action": "list", "limit": 1 }), None),
                result("t3", &gallery, false, None),
                call(
                    "t4",
                    &json!({ "action": "quickstart", "intent": "other" }),
                    None,
                ),
                result("t4", &json!({ "quickstart": "…" }), false, None),
                other,
                result("t5", &fetched, false, None),
            ],
        );
        assert_eq!(events, []);
    }

    #[test]
    fn only_a_link_claude_ai_gives_an_artifact_is_named() {
        for wrong in [
            "",
            "javascript:alert(1)",
            "http://claude.ai/artifact/abc",
            "https://claude.ai/artifact/",
            "https://claude.ai/artifact/abc/def",
            "https://claude.ai/chat/abc",
            "https://claude.ai.example.com/artifact/abc",
            "https://claude.ai/artifact/abc?sk=a b",
        ] {
            let events = reported(
                &mut Calls::default(),
                &[
                    call("t1", &json!({ "action": "open", "url": wrong }), None),
                    result("t1", &json!({ "url": wrong, "title": "Page" }), false, None),
                ],
            );
            assert_eq!(events, [], "{wrong}");
        }
        let code = "https://claude.ai/code/artifact/00000000-0000-4000-8000-000000000000";
        assert_eq!(link(&format!(" {code} ")).as_deref(), Some(code));
        assert_eq!(link(&format!("{PAGE}#top")), Some(format!("{PAGE}#top")));
    }

    #[test]
    fn a_sub_agents_artifact_is_its_own_and_one_title_is_not_another_results() {
        let mut calls = Calls::default();
        let published = json!({ "url": PAGE, "title": "Plan" });
        let events = reported(
            &mut calls,
            &[
                call(
                    "t1",
                    &json!({ "file_path": "/tmp/plan.html" }),
                    Some("agent-1"),
                ),
                result("t1", &published, false, Some("agent-1")),
            ],
        );
        assert_eq!(
            events,
            [AgentEvent::Sub {
                parent: "agent-1".to_string(),
                event: Box::new(artifact(PAGE, Some("Plan"))),
            }]
        );
        // Two results in one message: the structured result could be either's, so each takes
        // the link its call gave.
        let two = json!({
            "type": "user",
            "message": { "content": [
                { "type": "tool_result", "tool_use_id": "t2", "content": "" },
                { "type": "tool_result", "tool_use_id": "t3", "content": "" },
            ]},
            "tool_use_result": { "url": SHARED, "title": "Wrong" },
        });
        let events = reported(
            &mut calls,
            &[
                call("t2", &json!({ "action": "open", "url": PAGE }), None),
                call("t3", &json!({ "file_path": "/tmp/new.html" }), None),
                two,
            ],
        );
        assert_eq!(events, [artifact(PAGE, None)]);
    }

    #[test]
    fn calls_are_forgotten_once_answered_and_past_the_last_kept() {
        let mut calls = Calls::default();
        let open = |id: &str| call(id, &json!({ "action": "open", "url": PAGE }), None);
        let answered = |id: &str| result(id, &json!("Opened."), false, None);
        assert_eq!(
            reported(&mut calls, &[open("t1"), answered("t1"), answered("t1")]).len(),
            1
        );
        let many: Vec<Value> = (0..=CALLS_KEPT).map(|n| open(&format!("c{n}"))).collect();
        reported(&mut calls, &many);
        assert_eq!(calls.waiting.len(), CALLS_KEPT);
        assert_eq!(reported(&mut calls, &[answered("c0")]), []);
        assert_eq!(reported(&mut calls, &[answered("c1")]).len(), 1);
    }
}
