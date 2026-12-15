//! The real [`TrackerCalls`]: a tool of a tracker's official MCP server, called over
//! streamable HTTP with Swarmed's token for it.
//!
//! - **One connection per call**: the token is read and renewed if need be (`tokens.rs`), a
//!   client connects with it as its bearer, calls the one tool and closes. Nothing is kept
//!   open between calls, so nothing runs while no one asks.
//! - **What a tool answers** is taken as JSON: its structured content when it gives one, else
//!   its text, read as JSON where it is, as a JSON string where it is not. A tool that says it
//!   failed is a failure in its own words: the `message` of the JSON object it fails with, as
//!   Atlassian's do, else its text.
//! - **Signed out** when there is no token, the server will not renew it, or the server
//!   answers that it needs a sign-in (401) all the same.
//! - **Within [`CALL_TIMEOUT`]**, connection and call together.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::{
    AuthRequiredError, StreamableHttpClientTransportConfig,
};
use serde_json::Value;

use super::tokens::{Discovered, KeychainCredentials, access_token};
use super::{TrackerAnswer, TrackerCalls, TrackerFailed};
use crate::issues::Tracker;
use crate::secrets::SecretStore;

/// How long a call may take, connecting included: the network is asked, and a list waits.
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Linear's server, with read tools alone.
pub(super) const LINEAR_URL: &str = "https://mcp.linear.app/mcp/readonly";

/// Atlassian's server.
pub(super) const ATLASSIAN_URL: &str = "https://mcp.atlassian.com/v2/mcp";

/// `tracker`'s server.
pub(super) const fn server_url(tracker: Tracker) -> &'static str {
    match tracker {
        Tracker::Linear => LINEAR_URL,
        Tracker::Jira => ATLASSIAN_URL,
    }
}

/// The trackers' servers, called with the tokens kept in `secrets`.
#[derive(Debug)]
pub(super) struct McpCalls {
    secrets: Option<Arc<dyn SecretStore>>,
    locks: PathBuf,
    discovered: Discovered,
}

impl McpCalls {
    /// Calls with the tokens in `secrets`, none without a keychain, their refreshes locked
    /// under `locks`.
    pub(super) fn new(secrets: Option<Arc<dyn SecretStore>>, locks: PathBuf) -> Self {
        Self {
            secrets,
            locks,
            discovered: Discovered::default(),
        }
    }

    async fn called(
        &self,
        tracker: Tracker,
        tool: &'static str,
        arguments: Value,
    ) -> Result<Value, TrackerFailed> {
        let Value::Object(arguments) = arguments else {
            return Err(TrackerFailed::Failed(format!("`{tool}` takes an object")));
        };
        let Some(secrets) = &self.secrets else {
            return Err(TrackerFailed::SignedOut);
        };
        let url = server_url(tracker);
        let credentials = KeychainCredentials::new(tracker, Arc::clone(secrets), &self.locks);
        let token = access_token(tracker, url, credentials, &self.discovered).await?;
        let config = StreamableHttpClientTransportConfig::with_uri(url).auth_header(token);
        let transport = StreamableHttpClientTransport::from_config(config);
        let client = ().serve(transport).await.map_err(|error| unreached(tracker, &error))?;
        let asked = CallToolRequestParams::new(tool).with_arguments(arguments);
        let result = client.call_tool(asked).await;
        // Closed whatever came back: nothing stays open between calls.
        client.cancel().await.ok();
        let result = result.map_err(|error| {
            TrackerFailed::Failed(format!("{}'s `{tool}` failed: {error}", tracker.said()))
        })?;
        answer_of(tracker, tool, result)
    }
}

impl McpCalls {
    /// [`McpCalls::called`] within [`CALL_TIMEOUT`].
    async fn within_time(
        &self,
        tracker: Tracker,
        tool: &'static str,
        arguments: Value,
    ) -> Result<Value, TrackerFailed> {
        let called = self.called(tracker, tool, arguments);
        match tokio::time::timeout(CALL_TIMEOUT, called).await {
            Ok(answer) => answer,
            Err(_) => Err(TrackerFailed::Failed(format!(
                "{} took too long to answer",
                tracker.said()
            ))),
        }
    }
}

