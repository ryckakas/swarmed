//! Pairing a browser on another device, and what remote access says of itself (`pairing.rs`,
//! `remote_access.rs`).

use std::sync::Arc;

use swarmed_core::agent::AgentEvent;
use swarmed_core::{
    CODE_LENGTH, CODE_LIFETIME, Core, DEVICES_CHANGED, DeviceKind, Error, MAX_TRIES,
    NewTaskOptions, PairedDevice, PairingStart, PhoneAppMark, PhoneAppSaid, PhonePush, PhoneWay,
    REMOTE_PORT, SEEN_EVERY, SessionOptions, hooks,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

use crate::common::{self, core_with_project, fixture};

/// Now, in seconds since 1970, as the core keeps time.
fn now() -> i64 {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after 1970");
    i64::try_from(since.as_secs()).expect("fits")
}

/// The store, opened beside the core's own connection, to see what it keeps.
fn db(fx: &common::Fixture) -> rusqlite::Connection {
    rusqlite::Connection::open(fx.paths.db_file()).expect("opens")
}

fn redeemed(core: &Core, typed: &str) -> (String, PairedDevice) {
    core.pairing_redeem(typed, "Phone").expect("pairs")
}

#[tokio::test]
async fn a_code_pairs_one_device_once_and_its_token_finds_it() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let mut bus = core.subscribe();
    let start = core.pairing_start().expect("starts");
    assert_eq!(start.code.len(), CODE_LENGTH);
    let lifetime = start.expires_at - now();
    assert!(
        (CODE_LIFETIME - 5..=CODE_LIFETIME).contains(&lifetime),
        "{lifetime}"
    );
    // The address and its QR code come together, or neither does, as Tailscale says here.
    assert_eq!(start.url.is_some(), !start.qr.is_empty());
    if let Some(url) = &start.url {
        assert!(url.ends_with(&format!("/#pair={}", start.code)), "{url}");
    }

    // Typed in lower case with a dash between its halves, it is the same code.
    let typed = format!(
        "{}-{}",
        start.code[..4].to_lowercase(),
        start.code[4..].to_lowercase()
    );
    let (token, device) = core.pairing_redeem(&typed, "  Phone ").expect("pairs");
    assert_eq!((device.name.as_str(), device.last_seen_at), ("Phone", None));
    assert!((now() - device.paired_at).abs() <= 5);
    let said = bus.try_recv().expect("published");
    assert!(
        matches!(&said.event, AgentEvent::ConfigChanged { kind } if kind == DEVICES_CHANGED),
        "{said:?}"
    );
    assert_eq!(said.session_id, 0);

    let found = core.paired_device(&token).expect("knows it");
    assert_eq!((found.id, found.name.as_str()), (device.id, "Phone"));
    assert_eq!(core.paired_devices().expect("lists"), vec![found]);

    // Used once, it pairs nothing more.
    let again = core.pairing_redeem(&start.code, "Laptop");
    assert!(matches!(again, Err(Error::PairingRefused)), "{again:?}");
    assert_eq!(core.paired_devices().expect("lists").len(), 1);
    // Nor does a token that was never handed out.
    assert_eq!(core.paired_device(""), None);
    assert_eq!(core.paired_device("not-a-token"), None);
}

#[tokio::test]
async fn an_expired_code_pairs_nothing() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let start = core.pairing_start().expect("starts");
    db(&fx)
        .execute("UPDATE pairing_codes SET expires_at = ?1", [now() - 1])
        .expect("ages it");
    let late = core.pairing_redeem(&start.code, "Phone");
    assert!(matches!(late, Err(Error::PairingRefused)), "{late:?}");
    assert_eq!(core.paired_devices().expect("lists"), Vec::new());
    // And it is forgotten once it is seen to have expired.
    let kept: i64 = db(&fx)
        .query_row("SELECT COUNT(*) FROM pairing_codes", [], |row| row.get(0))
        .expect("counts");
    assert_eq!(kept, 0);
}

