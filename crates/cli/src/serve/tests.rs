//! `swarmed serve`'s own tests: the files built in, how it stands, and serving until stopped.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use swarmed_core::agent::FakeBackend;
use swarmed_core::{Paths, TailscaleState};
use tempfile::TempDir;

use super::*;

/// How long the server is waited for: the whole suite runs at once.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

#[test]
fn each_kind_of_file_has_its_type() {
    let kinds = [
        ("index.html", "text/html; charset=utf-8"),
        ("assets/index-Bc1_x.js", "text/javascript; charset=utf-8"),
        ("assets/index.CSS", "text/css; charset=utf-8"),
        ("fonts/a.woff2", "font/woff2"),
        ("fonts/a.woff", "font/woff"),
        ("a.jpg", "image/jpeg"),
        ("a.jpeg", "image/jpeg"),
        ("a.png", "image/png"),
        ("a.svg", "image/svg+xml"),
        ("a.webp", "image/webp"),
        ("a.gif", "image/gif"),
        ("favicon.ico", "image/x-icon"),
        ("manifest.json", "application/json"),
        ("assets/index.js.map", "application/json"),
        ("a.wasm", "application/wasm"),
        ("done.mp3", "audio/mpeg"),
        ("done.wav", "audio/wav"),
        ("robots.txt", "text/plain; charset=utf-8"),
        ("a.unknown", "application/octet-stream"),
        ("LICENSE", "application/octet-stream"),
    ];
    for (path, mime) in kinds {
        assert_eq!(mime_of(path), mime, "{path}");
    }
}

#[test]
fn the_files_built_in_are_sorted_each_of_a_known_type_with_the_root_page_once_built() {
    for (path, _) in FILES {
        assert_ne!(mime_of(path), "application/octet-stream", "{path}");
    }
    let paths: Vec<&str> = FILES.iter().map(|(path, _)| *path).collect();
    assert!(paths.is_sorted(), "{paths:?}");
    // Built from the repository after `pnpm build` (CI makes an empty page), it has them.
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/dist/index.html");
    if built.is_file() {
        assert!(has_ui());
        assert!(EmbeddedUi.get(INDEX).is_some());
    }
    assert!(EmbeddedUi.get("no/such.js").is_none());
}

#[test]
fn how_it_stands_is_said_in_a_line_then_any_problem() {
    let status = RemoteStatus {
        on: true,
        port: 24_287,
        views_port: Some(24_288),
        addresses: vec![
            "http://127.0.0.1:24287".to_string(),
            "http://100.64.0.7:24287".to_string(),
        ],
        tailscale: TailscaleState::Found,
        elsewhere: false,
        problem: None,
    };
    assert_eq!(
        standing(&status),
        [
            "Serving remote access on http://127.0.0.1:24287, http://100.64.0.7:24287 \
             (views on port 24288). Pair a browser with swarmed device pair. Ctrl-C ends it."
        ]
    );
    let elsewhere = RemoteStatus {
        elsewhere: true,
        problem: Some("port 24287 is taken".to_string()),
        ..status.clone()
    };
    assert_eq!(standing(&elsewhere), [ELSEWHERE, "port 24287 is taken"]);
    let off = RemoteStatus {
        on: false,
        ..status
    };
    assert_eq!(standing(&off), [OFF]);
}

/// The UI's files, as the test has them.
struct Files;

impl Assets for Files {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        (path == INDEX).then(|| (b"<!doctype html>".to_vec(), mime_of(path).to_string()))
    }
}

/// A port free on loopback whose next is free too, for the UI and the views.
fn two_free_ports() -> u16 {
    let side_by_side = |_| {
        let first = TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = first.local_addr().expect("bound").port();
        let next = port.checked_add(1)?;
        TcpListener::bind(("127.0.0.1", next)).ok().map(|_| port)
    };
    (0..100)
        .find_map(side_by_side)
        .expect("two free ports side by side")
}

/// What `GET /` at `port` answers once it is the page, asking again until then.
async fn served_page(port: u16) -> String {
    let until = Instant::now() + WAIT_LIMIT;
    loop {
        let answer = tokio::task::spawn_blocking(move || root_page(port))
            .await
            .expect("asks");
        let page = answer.filter(|answer| answer.starts_with("HTTP/1.1 200"));
        if let Some(page) = page {
            return page;
        }
        assert!(Instant::now() < until, "not served");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// What `GET /` at `port` answers, whole, if anything listens there.
fn root_page(port: u16) -> Option<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    let asked = format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(asked.as_bytes()).ok()?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).ok()?;
    Some(answer)
}

#[tokio::test(flavor = "multi_thread")]
async fn serve_turns_remote_access_on_keeps_house_and_serves_the_ui_until_stopped() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().canonicalize().expect("temp dir resolves");
    let paths = Paths {
        data_dir: root.join("data"),
        worktrees_root: root.join("worktrees"),
        claude_config: root.join("claude.json"),
        codex_config: root.join("codex.toml"),
        opencode_config_dir: root.join("opencode"),
        grok_config: root.join("grok/config.toml"),
        cursor_mcp: root.join("cursor/mcp.json"),
        chrome_caches: None,
    };
    let core = Core::with_backend(paths, Arc::new(FakeBackend::default())).expect("opens");
    let core = Arc::new(core);
    let port = two_free_ports();
    let settings = Settings {
        remote_port: port,
        ..core.settings().expect("reads")
    };
    core.set_settings(&settings).expect("saves");
    assert!(!settings.remote_access, "off at first");

    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let told = Mutex::new(Vec::<String>::new());
    let tell = |line: &str| told.lock().expect("told").push(line.to_string());
    let serving = serve_until(
        Arc::clone(&core),
        Arc::new(Files),
        async {
            stopped.await.ok();
        },
        tell,
    );
    let checking = async {
        let answer = served_page(port).await;
        let policy = "content-security-policy: default-src 'self'";
        assert!(answer.to_lowercase().contains(policy), "{answer}");
        assert!(core.settings().expect("reads").remote_access);
        assert!(core.house_here());
        stop.send(()).expect("stops");
    };
    let (served, ()) = tokio::join!(serving, checking);
    served.expect("ends well");
    let told = told.lock().expect("told").clone();
    assert_eq!(
        told.first().map(String::as_str),
        Some(SWITCHED_ON),
        "{told:?}"
    );
}
