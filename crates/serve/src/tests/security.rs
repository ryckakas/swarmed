//! What is refused, and how: pages elsewhere, browsers not paired or no longer, codes that pair
//! nothing, commands not served, and what no request may reach.

use std::time::{Duration, Instant};

use serde_json::json;

use super::client::{Asked, Next};
use super::served;

#[test]
fn a_foreign_host_origin_or_site_is_refused_before_anything_is_read() {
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
        Asked::new("GET", "/").header("Sec-Fetch-Site", "cross-site"),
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
    let first = lines.next(Duration::from_secs(5));
    assert!(
        matches!(&first, Next::Line(line) if line["ping"].is_u64()),
        "{first:?}"
    );

    let device = served.core.paired_devices().expect("listed")[0].id;
    served.core.pairing_revoke(device).expect("revokes");
    // Within a ping or two: what came before it may still be read.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut next = lines.next(Duration::from_secs(5));
    while matches!(next, Next::Line(_)) && Instant::now() < deadline {
        next = lines.next(Duration::from_secs(5));
    }
    assert_eq!(next, Next::Ended);
    // The other device's goes on: it hears of the revoking, and is pinged after it.
    let mut pings = 0;
    while pings < 3 {
        let next = others.next(Duration::from_secs(5));
        let Next::Line(line) = next else {
            panic!("the other stream ended: {next:?}");
        };
        pings += usize::from(line["ping"].is_u64());
    }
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
        refused.error().contains("open Swarmed on the Mac"),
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
