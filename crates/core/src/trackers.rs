//! Swarmed's own sign-ins to issue trackers, Linear and Atlassian's Jira, and the calls their
//! official MCP servers answer.
//!
//! - **The official servers, read only**: Linear at `https://mcp.linear.app/mcp/readonly`, which
//!   exposes read tools alone, with only the `read` scope; Atlassian at
//!   `https://mcp.atlassian.com/v2/mcp` with only its read and search scopes. What a tracker's
//!   issues say is read through them (`issues/linear.rs`, `issues/jira.rs`); nothing is
//!   written.
//! - **Swarmed signs in itself** (`sign_in.rs`), with OAuth 2.1: the server's metadata is
//!   discovered, a client registered for this sign-in (dynamic registration) with a loopback
//!   address to come back to (`http://127.0.0.1:<port>/callback`), and the browser opened at
//!   the server's consent page, with PKCE. No app is registered by hand, nothing installed.
//!   This is the one place Swarmed holds a token: GitHub stays the user's own `gh`. Not the
//!   claude.ai connectors, whose sign-in is claude.ai's.
//! - **Tokens are in the keychain** (`tokens.rs`), never in Swarmed's files, never logged,
//!   returned to a front end or handed to an agent; `Debug` prints no value. Who is signed in,
//!   by name, is a table (`tracker_sign_ins`), so that listing the sign-ins never reads the
//!   keychain. Without the macOS keychain, signing in says so and nothing is kept.
//! - **One seam, [`TrackerCalls`]**: a tool's name and arguments in, its answer as JSON out, or
//!   why not ([`TrackerFailed`]). The real one (`mcp.rs`) asks the server over streamable HTTP
//!   with the stored token, refreshed when it runs out; tests set one that answers recorded,
//!   made-up JSON ([`Core::set_tracker_calls`]). No test reaches the network.
//! - **Signed out is an answer, not an error**: no token, or one the server refused to
//!   refresh, makes the issue list say so and name the tracker to sign in to
//!   (`IssueList::sign_in`), and the sign-in's row goes.

mod callback;
mod mcp;
mod sign_in;
mod tokens;

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::Error;
use crate::issues::Tracker;
use crate::secrets::SecretStore;
use crate::store::Store;
use crate::{Core, Result};

/// Who is signed in to a tracker, as Swarmed is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackerSignIn {
    /// The tracker.
    pub tracker: Tracker,
    /// The signed-in user's name, as the tracker gave it, empty when it could not be read;
    /// `None` while Swarmed is not signed in.
    pub who: Option<String>,
}

/// A sign-in begun: what to open in the browser, and what to finish it by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInStart {
    /// What [`Core::tracker_sign_in_finish`] is given.
    pub id: String,
    /// The tracker's consent page, to open in the user's browser.
    pub url: String,
}

/// One of the Atlassian sites the user's sign-in reaches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JiraSite {
    /// Its cloud id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its address (`https://acme.atlassian.net`).
    pub url: String,
}

/// Why a tracker gave no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackerFailed {
    /// Swarmed is not signed in to it: never, signed out, or its sign-in ran out and could not
    /// be renewed.
    SignedOut,
    /// It could not be reached, or refused, in words.
    Failed(String),
}

/// What a [`TrackerCalls`] answers: the tool's answer as JSON, or why there is none.
pub type TrackerAnswer<'a> =
    Pin<Box<dyn Future<Output = std::result::Result<Value, TrackerFailed>> + Send + 'a>>;

/// The one way a tracker is asked anything: a tool of its MCP server, by name, with its
/// arguments.
pub trait TrackerCalls: fmt::Debug + Send + Sync {
    /// Calls tool `tool` of `tracker`'s server with `arguments`, a JSON object.
    fn call(&self, tracker: Tracker, tool: &'static str, arguments: Value) -> TrackerAnswer<'_>;
}

/// The trackers as one Swarmed holds them: how they are called, where their tokens are kept,
/// and the sign-ins waiting for the browser.
pub(crate) struct Trackers {
    calls: Arc<dyn TrackerCalls>,
    secrets: Option<Arc<dyn SecretStore>>,
    locks: PathBuf,
    pending: Mutex<HashMap<String, sign_in::Pending>>,
}

impl fmt::Debug for Trackers {
    /// Never prints a token.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Trackers")
            .field("calls", &self.calls)
            .field("keychain", &self.secrets.is_some())
            .finish_non_exhaustive()
    }
}

