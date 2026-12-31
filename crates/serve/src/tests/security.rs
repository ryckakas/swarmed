//! What is refused, and how: pages elsewhere, browsers not paired or no longer, codes that pair
//! nothing, commands not served, and what no request may reach.

use std::net::TcpStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::json;

use swarmed_core::{DEVICES_CHANGED, PhonePairingStage};

use super::client::{Asked, Next};
use super::served;
use crate::events::PING_EVERY;
use crate::server::{MAX_BODY_BYTES, MAX_CONNECTIONS, MAX_PAIR_BYTES};

#[test]
fn a_foreign_host_is_refused_everywhere_and_a_foreign_origin_or_site_on_the_api() {
    let served = served();
    let token = served.paired();
    let own = served.address.to_string();
    let call = || {
        Asked::new("POST", "/api/call/overview")
            .token(&token)
            .json(&json!({}))
    };
    let mut refusals = vec![
        Asked {
            host: Some("evil.test"),
            ..call()
        },
        Asked {
            host: Some("evil.test:80"),
            ..call()
        },
        call().header("Origin", "http://evil.test"),
        call().header("Origin", "null"),
        call().header("Sec-Fetch-Site", "cross-site"),
        call().header("Sec-Fetch-Site", "same-site"),
        Asked {
            host: Some("evil.test"),
            ..Asked::new("GET", "/")
        },
        Asked::new("GET", "/api")
            .token(&token)
            .header("Sec-Fetch-Site", "cross-site"),
    ];
    // Pairing too, which needs no token: a page elsewhere cannot redeem a code.
    let code = served.core.pairing_start().expect("a code").code;
    let pairing = json!({ "code": code, "name": "Evil" });
    refusals.push(
        Asked::new("POST", "/api/pair")
            .header("Origin", "http://evil.test")
            .json(&pairing),
    );
    for asked in &refusals {
        let answer = served.send(asked);
        assert_eq!(answer.status, 403, "{:?}: {answer:?}", asked.headers);
        assert_eq!(answer.header("Access-Control-Allow-Origin"), None);
    }
    assert_eq!(served.core.paired_devices().expect("listed").len(), 1);

    // Its own name, from its own page, or typed in the address bar, passes.
    let port = served.address.port();
    let localhost = format!("localhost:{port}");
    let passes = [
        call()
            .header("Origin", format!("http://{own}"))
            .header("Sec-Fetch-Site", "same-origin"),
        Asked {
            host: Some(&localhost),
            ..call()
        }
        .header("Origin", format!("http://{localhost}")),
        Asked::new("GET", "/").header("Sec-Fetch-Site", "none"),
        // A pairing link opened from a mail is a navigation from another site: the UI's files
        // are anyone's who reaches the server by its name.
        Asked::new("GET", "/").header("Sec-Fetch-Site", "cross-site"),
        Asked::new("GET", "/app.js")
            .header("Origin", "http://evil.test")
            .header("Sec-Fetch-Site", "cross-site"),
    ];
    for asked in &passes {
        let answer = served.send(asked);
        assert_eq!(answer.status, 200, "{:?}: {answer:?}", asked.headers);
    }
}

#[test]
fn only_a_paired_browser_is_answered_and_a_revoked_one_no_longer() {
    let served = served();
    for asked in [
        Asked::new("GET", "/api"),
        Asked::new("GET", "/api").token("not-a-token"),
        Asked::new("GET", "/api").header("Authorization", "Basic dXNlcjpwYXNz"),
        Asked::new("GET", "/api/events"),
        Asked::new("POST", "/api/call/overview").json(&json!({})),
        // Never as a cookie.
        Asked::new("GET", "/api").header("Cookie", "token=x"),
    ] {
        let answer = served.send(&asked);
        assert_eq!(answer.status, 401, "{:?}: {answer:?}", asked.headers);
        assert!(answer.error().contains("not paired"), "{answer:?}");
    }

    let token = served.paired();
    assert_eq!(
        served.send(&Asked::new("GET", "/api").token(&token)).status,
        200
    );
    let device = served.core.paired_devices().expect("listed")[0].id;
    served.core.pairing_revoke(device).expect("revokes");
    let answer = served.send(&Asked::new("GET", "/api").token(&token));
    assert_eq!(answer.status, 401, "{answer:?}");
    let call = Asked::new("POST", "/api/call/overview")
        .token(&token)
        .json(&json!({}));
    assert_eq!(served.send(&call).status, 401);
}