#[tokio::test]
async fn every_live_code_is_void_after_ten_wrong_tries_in_all() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let wrong = |core: &Core| {
        let tried = core.pairing_redeem("2222-2222", "Guess");
        assert!(matches!(tried, Err(Error::PairingRefused)), "{tried:?}");
    };

    // One try short of the limit, the code still pairs.
    let first = core.pairing_start().expect("starts");
    for _ in 1..MAX_TRIES {
        wrong(&core);
    }
    redeemed(&core, &first.code);

    // Ten wrong ones, against two codes alive at once, void both.
    let (one, two) = (
        core.pairing_start().expect("starts"),
        core.pairing_start().expect("starts"),
    );
    for _ in 0..MAX_TRIES {
        wrong(&core);
    }
    for start in [&one, &two] {
        let late = core.pairing_redeem(&start.code, "Phone");
        assert!(matches!(late, Err(Error::PairingRefused)), "{late:?}");
    }
    // A code made after the guesses is not void.
    let after = core.pairing_start().expect("starts");
    redeemed(&core, &after.code);
    assert_eq!(core.paired_devices().expect("lists").len(), 2);
}

#[tokio::test]
async fn a_name_that_cannot_be_kept_is_refused_without_using_a_try_or_the_code() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let start = core.pairing_start().expect("starts");
    for _ in 0..=MAX_TRIES {
        let named = core.pairing_redeem(&start.code, " ");
        assert!(
            matches!(named, Err(Error::DeviceNameInvalid(_))),
            "{named:?}"
        );
    }
    redeemed(&core, &start.code);
}

#[tokio::test]
async fn a_revoked_token_finds_nothing() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let (token, device) = redeemed(&core, &core.pairing_start().expect("starts").code);
    let (other, _) = redeemed(&core, &core.pairing_start().expect("starts").code);
    let mut bus = core.subscribe();
    core.pairing_revoke(device.id).expect("revokes");
    assert_eq!(core.paired_device(&token), None);
    // The other device is untouched.
    assert!(core.paired_device(&other).is_some());
    let said = bus.try_recv().expect("published");
    assert!(
        matches!(&said.event, AgentEvent::ConfigChanged { kind } if kind == DEVICES_CHANGED),
        "{said:?}"
    );
    let again = core.pairing_revoke(device.id);
    assert!(
        matches!(again, Err(Error::DeviceNotPaired(id)) if id == device.id),
        "{again:?}"
    );
    // In another process on the same data too, from its next look.
    let beside = Core::with_backend(
        fx.paths.clone(),
        Arc::new(swarmed_core::agent::FakeBackend::default()),
    )
    .expect("opens");
    assert_eq!(beside.paired_device(&token), None);
    assert!(beside.paired_device(&other).is_some());
}

#[tokio::test]
async fn neither_a_token_nor_a_code_is_kept_only_their_hashes() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let start = core.pairing_start().expect("starts");
    let waiting = core.pairing_start().expect("starts");
    let (token, _) = redeemed(&core, &start.code);

    let store = db(&fx);
    let token_hash: String = store
        .query_row("SELECT token_hash FROM paired_devices", [], |row| {
            row.get(0)
        })
        .expect("reads");
    let code_hash: String = store
        .query_row("SELECT code_hash FROM pairing_codes", [], |row| row.get(0))
        .expect("reads");
    for (hash, secret) in [(&token_hash, &token), (&code_hash, &waiting.code)] {
        assert_ne!(hash, secret);
        assert_eq!(hash.len(), 64, "{hash}");
        assert!(!hash.contains(secret.as_str()), "{hash}");
    }
    // Nowhere in the database's files either.
    drop(store);
    let data = fx.paths.db_file();
    let files = ["", "-wal"].map(|end| format!("{}{end}", data.display()));
    let read: Vec<Vec<u8>> = files
        .iter()
        .filter_map(|file| std::fs::read(file).ok())
        .collect();
    assert_ne!(read.len(), 0, "the database is there");
    for secret in [&token, &waiting.code] {
        assert!(!read.iter().any(|bytes| holds(bytes, secret)), "{secret}");
    }
}

/// Whether `bytes` hold `secret` anywhere.
fn holds(bytes: &[u8], secret: &str) -> bool {
    bytes
        .windows(secret.len())
        .any(|at| at == secret.as_bytes())
}