impl Trackers {
    /// Trackers reached through their servers, their tokens kept in `secrets`, if there is a
    /// keychain, and the locks of their refreshes under `data_dir`.
    pub(crate) fn new(secrets: Option<Arc<dyn SecretStore>>, data_dir: &Path) -> Self {
        let locks = data_dir.join("run").join("trackers");
        let calls = mcp::McpCalls::new(secrets.clone(), locks.clone());
        Self {
            calls: Arc::new(calls),
            secrets,
            locks,
            pending: Mutex::default(),
        }
    }
}

/// The name a tracker's sign-in is kept under in the keychain.
fn keychain_name(tracker: Tracker) -> String {
    format!("tracker.{}", tracker.name())
}

fn refused(why: impl Into<String>) -> Error {
    Error::Tracker(why.into())
}

impl Store {
    /// Who is signed in to each tracker, as last named.
    fn tracker_sign_ins(&self) -> Result<HashMap<Tracker, String>> {
        let mut statement = self
            .conn
            .prepare("SELECT tracker, who FROM tracker_sign_ins")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        })?;
        let rows: Vec<(String, Option<String>)> = rows.collect::<rusqlite::Result<_>>()?;
        let known = |(tracker, who): (String, Option<String>)| {
            Some((Tracker::parse(&tracker)?, who.unwrap_or_default()))
        };
        Ok(rows.into_iter().filter_map(known).collect())
    }

    /// Keeps that `who` is signed in to `tracker`.
    fn tracker_signed_in(&self, tracker: Tracker, who: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO tracker_sign_ins (tracker, who) VALUES (?1, ?2)
             ON CONFLICT (tracker) DO UPDATE SET who = excluded.who",
            params![tracker.name(), who],
        )?;
        Ok(())
    }

    /// Keeps that nobody is signed in to `tracker`.
    fn tracker_signed_out(&self, tracker: Tracker) -> Result<()> {
        self.conn.execute(
            "DELETE FROM tracker_sign_ins WHERE tracker = ?1",
            params![tracker.name()],
        )?;
        Ok(())
    }
}

impl Core {
    /// Asks `tracker`'s server through `calls` instead, which tests use to answer without the
    /// network.
    #[doc(hidden)]
    pub fn set_tracker_calls(&mut self, calls: Arc<dyn TrackerCalls>) {
        self.trackers.calls = calls;
    }

    /// Keeps the trackers' sign-ins in `secrets`, or nowhere, as without a keychain; the
    /// trackers are then asked through their servers again. For tests.
    #[doc(hidden)]
    pub fn set_tracker_secrets(&mut self, secrets: Option<Arc<dyn SecretStore>>) {
        self.trackers = Trackers::new(secrets, &self.paths.data_dir);
    }

    /// Who is signed in to each tracker, Linear first, from what Swarmed keeps of them: the
    /// keychain is not read.
    pub fn tracker_sign_ins(&self) -> Result<Vec<TrackerSignIn>> {
        let signed_in = self.store().tracker_sign_ins()?;
        let sign_in = |tracker: Tracker| TrackerSignIn {
            tracker,
            who: signed_in.get(&tracker).cloned(),
        };
        Ok([Tracker::Linear, Tracker::Jira].map(sign_in).into())
    }

    /// Signs Swarmed out of `tracker`: its tokens leave the keychain, and its sign-in its
    /// table. Not an error when it was not signed in.
    pub fn tracker_sign_out(&self, tracker: Tracker) -> Result<()> {
        if let Some(secrets) = &self.trackers.secrets {
            secrets.delete(&keychain_name(tracker))?;
        }
        self.store().tracker_signed_out(tracker)
    }

    /// The Atlassian sites Swarmed's sign-in reaches, for a repository's Jira source to name
    /// one. Refused with the reason when Swarmed is not signed in to Jira, or the server cannot
    /// be asked.
    pub async fn jira_sites(&self) -> Result<Vec<JiraSite>> {
        let answer = self
            .tracker_call(
                Tracker::Jira,
                "getAccessibleAtlassianResources",
                Value::Null,
            )
            .await
            .map_err(|failed| refused(failed_words(Tracker::Jira, failed)))?;
        sites_of(&answer).ok_or_else(|| {
            refused("Atlassian's getAccessibleAtlassianResources answered in a shape Swarmed cannot read")
        })
    }

