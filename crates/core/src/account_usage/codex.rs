//! Codex's `ChatGPT` quota windows, fetched only when the user asks.
//!
//! Codex gives the plan's quota through its native app server, not through ACP, which its
//! sessions keep for their conversations: whether an ACP adapter passes the account's methods
//! on is not established. `codex app-server` speaks JSON-RPC, one message a line, over its
//! standard input and output. The connection is sent `initialize`, then `initialized`, then
//! asked `account/rateLimits/read`, and reaped. The request names no thread and no turn, so
//! none is started and no model is asked.
//!
//! The answer holds `rateLimitsByLimitId`, each separately metered limit under its id, and
//! `rateLimits`, the older view of the main one alone. The map wins when it lists anything,
//! so that separate limits stay separate windows. A limit has two slots, `primary` and
//! `secondary`, each with `usedPercent`, `windowDurationMins` and `resetsAt` (seconds since
//! 1970), and either may be absent: an absent window is unknown, never zero. Nothing says
//! that `secondary` is the weekly one, and weekly limits depend on the plan, so a window is
//! named by its duration, weekly at 10080 minutes, never by its slot. What remains is 100
//! less `usedPercent`.
//!
//! `codex app-server` owns authentication: the Codex CLI keeps its own sign-in and renews
//! it, and Swarmed handles no credential of it. The quota is the `ChatGPT` sign-in's; an API
//! key is billed by use and has none. Only normalized quota figures leave this module: no
//! account details, credentials, raw responses or stderr are stored or logged, and of an
//! error only its numeric code is read.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

use crate::secrets::SecretEnv;

use super::readers::{Fetch, Standalone};
use super::{AccountUsage, UsageWindow, seconds_now};

/// Codex's reader: all of it but what every standalone reader shares (`readers.rs`).
#[derive(Debug)]
pub(super) struct Codex;

impl Standalone for Codex {
    fn id(&self) -> &'static str {
        AGENT
    }

    fn fetch(&self, env: SecretEnv) -> Fetch {
        Box::pin(async move { read(Path::new(PROGRAM), &env).await })
    }
}

/// The id Codex is set up under (`agent_setup.rs`).
const AGENT: &str = "codex";

/// The Codex CLI, found on the `PATH` of the user's shell.
const PROGRAM: &str = "codex";

/// Codex's own id for the plan's main limit, whose windows go by their duration alone.
const MAIN_LIMIT: &str = "codex";

const TIMEOUT: Duration = Duration::from_secs(20);
const NO_QUOTA: &str =
    "Codex gave no subscription usage figures. Sign in to a ChatGPT plan with `codex login`";
const TOO_OLD: &str =
    "This Codex CLI is too old to give subscription usage figures. Update the Codex CLI";

pub(super) async fn read(program: &Path, env: &SecretEnv) -> Result<AccountUsage, String> {
    read_with_timeout(program, env, TIMEOUT).await
}

async fn read_with_timeout(
    program: &Path,
    env: &SecretEnv,
    timeout: Duration,
) -> Result<AccountUsage, String> {
    tokio::time::timeout(timeout, fetch(program, env))
        .await
        .map_err(|_| "Codex did not answer the usage request in time".to_string())?
}

async fn fetch(program: &Path, env: &SecretEnv) -> Result<AccountUsage, String> {
    // A neutral directory keeps the user's repository configuration out of an account read.
    let mut child = Command::new(program)
        .arg("app-server")
        .current_dir(std::env::temp_dir())
        .env("PATH", crate::shellenv::path())
        .envs(env.0.iter().cloned())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| {
            "Could not start Codex. Install the Codex CLI and sign in with `codex login`"
                .to_string()
        })?;
    let result = exchange(&mut child).await;
    // Explicitly reap it on success and protocol errors; kill_on_drop also covers timeouts.
    child.kill().await.ok();
    child.wait().await.ok();
    result
}

async fn exchange(child: &mut tokio::process::Child) -> Result<AccountUsage, String> {
    let (mut input, output) = child
        .stdin
        .take()
        .zip(child.stdout.take())
        .ok_or("Codex's usage connection has no pipes")?;
    let mut lines = BufReader::new(output).lines();
    let initialize = json!({"id": 1, "method": "initialize", "params": {
        "clientInfo": {"name": "swarmed", "version": env!("CARGO_PKG_VERSION")}
    }});
    input
        .write_all(format!("{initialize}\n").as_bytes())
        .await
        .map_err(connection_error)?;
    response(&mut lines, 1).await?;
    let request =
        b"{\"method\":\"initialized\"}\n{\"id\":2,\"method\":\"account/rateLimits/read\"}\n";
    input.write_all(request).await.map_err(connection_error)?;
    let result = response(&mut lines, 2).await?;
    parse(result, seconds_now())
}

