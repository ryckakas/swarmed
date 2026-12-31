//! `swarmed serve`'s own tests: the files built in, how it stands, and serving until stopped.

use std::io::{Read, Write};
use std::iter::StepBy;
use std::net::{TcpListener, TcpStream};
use std::ops::Range;
use std::path::Path;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use swarmed_core::phone_words::way_in;
use swarmed_core::{PhoneConnection, TailscaleState};
use tempfile::TempDir;

use super::*;
use crate::testing::core_on;

/// How long the server is waited for: the whole suite runs at once.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

// Words this shares with Settings, written out: a change of one there that would change what is
// printed here has to be made here too.

const CLOSED: &str = "The phone app is on. Its way in is closed until a phone is paired or a \
                      pairing code waits.";

const OPENING: &str = "The way in for the phone app is being opened: it connects to a relay.";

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
    // Built from the repository after `pnpm build`, it has them; the empty page a build
    // without the UI makes, as CI's lint does, is none.
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/dist/index.html");
    let page = built.metadata().map_or(0, |page| page.len());
    assert_eq!(has_ui(), page > 0, "{page} bytes");
    if page > 0 {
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
    let serving = "Serving remote access on http://127.0.0.1:24287, http://100.64.0.7:24287 \
                   (views on port 24288). Pair a browser with swarmed device pair. Ctrl-C ends \
                   it.";
    // Serving, it says whether terminals and the tasks' browsers are served too, and how to
    // change that.
    assert_eq!(
        standing(&status, RemoteServing::Listening, false),
        [serving, SHELL_KEPT]
    );
    assert_eq!(
        standing(&status, RemoteServing::Listening, true),
        [serving, SHELL_SERVED]
    );
    assert!(SHELL_KEPT.contains("remote_shell = true in settings.toml"));
    assert!(SHELL_SERVED.contains("remote_shell = false in settings.toml"));
    let taken = RemoteStatus {
        problem: Some("port 24287 is taken".to_string()),
        ..status.clone()
    };
    // Served by no one here, nothing is said of terminals.
    for shell in [false, true] {
        assert_eq!(
            standing(&taken, RemoteServing::CouldNot, shell),
            [NOT_SERVED, "port 24287 is taken"]
        );
    }
    let listening_with_a_problem = standing(&taken, RemoteServing::Listening, true);
    assert_eq!(
        listening_with_a_problem[1..],
        [SHELL_SERVED, "port 24287 is taken"]
    );
    // Until the server has tried, nothing is said: neither serving nor not.
    assert_eq!(
        standing(&status, RemoteServing::Idle, true),
        Vec::<String>::new()
    );
    let elsewhere = RemoteStatus {
        elsewhere: true,
        ..taken
    };
    assert_eq!(
        standing(&elsewhere, RemoteServing::Idle, true),
        [ELSEWHERE, "port 24287 is taken"]
    );
    let off = RemoteStatus {
        on: false,
        ..status
    };
    assert_eq!(standing(&off, RemoteServing::Idle, true), [OFF]);
}

/// The UI's files, as the test has them.
struct Files;

impl Assets for Files {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        (path == INDEX).then(|| (b"<!doctype html>".to_vec(), mime_of(path).to_string()))
    }
}

/// The ports the tests here hand out themselves: below those a system hands out, so that nothing
/// else is given one of them before it is listened on, and below those that the tests of
/// `swarmed-serve` hand out in the same way.
const PORTS: Range<u16> = 10_000..20_000;

/// How many of them one run of the tests has to itself.
const BLOCK: u16 = 100;

/// The ports of this run, by twos, and the first of its block. That one is held until the run ends:
/// by it runs side by side see whose they are.
type Block = (TcpListener, StepBy<Range<u16>>);

/// The first block that no other run has, looked for from one that is seldom another's.
fn block() -> Block {
    let blocks = PORTS.step_by(BLOCK.into());
    let from = usize::try_from(std::process::id()).expect("a number") % blocks.len();
    let mut in_turn = blocks.clone().skip(from).chain(blocks.take(from));
    let ours = in_turn.find_map(|first| {
        let held = TcpListener::bind(("127.0.0.1", first)).ok()?;
        Some((held, (first + 2..first + BLOCK).step_by(2)))
    });
    ours.expect("a block no other run has")
}

