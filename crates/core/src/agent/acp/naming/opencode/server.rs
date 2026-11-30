//! Use the private server behind OpenCode's standalone CLI so the prompt stays out of argv.

use std::io::Read;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

use crate::agent::naming::NamingProcess;

pub(super) async fn generate(mut command: Command, body: &Value) -> Option<Value> {
    let mut random = [0; 32];
    std::fs::File::open("/dev/urandom")
        .ok()?
        .read_exact(&mut random)
        .ok()?;
    let password = URL_SAFE_NO_PAD.encode(random);
    command
        .args(["--stdio", "--hostname", "127.0.0.1", "--port", "0"])
        .env("OPENCODE_PASSWORD", &password)
        .env_remove("OPENCODE_SERVER_PASSWORD");
    let mut server = NamingProcess::start(&mut command)?;
    let mut ready = String::new();
    BufReader::new(server.child.stdout.as_mut()?.take(4096))
        .read_line(&mut ready)
        .await
        .ok()?;
    if !ready.ends_with('\n') || server.child.try_wait().ok()?.is_some() {
        return None;
    }
    let port = local_port(&ready)?;
    let result = post(port, &password, body).await;
    // In stdio mode EOF asks OpenCode to shut down. A deadline or cancellation drops
    // both process groups even if either side is still waiting on the provider.
    drop(server.child.stdin.take());
    let _exit = tokio::time::timeout(Duration::from_millis(300), server.child.wait()).await;
    result
}

fn local_port(ready: &str) -> Option<u16> {
    let ready: Value = serde_json::from_str(ready).ok()?;
    let authority = ready["url"].as_str()?.strip_prefix("http://127.0.0.1:")?;
    let port = authority.strip_suffix('/').unwrap_or(authority);
    if !port.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    port.parse().ok().filter(|port| *port != 0)
}

async fn post(port: u16, password: &str, body: &Value) -> Option<Value> {
    let url = format!("http://127.0.0.1:{port}/api/experimental/generate/text");
    let mut command = Command::new("/usr/bin/curl");
    command.env_clear().args([
        "--disable",
        "--silent",
        "--fail",
        "--proxy",
        "",
        "--noproxy",
        "*",
        "--no-location",
        "--proto",
        "=http",
        "--header",
        "Content-Type: application/json",
        "--write-out",
        "\n%{http_code}",
        "--config",
        "-",
        "--url",
        &url,
    ]);
    let mut curl = NamingProcess::start(&mut command)?;
    // curl reads its quoted config from stdin. Quoting the serialized JSON once more
    // preserves literal quotes, backslashes and newlines without creating extra options.
    let data = serde_json::to_string(&body.to_string()).ok()?;
    let config = format!("user = \"opencode:{password}\"\ndata-binary = {data}\n");
    curl.child
        .stdin
        .take()?
        .write_all(config.as_bytes())
        .await
        .ok()?;
    let bytes = super::output(curl).await?;
    let (json, status) = std::str::from_utf8(&bytes).ok()?.rsplit_once('\n')?;
    if !(200..300).contains(&status.parse::<u16>().ok()?) {
        return None;
    }
    serde_json::from_str(json).ok()
}