#[tokio::test]
async fn a_device_is_seen_at_most_once_a_minute() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let (token, device) = redeemed(&core, &core.pairing_start().expect("starts").code);
    let seen_at = |at: i64| {
        db(&fx)
            .execute(
                "UPDATE paired_devices SET last_seen_at = ?1 WHERE id = ?2",
                [at, device.id],
            )
            .expect("sets");
    };
    let kept = || {
        db(&fx)
            .query_row(
                "SELECT last_seen_at FROM paired_devices WHERE id = ?1",
                [device.id],
                |row| row.get::<_, Option<i64>>(0),
            )
            .expect("reads")
    };

    // Never seen: seen now.
    let first = core.paired_device(&token).expect("knows it");
    let at = first.last_seen_at.expect("seen");
    assert!((now() - at).abs() <= 5);
    assert_eq!(kept(), Some(at));

    // Seen less than a minute ago: left as it was.
    let recently = now() - SEEN_EVERY / 2;
    seen_at(recently);
    let found = core.paired_device(&token).expect("knows it");
    assert_eq!(
        (found.last_seen_at, kept()),
        (Some(recently), Some(recently))
    );

    // Seen longer ago: seen now.
    seen_at(now() - SEEN_EVERY - 1);
    let found = core.paired_device(&token).expect("knows it");
    let at = found.last_seen_at.expect("seen");
    assert!((now() - at).abs() <= 5);
    assert_eq!(kept(), Some(at));
}

/// This mark, and what is written of an app of `version` that has it, which calls it `word`.
fn marked(
    version: &str,
    mark: PhoneAppMark,
    word: &str,
) -> (Option<PhoneAppMark>, serde_json::Value) {
    let written = serde_json::json!({ "version": version, "mark": word });
    (Some(mark), written)
}

#[tokio::test]
async fn what_front_ends_read_is_written_with_these_names() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let start = PairingStart {
        code: "ABCDEFGH".to_string(),
        url: None,
        expires_at: 1,
        qr: Vec::new(),
    };
    assert_eq!(
        serde_json::to_value(&start).expect("writes"),
        serde_json::json!({ "code": "ABCDEFGH", "url": null, "expires_at": 1, "qr": [] })
    );
    let device = PairedDevice {
        id: 3,
        name: "Phone".to_string(),
        kind: DeviceKind::Browser,
        paired_at: 2,
        last_seen_at: None,
        connected: None,
        app: None,
        push: None,
    };
    // How it is connected is left out while it is not, what its app said until it was heard, and how
    // its notices stand while there is nothing to say of them, as all three always are for a browser.
    assert_eq!(
        serde_json::to_value(&device).expect("writes"),
        serde_json::json!({ "id": 3, "name": "Phone", "kind": "browser", "paired_at": 2,
            "last_seen_at": null })
    );
    for (way, word) in [(PhoneWay::Direct, "direct"), (PhoneWay::Relay, "relay")] {
        let phone = PairedDevice {
            kind: DeviceKind::PhoneApp,
            connected: Some(way),
            ..device.clone()
        };
        assert_eq!(
            serde_json::to_value(&phone).expect("writes"),
            serde_json::json!({ "id": 3, "name": "Phone", "kind": "phone_app", "paired_at": 2,
                "last_seen_at": null, "connected": word })
        );
    }
    for (push, word) in [
        (PhonePush::On, "on"),
        (PhonePush::Lost, "lost"),
        (PhonePush::UnusableKey, "unusable_key"),
    ] {
        let phone = PairedDevice {
            kind: DeviceKind::PhoneApp,
            push: Some(push),
            ..device.clone()
        };
        let written = serde_json::to_value(&phone).expect("writes");
        assert_eq!(written["push"], word);
    }
    let version = "0.4.41";
    for (mark, app) in [
        (None, serde_json::json!({ "version": version })),
        marked(version, PhoneAppMark::AppTooOld, "app_too_old"),
        marked(version, PhoneAppMark::AppBehind, "app_behind"),
        marked(version, PhoneAppMark::HostTooOld, "host_too_old"),
        marked(version, PhoneAppMark::HostBehind, "host_behind"),
    ] {
        let version = version.to_string();
        let phone = PairedDevice {
            kind: DeviceKind::PhoneApp,
            app: Some(PhoneAppSaid { version, mark }),
            ..device.clone()
        };
        let written = serde_json::to_value(&phone).expect("writes");
        assert_eq!(written["app"], app);
    }

    let status = core.remote_status();
    let written = serde_json::to_value(&status).expect("writes");
    let mut keys: Vec<&str> = written
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "addresses",
            "elsewhere",
            "on",
            "port",
            "problem",
            "tailscale",
            "views_port"
        ]
    );
    assert!(
        ["found", "not_running", "no_command"]
            .contains(&written["tailscale"].as_str().expect("text"))
    );
}