/// A port free on loopback whose next is free too, for the UI and the views. No other test is given
/// either, in this run or in another.
fn two_free_ports() -> u16 {
    static OURS: LazyLock<Mutex<Block>> = LazyLock::new(|| Mutex::new(block()));
    let free = |port: u16| TcpListener::bind(("127.0.0.1", port)).is_ok();
    let mut ours = OURS.lock().expect("not poisoned");
    let mut side_by_side = ours.1.by_ref().filter(|port| free(*port) && free(port + 1));
    side_by_side.next().expect("two free ports side by side")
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

/// A core on data of its own, as `main` opens one for `serve`, that listens on loopback alone
/// at a free port: nothing asks Tailscale or listens on the machine's tailnet.
fn serving_core(root: &Path) -> (Arc<Core>, u16) {
    let mut core = core_on(root);
    core.set_stays();
    let core = Arc::new(core);
    let port = two_free_ports();
    let settings = Settings {
        remote_port: port,
        // It would update the agents of whoever runs the tests, were one to take long enough.
        agent_updates: false,
        ..core.settings().expect("reads")
    };
    core.set_settings(&settings).expect("saves");
    assert!(!settings.remote_access, "off at first");
    (core, port)
}

/// Done when `first` is, or never once it was taken.
async fn once(first: Option<tokio::sync::oneshot::Receiver<()>>) {
    match first {
        Some(first) => drop(first.await),
        None => std::future::pending().await,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn serve_turns_remote_access_on_keeps_house_and_serves_the_ui_until_stopped() {
    let dir = TempDir::new().expect("temp dir");
    let (core, port) = serving_core(&dir.path().canonicalize().expect("temp dir resolves"));
    // The first ending is the test's; a second never comes.
    let stopped = Mutex::new(None);
    let (stop, first) = tokio::sync::oneshot::channel::<()>();
    *stopped.lock().expect("held") = Some(first);
    let ending = || once(stopped.lock().expect("held").take());
    let told = Mutex::new(Vec::<String>::new());
    let tell = |line: &str| told.lock().expect("told").push(line.to_string());
    let serving = serve_until(Arc::clone(&core), Arc::new(Files), ending, tell);
    let checking = async {
        let answer = served_page(port).await;
        let policy = "content-security-policy: default-src 'self'";
        assert!(answer.to_lowercase().contains(policy), "{answer}");
        assert!(core.settings().expect("reads").remote_access);
        assert!(core.house_here());
        assert_eq!(core.remote_serving(), RemoteServing::Listening);
        let status = core.remote_status();
        assert_eq!(status.addresses, [format!("http://127.0.0.1:{port}")]);
        stop.send(()).expect("stops");
    };
    let (served, ()) = tokio::join!(serving, checking);
    assert_eq!(served.expect("ends well"), Ended::Left);
    let told = told.lock().expect("told").clone();
    assert_eq!(
        told.first().map(String::as_str),
        Some(SWITCHED_ON),
        "{told:?}"
    );
    assert_eq!(told.last().map(String::as_str), Some(LEAVING), "{told:?}");
}

/// Waits until `line` was told, and says where among what was told.
async fn told_at(told: &Mutex<Vec<String>>, line: &str) -> usize {
    let until = Instant::now() + WAIT_LIMIT;
    loop {
        let at = told
            .lock()
            .expect("told")
            .iter()
            .position(|said| said == line);
        if let Some(at) = at {
            return at;
        }
        assert!(Instant::now() < until, "{line} was not said");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn serve_says_whether_terminals_are_served_once_it_serves_and_again_when_that_changes() {
    let dir = TempDir::new().expect("temp dir");
    let (core, port) = serving_core(&dir.path().canonicalize().expect("temp dir resolves"));
    let stopped = Mutex::new(None);
    let (stop, first) = tokio::sync::oneshot::channel::<()>();
    *stopped.lock().expect("held") = Some(first);
    let ending = || once(stopped.lock().expect("held").take());
    let told = Mutex::new(Vec::<String>::new());
    let tell = |line: &str| told.lock().expect("told").push(line.to_string());
    let serving = serve_until(Arc::clone(&core), Arc::new(Files), ending, tell);
    let checking = async {
        served_page(port).await;
        let kept = told_at(&told, SHELL_KEPT).await;
        // `serve` turned remote access on, and left the terminals as they were.
        assert!(!core.settings().expect("reads").remote_shell);
        let shell = Settings {
            remote_shell: true,
            ..core.settings().expect("reads")
        };
        core.set_settings(&shell).expect("saves");
        let served = told_at(&told, SHELL_SERVED).await;
        stop.send(()).expect("stops");
        (kept, served)
    };
    let (ended, (kept, served)) = tokio::join!(serving, checking);
    assert_eq!(ended.expect("ends well"), Ended::Left);
    let told = told.lock().expect("told").clone();
    // Each said once, after the line that says where it serves.
    let serving_line = |at: usize| told[at - 1].starts_with("Serving remote access on ");
    assert!(serving_line(kept) && serving_line(served), "{told:?}");
    let times = |line: &str| told.iter().filter(|said| *said == line).count();
    assert_eq!((times(SHELL_KEPT), times(SHELL_SERVED)), (1, 1), "{told:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_ending_while_it_leaves_cuts_leaving_short() {
    let dir = TempDir::new().expect("temp dir");
    let (core, _) = serving_core(&dir.path().canonicalize().expect("temp dir resolves"));
    // Both endings have come by the time it leaves.
    let ending = || async {};
    let served = serve_until(core, Arc::new(Files), ending, |_: &str| {}).await;
    assert_eq!(served.expect("ends"), Ended::Cut);
}

#[test]
fn how_phones_reach_this_mac_is_said_with_the_relay_or_why_there_is_none() {
    let relay = || "https://relay.example./".to_string();
    assert_eq!(
        way_in(&PhoneConnection::Relay { relay: relay() }),
        "Phones reach this Mac from any network, by the relay https://relay.example./"
    );
    let none = PhoneConnection::NoRelay {
        since: 1_000_000,
        why: "the relay could not be reached".to_string(),
    };
    let said = way_in(&none);
    assert!(said.starts_with("No relay has answered since "), "{said}");
    assert!(
        said.ends_with(": the relay could not be reached. It is tried again by itself."),
        "{said}"
    );
    for soon in [PhoneConnection::Off, PhoneConnection::Connecting] {
        assert_eq!(way_in(&soon), OPENING);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn how_the_phone_apps_way_in_stands_is_said_only_while_the_phone_app_is_on() {
    let dir = TempDir::new().expect("temp dir");
    let (core, _) = serving_core(&dir.path().canonicalize().expect("temp dir resolves"));
    core.arrive_without_window().expect("arrives");
    let set = |change: fn(&mut Settings)| {
        let mut settings = core.settings().expect("reads");
        change(&mut settings);
        core.set_settings(&settings).expect("saves");
    };
    // The test says how it stands: nothing here opens it.
    let stands = |now: PhoneConnection| core.phone_connection_set(now);
    let relay = PhoneConnection::Relay {
        relay: "https://relay.example./".to_string(),
    };
    let by_relay = way_in(&relay);
    let (stop, first) = tokio::sync::oneshot::channel::<()>();
    let told = Mutex::new(Vec::<String>::new());
    let tell = |line: &str| told.lock().expect("told").push(line.to_string());
    let checking = async {
        // Off, not a word of it, however it stands.
        set(|settings| settings.remote_relays = vec!["https://relay.example./".to_string()]);
        stands(relay.clone());
        told_at(&told, OFF).await;
        set(|settings| settings.remote_phone = true);
        tokio::time::sleep(LOOK_EVERY + Duration::from_millis(500)).await;
        assert_eq!(*told.lock().expect("told"), [OFF], "remote access is off");

        set(|settings| settings.remote_access = true);
        told_at(&told, &by_relay).await;
        stands(PhoneConnection::Off);
        told_at(&told, CLOSED).await;
        set(|settings| settings.remote_phone = false);
        stands(relay.clone());
        tokio::time::sleep(LOOK_EVERY + Duration::from_millis(500)).await;
        stop.send(()).expect("stops");
    };
    tokio::join!(told_until(&core, once(Some(first)), &tell), checking);
    assert_eq!(*told.lock().expect("told"), [OFF, &by_relay, CLOSED]);
}