#[test]
fn an_open_event_stream_ends_once_its_device_is_revoked() {
    let served = served();
    let token = served.paired();
    let other = served.paired();
    let (answer, mut lines) = Asked::new("GET", "/api/events")
        .token(&token)
        .stream(served.address);
    assert_eq!(answer.status, 200, "{answer:?}");
    let (_, mut others) = Asked::new("GET", "/api/events")
        .token(&other)
        .stream(served.address);
    lines.pinged();

    let device = served.core.paired_devices().expect("listed")[0].id;
    let revoked = Instant::now();
    served.core.pairing_revoke(device).expect("revokes");
    // At once, as the core says the paired devices changed: long before the next ping.
    let mut next = lines.next(Duration::from_secs(5));
    while matches!(next, Next::Line(_)) {
        next = lines.next(Duration::from_secs(5));
    }
    assert_eq!(next, Next::Ended);
    assert!(
        revoked.elapsed() < PING_EVERY / 5,
        "{:?}",
        revoked.elapsed()
    );
    // The other device's goes on: it hears of the revoking, and of what comes after it.
    let changed = |next: &Next| matches!(next, Next::Line(line) if line["session"]["event"]["kind"] == DEVICES_CHANGED);
    let mut hears = || {
        let mut said = std::iter::repeat_with(|| others.next_said(Duration::from_secs(5)));
        let told = said.find(|next| changed(next) || !matches!(next, Next::Line(_)));
        told.is_some_and(|next| changed(&next))
    };
    assert!(hears());
    served.paired();
    assert!(hears());
}

#[test]
fn a_code_that_pairs_nothing_is_refused_and_a_name_that_cannot_be_kept_is_said() {
    let served = served();
    let code = served.core.pairing_start().expect("a code").code;
    let pair = |code: &str, name: &str| {
        let pairing = json!({ "code": code, "name": name });
        served.send(&Asked::new("POST", "/api/pair").json(&pairing))
    };
    // A name that cannot be kept costs the code nothing.
    let unnamed = pair(&code, " ");
    assert_eq!(unnamed.status, 400, "{unnamed:?}");
    assert_eq!(pair(&code, "Phone").status, 200);
    // Used.
    let used = pair(&code, "Phone");
    assert_eq!(used.status, 403, "{used:?}");
    assert!(used.error().contains("wrong, used or expired"), "{used:?}");
    // Never made, as an expired one is to the core (`pairing.rs` tests expiry).
    assert_eq!(pair("ZZZZZZZZ", "Phone").status, 403);
    // For the phone app, which it still pairs afterwards.
    let for_phones = served.core.phone_pairing_start().expect("a code");
    assert_eq!(pair(&for_phones.code, "Phone").status, 403);
    let stands = served.core.phone_pairing_look(for_phones.id);
    let stands = stands.expect("looks");
    assert!(
        matches!(stands, PhonePairingStage::NotServed(_)),
        "{stands:?}"
    );
    let shapeless = served.send(&Asked::new("POST", "/api/pair").json(&json!({ "code": 1 })));
    assert_eq!(shapeless.status, 400, "{shapeless:?}");
    assert_eq!(served.send(&Asked::new("GET", "/api/pair")).status, 405);
    assert_eq!(served.core.paired_devices().expect("listed").len(), 1);
}