#[tokio::test]
async fn the_status_follows_the_settings_and_says_what_the_server_said() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let status = core.remote_status();
    assert!(!status.on);
    assert_eq!(status.port, REMOTE_PORT);
    // Loopback always, first; nothing that is every interface.
    assert_eq!(
        status.addresses[0],
        format!("http://127.0.0.1:{REMOTE_PORT}")
    );
    assert!(
        status
            .addresses
            .iter()
            .all(|address| !address.contains("0.0.0.0"))
    );
    // Nobody keeps house on this data.
    assert!(!status.elsewhere);

    let mut settings = core.settings().expect("reads");
    settings.remote_access = true;
    settings.remote_port = 24_300;
    core.set_settings(&settings).expect("saves");
    let status = core.remote_status();
    assert_eq!((status.on, status.port), (true, 24_300));
    assert_eq!(status.addresses[0], "http://127.0.0.1:24300");

    core.remote_problem_set(Some("port 24300 is taken".to_string()));
    assert_eq!(
        core.remote_status().problem.as_deref(),
        Some("port 24300 is taken")
    );
    core.remote_problem_set(None);
    let left = core.remote_status().problem;
    assert!(
        left.as_deref()
            .is_none_or(|problem| problem.contains("Tailscale")),
        "{left:?}"
    );
}