fn connection_error(_: std::io::Error) -> String {
    "Codex stopped before answering the usage request".to_string()
}

async fn response(
    lines: &mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    id: u64,
) -> Result<Value, String> {
    while let Some(line) = lines.next_line().await.map_err(connection_error)? {
        let message: Value = serde_json::from_str(&line)
            .map_err(|_| "Codex returned an unreadable usage response".to_string())?;
        if message.get("id").and_then(Value::as_u64) == Some(id) {
            return message
                .get("result")
                .cloned()
                .ok_or_else(|| refusal(&message));
        }
    }
    Err("Codex stopped before answering the usage request".to_string())
}

/// JSON-RPC's code for a method the server does not have.
const METHOD_NOT_FOUND: i64 = -32601;

/// Why Codex gave an error and no result, by the error's numeric code alone. Its message and
/// data can hold account data, as unrelated notifications can: nothing of them is read, kept
/// or passed on. A Codex from before the usage request does not know the method, and signing
/// in again would not help; any other refusal is taken for no `ChatGPT` plan signed in.
fn refusal(message: &Value) -> String {
    let code = message.pointer("/error/code").and_then(Value::as_i64);
    if code == Some(METHOD_NOT_FOUND) {
        return TOO_OLD.to_string();
    }
    NO_QUOTA.to_string()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Limits {
    rate_limits: Option<Bucket>,
    rate_limits_by_limit_id: Option<BTreeMap<String, Bucket>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Bucket {
    limit_id: Option<String>,
    limit_name: Option<String>,
    primary: Option<Window>,
    secondary: Option<Window>,
    rate_limit_reached_type: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Window {
    used_percent: f64,
    #[serde(rename = "windowDurationMins")]
    duration_mins: Option<i64>,
    resets_at: Option<i64>,
}

fn parse(result: Value, at: i64) -> Result<AccountUsage, String> {
    let limits: Limits = serde_json::from_value(result)
        .map_err(|_| "Codex returned unreadable quota windows".to_string())?;
    let buckets = match limits
        .rate_limits_by_limit_id
        .filter(|buckets| !buckets.is_empty())
    {
        Some(buckets) => buckets,
        None => limits
            .rate_limits
            .map(|bucket| {
                (
                    bucket
                        .limit_id
                        .clone()
                        .unwrap_or_else(|| MAIN_LIMIT.to_string()),
                    bucket,
                )
            })
            .into_iter()
            .collect(),
    };
    let windows = buckets
        .into_iter()
        .flat_map(|(id, bucket)| windows(&id, bucket, at))
        .collect::<Vec<_>>();
    if windows.is_empty() {
        return Err(NO_QUOTA.to_string());
    }
    Ok(AccountUsage {
        windows,
        ..AccountUsage::default()
    })
}

fn windows(id: &str, bucket: Bucket, at: i64) -> Vec<UsageWindow> {
    let label = bucket
        .limit_name
        .as_deref()
        .filter(|name| !name.is_empty())
        .unwrap_or(id);
    let reached = bucket.rate_limit_reached_type.is_some();
    [("primary", bucket.primary), ("secondary", bucket.secondary)]
        .into_iter()
        .filter_map(|(slot, window)| {
            let window = window
                .filter(|window| window.used_percent.is_finite() && window.used_percent >= 0.0)?;
            let duration = duration_name(window.duration_mins, slot);
            let name = if id == MAIN_LIMIT {
                duration
            } else {
                format!("{duration} {label}")
            };
            Some(UsageWindow {
                kind: format!("{id}/{slot}"),
                name,
                used: window.used_percent / 100.0,
                resets_at: window.resets_at.filter(|at| *at >= 0),
                status: if reached && window.used_percent >= 100.0 {
                    "rejected"
                } else {
                    "allowed"
                }
                .to_string(),
                heard_at: at,
                asked: true,
            })
        })
        .collect()
}

fn duration_name(minutes: Option<i64>, slot: &str) -> String {
    match minutes {
        Some(10_080) => "weekly".to_string(),
        Some(minutes) if minutes > 0 && minutes % 1440 == 0 => format!("{}-day", minutes / 1440),
        Some(minutes) if minutes > 0 && minutes % 60 == 0 => format!("{}-hour", minutes / 60),
        Some(minutes) if minutes > 0 => format!("{minutes}-minute"),
        _ => format!("{slot} window"),
    }
}

#[cfg(test)]
mod tests;