    /// Calls tool `tool` of `tracker`'s server with `arguments` (an object, or nothing). An
    /// answer that Swarmed is signed out also takes the sign-in out of its table, so that
    /// the settings say so.
    pub(crate) async fn tracker_call(
        &self,
        tracker: Tracker,
        tool: &'static str,
        arguments: Value,
    ) -> std::result::Result<Value, TrackerFailed> {
        let arguments = if arguments.is_null() {
            Value::Object(serde_json::Map::new())
        } else {
            arguments
        };
        let answer = self.trackers.calls.call(tracker, tool, arguments).await;
        if answer == Err(TrackerFailed::SignedOut) {
            // Only what the settings show; the next sign-in writes it again.
            self.store().tracker_signed_out(tracker).ok();
        }
        answer
    }
}

/// Why a call of `tracker` gave nothing, in words.
pub(crate) fn failed_words(tracker: Tracker, failed: TrackerFailed) -> String {
    match failed {
        TrackerFailed::SignedOut => format!("Swarmed is not signed in to {}", tracker.said()),
        TrackerFailed::Failed(why) => why,
    }
}

/// The sites in what `getAccessibleAtlassianResources` answered: an array of them, or one
/// under `resources` or `sites`, each under `data` where Atlassian wraps it; `None` for another
/// shape. A site's id is its `id` or `cloudId`; a site without a name is named by its address.
fn sites_of(answer: &Value) -> Option<Vec<JiraSite>> {
    let answer = answer
        .get("data")
        .filter(|data| data.is_object())
        .unwrap_or(answer);
    let list = answer
        .as_array()
        .or_else(|| answer.get("resources").and_then(Value::as_array))
        .or_else(|| answer.get("sites").and_then(Value::as_array))?;
    let text = |site: &Value, keys: &[&str]| {
        keys.iter()
            .find_map(|key| site.get(key)?.as_str())
            .unwrap_or_default()
            .to_string()
    };
    let site = |site: &Value| {
        let url = text(site, &["url"]);
        (!url.is_empty()).then(|| JiraSite {
            id: text(site, &["id", "cloudId"]),
            name: text(site, &["name"]),
            url,
        })
    };
    Some(list.iter().filter_map(site).collect())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn sites_are_read_from_atlassians_answer() {
        let answer = json!([
            {"id": "c1", "name": "Example", "url": "https://example.atlassian.net",
             "scopes": ["read:jira-work"], "avatarUrl": "https://x/a.png"},
            {"id": "c2", "name": "Without an address"}
        ]);
        let sites = sites_of(&answer).expect("reads");
        assert_eq!(
            sites,
            [JiraSite {
                id: "c1".to_string(),
                name: "Example".to_string(),
                url: "https://example.atlassian.net".to_string(),
            }]
        );
        let wrapped = json!({"resources": answer});
        assert_eq!(sites_of(&wrapped).expect("reads").len(), 1);
        assert_eq!(sites_of(&json!("no sites")), None);
        // As Atlassian's server answers now: under `data`, by `cloudId`, without a name.
        let now = json!({"data": {"resources": [
            {"cloudId": "c3", "url": "https://other.atlassian.net",
             "products": [{"id": "jira", "access": "read-write"}]}
        ]}});
        assert_eq!(
            sites_of(&now).expect("reads"),
            [JiraSite {
                id: "c3".to_string(),
                name: String::new(),
                url: "https://other.atlassian.net".to_string(),
            }]
        );
    }

    #[test]
    fn the_contracts_shapes_are_sent_in_snake_case() {
        let sign_in = TrackerSignIn {
            tracker: Tracker::Linear,
            who: None,
        };
        assert_eq!(
            serde_json::to_value(&sign_in).expect("writes"),
            json!({"tracker": "linear", "who": null})
        );
        let start = SignInStart {
            id: "s1".to_string(),
            url: "https://example.com/authorize".to_string(),
        };
        assert_eq!(
            serde_json::to_value(&start).expect("writes"),
            json!({"id": "s1", "url": "https://example.com/authorize"})
        );
        assert_eq!(keychain_name(Tracker::Jira), "tracker.jira");
        assert_eq!(
            failed_words(Tracker::Linear, TrackerFailed::SignedOut),
            "Swarmed is not signed in to Linear"
        );
    }
}