impl TrackerCalls for McpCalls {
    fn call(&self, tracker: Tracker, tool: &'static str, arguments: Value) -> TrackerAnswer<'_> {
        Box::pin(self.within_time(tracker, tool, arguments))
    }
}

/// Why connecting to `tracker`'s server failed: signed out when it says a sign-in is needed.
fn unreached(tracker: Tracker, error: &(dyn std::error::Error + 'static)) -> TrackerFailed {
    if needs_sign_in(error) {
        TrackerFailed::SignedOut
    } else {
        TrackerFailed::Failed(format!("{} could not be reached: {error}", tracker.said()))
    }
}

/// Whether `error`, or what caused it, is the server saying a sign-in is needed.
fn needs_sign_in(error: &(dyn std::error::Error + 'static)) -> bool {
    let mut cause = Some(error);
    while let Some(error) = cause {
        if error.is::<AuthRequiredError>() {
            return true;
        }
        cause = error.source();
    }
    false
}

/// What a tool answered, as JSON, or the failure it says it is.
fn answer_of(tracker: Tracker, tool: &str, result: CallToolResult) -> Result<Value, TrackerFailed> {
    let text: String = result
        .content
        .iter()
        .filter_map(|content| content.as_text().map(|text| text.text.as_str()))
        .collect::<Vec<_>>()
        .join("\n");
    if result.is_error == Some(true) {
        return Err(TrackerFailed::Failed(format!(
            "{}'s `{tool}` failed: {}",
            tracker.said(),
            failure_said(text.trim())
        )));
    }
    if let Some(structured) = result.structured_content {
        return Ok(structured);
    }
    Ok(serde_json::from_str(&text).unwrap_or(Value::String(text)))
}

/// Why a tool says it failed, from its `text`: the `message` of the JSON object Atlassian's
/// tools fail with, else the text as it is.
fn failure_said(text: &str) -> String {
    if text.is_empty() {
        return "it gave no reason".to_string();
    }
    let json = serde_json::from_str::<Value>(text).ok();
    let message = json.as_ref().and_then(|json| json.get("message")?.as_str());
    message
        .map(str::trim)
        .filter(|message| !message.is_empty())
        .unwrap_or(text)
        .to_string()
}

#[cfg(test)]
mod tests {
    use rmcp::model::ContentBlock as Content;
    use serde_json::json;

    use super::*;

    #[test]
    fn a_tools_answer_is_its_structured_content_else_its_text_as_json() {
        let text = CallToolResult::success(vec![Content::text(r#"{"issues": []}"#)]);
        assert_eq!(
            answer_of(Tracker::Linear, "list_issues", text),
            Ok(json!({"issues": []}))
        );
        let words = CallToolResult::success(vec![Content::text("No issues found")]);
        assert_eq!(
            answer_of(Tracker::Linear, "list_issues", words),
            Ok(json!("No issues found"))
        );
        let mut structured = CallToolResult::success(vec![Content::text("ignored")]);
        structured.structured_content = Some(json!({"id": 1}));
        assert_eq!(
            answer_of(Tracker::Jira, "getJiraIssue", structured),
            Ok(json!({"id": 1}))
        );
        let failed = CallToolResult::error(vec![Content::text("Issue does not exist")]);
        assert_eq!(
            answer_of(Tracker::Jira, "getJiraIssue", failed),
            Err(TrackerFailed::Failed(
                "Jira's `getJiraIssue` failed: Issue does not exist".to_string()
            ))
        );
        // Atlassian fails with an object: its message is what is said.
        let refused = CallToolResult::error(vec![Content::text(
            r#"{"error":true,"message":"JQL validation failed: The value 'X' does not exist for the field 'project'.","field":"project","statusCode":400}"#,
        )]);
        assert_eq!(
            answer_of(Tracker::Jira, "searchJiraIssuesUsingJql", refused),
            Err(TrackerFailed::Failed(
                "Jira's `searchJiraIssuesUsingJql` failed: JQL validation failed: The value 'X' \
                 does not exist for the field 'project'."
                    .to_string()
            ))
        );
        assert_eq!(failure_said(""), "it gave no reason");
        assert_eq!(failure_said(r#"{"message": " "}"#), r#"{"message": " "}"#);
    }

    #[test]
    fn each_tracker_has_its_read_only_server() {
        assert_eq!(
            server_url(Tracker::Linear),
            "https://mcp.linear.app/mcp/readonly"
        );
        assert_eq!(
            server_url(Tracker::Jira),
            "https://mcp.atlassian.com/v2/mcp"
        );
        let plain = std::io::Error::other("refused");
        assert!(!needs_sign_in(&plain));
    }

    #[tokio::test]
    async fn without_a_keychain_every_call_is_signed_out() {
        let calls = McpCalls::new(None, PathBuf::from("/nowhere"));
        let answer = calls.call(Tracker::Linear, "list_issues", json!({})).await;
        assert_eq!(answer, Err(TrackerFailed::SignedOut));
    }
}