#[test]
fn a_command_not_served_is_not_found_and_runs_nothing() {
    let served = served();
    let token = served.paired();
    let settings = json!({ "settings": { "remote_access": true } });
    let refused = served.call(&token, "set_settings", &settings);
    assert_eq!(refused.status, 404, "{refused:?}");
    assert!(
        refused.error().contains("done only on the Mac itself"),
        "{refused:?}"
    );
    assert!(!served.core.settings().expect("settings").remote_access);
    for name in ["pairing_start", "terminal_write", "nope", "../overview"] {
        let answer = served.call(&token, name, &json!({}));
        assert_eq!(answer.status, 404, "{name}: {answer:?}");
    }
    let get = served.send(&Asked::new("GET", "/api/call/overview").token(&token));
    assert_eq!(get.status, 404);
}

#[test]
fn no_path_reaches_outside_the_ui_and_no_body_is_taken_whole_however_long() {
    let served = served();
    for path in [
        "/../Cargo.toml",
        "/%2e%2e/Cargo.toml",
        "/a//b",
        "/missing.js",
    ] {
        let answer = served.send(&Asked::new("GET", path));
        assert_eq!(answer.status, 404, "{path}: {answer:?}");
    }
    assert_eq!(served.send(&Asked::new("POST", "/")).status, 405);
    let token = served.paired();
    // Said long, refused before it is read.
    let said = Asked::new("POST", "/api/call/sessions_search")
        .token(&token)
        .header("Content-Length", (9 * 1024 * 1024).to_string());
    let answer = served.send(&said);
    assert_eq!(answer.status, 413, "{answer:?}");
    // Nor too many headers.
    let mut crowded = Asked::new("GET", "/");
    for _ in 0..100 {
        crowded = crowded.header("X-Filler", "x");
    }
    assert_eq!(served.send(&crowded).status, 431);
}

#[test]
fn an_image_pasted_past_what_one_request_takes_is_refused_in_words_and_nothing_is_kept() {
    let served = served();
    let token = served.paired();
    let id = served.session_in(&token, "one");
    // An image of about 6 MB or more is past 8 MB in base64: refused as it says how long it is,
    // with words the window shows, before any of it is read.
    let pasted = Asked::new("POST", "/api/call/session_images_keep")
        .token(&token)
        .header("Content-Type", "application/json")
        .header("Content-Length", (MAX_BODY_BYTES + 1).to_string());
    let answer = served.send(&pasted);
    assert_eq!(answer.status, 413, "{answer:?}");
    assert_eq!(
        answer.error(),
        "That is more than this server takes at once: 8 MB."
    );
    assert_eq!(answer.header("Content-Type"), Some("application/json"));
    let folder = served.core.attachments_root().join(id.to_string());
    let kept = std::fs::read_dir(&folder).map_or(0, Iterator::count);
    assert_eq!(kept, 0, "{}", folder.display());
}

#[test]
fn a_browser_not_yet_paired_is_given_a_few_kilobytes_to_pair_with() {
    let served = served();
    let code = served.core.pairing_start().expect("a code").code;
    let long = json!({ "code": code, "name": "x".repeat(MAX_PAIR_BYTES) });
    let answer = served.send(&Asked::new("POST", "/api/pair").json(&long));
    assert_eq!(answer.status, 413, "{answer:?}");
    assert!(answer.error().contains("4 KB"), "{answer:?}");
    // Refused as it said how long it was, and read only to be dropped: the code is still good.
    let pairing = json!({ "code": code, "name": "Phone" });
    let answer = served.send(&Asked::new("POST", "/api/pair").json(&pairing));
    assert_eq!(answer.status, 200, "{answer:?}");
}

#[test]
fn past_the_most_connections_one_more_waits_until_another_closes() {
    let served = served();
    let mut held: Vec<TcpStream> = (0..MAX_CONNECTIONS)
        .map(|_| TcpStream::connect(served.address).expect("connects"))
        .collect();
    let address = served.address;
    let (answered, answer) = mpsc::channel();
    std::thread::spawn(move || {
        let status = Asked::new("GET", "/").send(address).status;
        answered.send(status).ok();
    });
    let waited = answer.recv_timeout(Duration::from_millis(500));
    assert!(
        waited.is_err(),
        "answered with every place taken: {waited:?}"
    );
    drop(held.pop());
    let status = answer.recv_timeout(Duration::from_secs(5));
    assert_eq!(status, Ok(200), "never answered once a place was free");
}
