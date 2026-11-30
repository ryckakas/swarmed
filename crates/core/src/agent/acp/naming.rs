//! ACP has no title request and no way to disable an agent's internal tools or history.
//! Identify the configured adapter without opening a session or giving it the source text.
//! Codex ACP exposes its native CLI via `CODEX_PATH`. OpenCode exposes stateless text generation.

mod codex;
mod opencode;

use std::collections::VecDeque;
use std::ffi::OsString;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines, Take};
use tokio::process::{ChildStdin, ChildStdout, Command};

use super::AcpBackend;
use crate::agent::naming::NamingProcess;
use crate::secrets::SecretEnv;

pub(super) async fn title(
    backend: &AcpBackend,
    env: &SecretEnv,
    model: Option<&str>,
    prompt: &str,
    source: Option<&std::path::Path>,
) -> Option<String> {
    let mut acp = Client::start(&mut backend.command(env))?;
    let initialized = acp
        .call(
            "initialize",
            json!({"protocolVersion": 1, "clientCapabilities": {}}),
        )
        .await?;
    drop(acp);
    if initialized["protocolVersion"] != 1 {
        return None;
    }
    match initialized["agentInfo"]["name"].as_str()? {
        "@agentclientprotocol/codex-acp" => {
            codex::title(backend.command(env), model, prompt, source).await
        }
        "OpenCode" => opencode::title(backend, env, model, prompt, source).await,
        _ => None,
    }
}

fn env(command: &Command, name: &str) -> Option<OsString> {
    command
        .as_std()
        .get_envs()
        .find(|(key, _)| key == &name)
        .map_or_else(
            || std::env::var_os(name),
            |(_, value)| value.map(OsString::from),
        )
}

struct Client {
    process: NamingProcess,
    stdin: ChildStdin,
    lines: Lines<BufReader<Take<ChildStdout>>>,
    id: u32,
    early: VecDeque<Value>,
}

impl Client {
    fn start(command: &mut Command) -> Option<Self> {
        let mut process = NamingProcess::start(command)?;
        Some(Self {
            stdin: process.child.stdin.take()?,
            lines: BufReader::new(process.child.stdout.take()?.take(2 * 1024 * 1024)).lines(),
            process,
            id: 0,
            early: VecDeque::new(),
        })
    }

    async fn write(&mut self, message: Value) -> Option<()> {
        let mut bytes = serde_json::to_vec(&message).ok()?;
        bytes.push(b'\n');
        self.stdin.write_all(&bytes).await.ok()
    }

    async fn call(&mut self, method: &str, params: Value) -> Option<Value> {
        self.id += 1;
        self.write(json!({"jsonrpc":"2.0","id":self.id,"method":method,"params":params}))
            .await?;
        let mut message = self.read().await?;
        while message.get("id").is_none() {
            self.notification(message, method)?;
            message = self.read().await?;
        }
        // A server request can reuse the id of a request of ours.
        if message["id"] != self.id
            || message.get("method").is_some()
            || message.get("error").is_some()
        {
            return None;
        }
        Some(message.get_mut("result")?.take())
    }

    fn notification(&mut self, message: Value, method: &str) -> Option<()> {
        // Notifications may precede the reply acknowledging the start of the turn.
        if method == "turn/start" {
            self.early.push_back(message);
            return Some(());
        }
        matches!(
            message["method"].as_str()?,
            "thread/started"
                | "thread/status/changed"
                | "account/updated"
                | "configWarning"
                | "skills/changed"
                | "mcpServer/startupStatus/updated"
                | "remoteControl/status/changed"
                | "deprecationNotice"
                | "warning"
        )
        .then_some(())
    }

    async fn read(&mut self) -> Option<Value> {
        let line = self.lines.next_line().await.ok()??;
        serde_json::from_str(&line).ok()
    }
}