/// The kinds of configuration change `bus` holds by now, on session id 0.
fn changes_told(
    bus: &mut tokio::sync::broadcast::Receiver<swarmed_core::SessionEvent>,
) -> Vec<String> {
    std::iter::from_fn(|| bus.try_recv().ok())
        .filter(|published| published.session_id == 0)
        .filter_map(|published| match published.event {
            AgentEvent::ConfigChanged { kind } => Some(kind),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_change_of_the_servers_problem_is_told_and_the_same_one_again_is_not() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    let mut bus = core.subscribe();
    let taken = || Some("port 24300 is taken".to_string());

    core.remote_problem_set(None);
    assert!(changes_told(&mut bus).is_empty(), "none was said before");
    core.remote_problem_set(taken());
    assert_eq!(changes_told(&mut bus), ["remote_access"]);
    // The server says it at every look, and Settings reads it once.
    core.remote_problem_set(taken());
    assert!(changes_told(&mut bus).is_empty(), "the same problem again");
    core.remote_problem_set(Some("port 24301 is taken".to_string()));
    assert_eq!(changes_told(&mut bus), ["remote_access"]);
    core.remote_problem_set(None);
    assert_eq!(changes_told(&mut bus), ["remote_access"]);
}

#[tokio::test]
async fn the_house_held_elsewhere_is_said() {
    let fx = fixture();
    let first = core_with_project(&fx).await;
    first.arrive().expect("arrives");
    let second = Core::with_backend(
        fx.paths.clone(),
        Arc::new(swarmed_core::agent::FakeBackend::default()),
    )
    .expect("opens");
    assert!(!first.remote_status().elsewhere);
    assert!(second.remote_status().elsewhere);
}

/// One `configure` call as an agent makes it through the tool server: whether it was done,
/// and what the agent is told.
async fn configure(
    socket: &std::path::Path,
    session: i64,
    arguments: serde_json::Value,
) -> (bool, String) {
    let request =
        serde_json::json!({ "session": session, "tool": "configure", "arguments": arguments });
    let mut stream = UnixStream::connect(socket).await.expect("connects");
    stream
        .write_all(format!("{request}\n").as_bytes())
        .await
        .expect("writes");
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .await
        .expect("reads");
    let reply: serde_json::Value = serde_json::from_str(&line).expect("json");
    let text = reply["text"].as_str().unwrap_or_default().to_string();
    (reply["ok"] == true, text)
}

#[tokio::test]
async fn an_agent_can_neither_turn_remote_access_or_its_terminals_on_nor_propose_them() {
    let fx = fixture();
    let core = core_with_project(&fx).await;
    core.task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    let core = Arc::new(core);
    let mut bus = core.subscribe();
    let session = core
        .session_new("demo", "one", &SessionOptions::default())
        .expect("creates");
    let socket = core.serve_session_tools().expect("serves");

    // Given among the looks, it is not one of them.
    let among = serde_json::json!({ "kind": "appearance", "op": "save",
        "remote_access": true, "remote_port": 80, "remote_shell": true, "remote_phone": true,
        "remote_keep_awake": true, "remote_push": true, "remote_push_always": true,
        "remote_relays": ["https://relay.example/"] });
    let (_, said) = configure(&socket, session.id, among).await;
    assert!(!said.contains("remote_access"), "{said}");
    assert!(!said.contains("remote_shell"), "{said}");
    assert!(!said.contains("remote_phone"), "{said}");
    assert!(!said.contains("remote_keep_awake"), "{said}");
    assert!(!said.contains("remote_push"), "{said}");
    assert!(!said.contains("remote_relays"), "{said}");

    // Nor is there a kind of its own, to save, list or propose, and the refusal says why.
    let kinds = [
        "remote",
        "remote_access",
        "remote_port",
        "remote_shell",
        "remote_phone",
        "remote_keep_awake",
        "remote_push",
        "remote_push_always",
        "remote_relays",
        "relays",
        "pairing",
        "paired_devices",
    ];
    for (kind, op) in kinds
        .into_iter()
        .flat_map(|kind| ["save", "list", "remove"].map(|op| (kind, op)))
    {
        let asked = serde_json::json!({ "kind": kind, "op": op, "remote_access": true,
            "remote_shell": true, "remote_phone": true, "remote_keep_awake": true,
            "remote_push": true, "remote_push_always": true,
            "remote_relays": ["https://relay.example/"], "relays": ["https://relay.example/"],
            "on": true, "port": 80, "id": 1 });
        let (ok, said) = configure(&socket, session.id, asked).await;
        assert!(!ok, "{said}");
        assert!(
            said.contains("remote access cannot be changed by an agent"),
            "{said}"
        );
        assert!(said.contains("widen what can reach this machine"), "{said}");
        assert!(said.contains("types into a shell"), "{said}");
    }
    // A kind it does not know names it among what is out of reach.
    let (_, said) = configure(
        &socket,
        session.id,
        serde_json::json!({ "kind": "network", "op": "save" }),
    )
    .await;
    assert!(said.contains("remote access"), "{said}");

    // Nor is the Mac kept awake whatever is paired: neither given among the looks nor as a kind.
    let among = serde_json::json!({ "kind": "appearance", "op": "save", "keep_awake": true,
        "keep_awake_while_working": true });
    let (_, said) = configure(&socket, session.id, among).await;
    assert!(!said.contains("awake"), "{said}");
    for (kind, op) in ["keep_awake", "keep_awake_while_working"]
        .into_iter()
        .flat_map(|kind| ["save", "list", "remove"].map(|op| (kind, op)))
    {
        let asked = serde_json::json!({ "kind": kind, "op": op, "keep_awake": true,
            "keep_awake_while_working": true });
        let (ok, said) = configure(&socket, session.id, asked).await;
        assert!(!ok, "{said}");
        assert!(said.contains("whether the Mac is kept awake"), "{said}");
    }

    let settings = core.settings().expect("reads");
    assert!(!settings.keep_awake && !settings.keep_awake_while_working);
    assert_eq!(
        (
            settings.remote_access,
            settings.remote_port,
            settings.remote_shell,
            settings.remote_phone,
            settings.remote_keep_awake,
            settings.remote_push,
            settings.remote_push_always,
            settings.remote_relays
        ),
        (
            false,
            REMOTE_PORT,
            false,
            false,
            false,
            false,
            false,
            vec![]
        )
    );
    // Nothing was put to the user either.
    while let Ok(event) = bus.try_recv() {
        let proposed = matches!(event.event, AgentEvent::ConfigProposed { .. });
        assert!(!proposed, "{event:?}");
    }
}
