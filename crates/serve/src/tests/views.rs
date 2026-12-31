//! Agents' views and MCP apps on the views port: each under a random id, in an origin of its
//! own by its policy header, framed by the UI's page alone, served only to a device still
//! paired, and never reached with the token or reaching anything else.

use std::net::{SocketAddr, TcpListener};
use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use swarmed_core::{AppCsp, VIEW_CHECK, VIEW_POLICY};

use super::client::{Answer, Asked};
use super::phone_world::free_port;
use super::{Files, Served, polled, served};
use crate::desk::Desk;
use crate::server::{Listening, MAX_BODY_BYTES};

/// What an agent's view is, in the tests.
pub(super) const DOCUMENT: &str =
    "<!doctype html><h3>Chart</h3><script>document.title = 'drawn';</script>";

/// A request for `path` on the views port, as the UI's page asks for it in a frame.
pub(super) fn framed(path: &str) -> Asked<'_> {
    Asked::new("GET", path)
        .header("Sec-Fetch-Dest", "iframe")
        .header("Sec-Fetch-Site", "same-site")
}

impl Served {
    /// Sends `asked` to the views port.
    pub(super) fn view(&self, asked: &Asked<'_>) -> Answer {
        asked.send(self.views)
    }

    /// The id the device with `token` is handed for a view of `document`.
    pub(super) fn view_put(&self, token: &str, document: &str) -> String {
        let id = self.ok(token, "view_put", json!({ "document": document }));
        let id = id.as_str().expect("an id").to_owned();
        assert!(is_id(&id), "{id}");
        id
    }
}

/// Whether `id` is one the server hands out: 32 lowercase hex digits.
fn is_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The policy `answer` was sent with, checked to sandbox it once and be framed by `ancestor`
/// alone, after `own`, the document's own.
#[track_caller]
fn assert_sandboxed(answer: &Answer, own: &str, ancestor: &str) {
    let policy = answer.header("Content-Security-Policy").expect("a policy");
    assert_eq!(
        policy,
        format!("{own}; sandbox allow-scripts; frame-ancestors {ancestor}")
    );
    assert_eq!(policy.matches("sandbox").count(), 1, "{policy}");
    assert_eq!(policy.matches("frame-ancestors").count(), 1, "{policy}");
}

#[test]
fn a_view_is_served_on_its_own_port_under_a_random_id_in_an_origin_of_its_own() {
    let served = served();
    let token = served.paired();
    let id = served.view_put(&token, DOCUMENT);
    // The same document again is another id, and neither is the core's, a hash of it.
    let again = served.view_put(&token, DOCUMENT);
    let core_id = served.core.view_put(DOCUMENT.to_owned());
    assert_ne!(id, again);
    assert!(id != core_id && again != core_id, "{core_id}");

    let ui = served.address.port();
    for asked in [&id, &again] {
        let answer = served.view(&framed(&format!("/{asked}")));
        assert_eq!(answer.status, 200, "{answer:?}");
        assert_eq!(answer.body, DOCUMENT.as_bytes());
        assert_eq!(
            answer.header("Content-Type"),
            Some("text/html; charset=utf-8")
        );
        assert_sandboxed(&answer, VIEW_POLICY, &format!("http://127.0.0.1:{ui}"));
        assert_eq!(answer.header("X-Content-Type-Options"), Some("nosniff"));
        assert_eq!(answer.header("Referrer-Policy"), Some("no-referrer"));
        assert_eq!(answer.header("Cache-Control"), Some("no-store"));
        assert_eq!(answer.header("X-DNS-Prefetch-Control"), Some("off"));
        assert_eq!(answer.header("Connection-Allowlist"), Some("()"));
        assert_eq!(answer.header("Access-Control-Allow-Origin"), None);
    }
    // At another of its names, framed by the UI's page at that name.
    let views = served.views.port();
    for (name, origin) in [
        (
            format!("localhost:{views}"),
            format!("http://localhost:{ui}"),
        ),
        (format!("[::1]:{views}"), format!("http://[::1]:{ui}")),
    ] {
        let path = format!("/{id}");
        let answer = served.view(&Asked {
            host: Some(&name),
            ..framed(&path)
        });
        assert_eq!(answer.status, 200, "{name}: {answer:?}");
        assert_sandboxed(&answer, VIEW_POLICY, &origin);
    }
}

#[test]
fn the_token_never_reaches_the_views_port_nor_does_it_reach_the_api_or_the_ui() {
    let served = served();
    let token = served.paired();
    let id = served.view_put(&token, DOCUMENT);
    // Nothing there reads a token: a frame never has one to send.
    let answer = served.view(&framed(&format!("/{id}")));
    assert_eq!(answer.status, 200, "{answer:?}");
    // Nor is anything of the UI or its API there, with the token or without.
    for path in [
        "/",
        "/index.html",
        "/app.js",
        "/api",
        "/api/events",
        "/api/call/overview",
    ] {
        for asked in [framed(path), framed(path).token(&token)] {
            let answer = served.view(&asked);
            assert_eq!(answer.status, 404, "{path}: {answer:?}");
            assert_eq!(answer.error(), "Nothing is here.");
            assert_eq!(answer.header("Connection-Allowlist"), Some("()"));
        }
    }
    for path in ["/api/call/overview", "/api/pair"] {
        let posted = Asked::new("POST", path).token(&token).json(&json!({}));
        assert_eq!(served.view(&posted).status, 405, "{path}");
    }
}

#[test]
fn another_name_a_page_elsewhere_or_anything_but_an_id_is_refused_on_the_views_port() {
    let served = served();
    let token = served.paired();
    let id = served.view_put(&token, DOCUMENT);
    let path = format!("/{id}");
    let foreign = format!("evil.test:{}", served.views.port());
    let ui = served.address.to_string();
    let ui_localhost = format!("localhost:{}", served.address.port());
    let as_asked = |dest: &str, site: &str| {
        Asked::new("GET", &path)
            .header("Sec-Fetch-Dest", dest.to_owned())
            .header("Sec-Fetch-Site", site.to_owned())
    };
    let refusals = [
        Asked {
            host: Some("evil.test"),
            ..framed(&path)
        },
        Asked {
            host: Some(&foreign),
            ..framed(&path)
        },
        // The UI port's names are not the views port's.
        Asked {
            host: Some(&ui),
            ..framed(&path)
        },
        Asked {
            host: Some(&ui_localhost),
            ..framed(&path)
        },
        // Opened in a tab of its own, or fetched by a script.
        as_asked("document", "same-site"),
        as_asked("empty", "same-site"),
        as_asked("script", "same-site"),
        // From another site, typed in the address bar, or from a view, whose origin is opaque.
        as_asked("iframe", "cross-site"),
        as_asked("iframe", "none"),
        as_asked("iframe", "same-origin"),
    ];
    for asked in &refusals {
        let answer = served.view(asked);
        assert_eq!(answer.status, 403, "{:?}: {answer:?}", asked.headers);
        assert_eq!(answer.header("Connection-Allowlist"), Some("()"));
    }
    for method in ["POST", "PUT", "DELETE"] {
        let asked = Asked {
            method,
            ..framed(&path)
        };
        assert_eq!(served.view(&asked).status, 405, "{method}");
    }
    let unknown = format!("/{}", "0".repeat(32));
    let upper = format!("/{}", id.to_uppercase());
    let short = format!("/{}", &id[..31]);
    let below = format!("/{id}/x");
    for path in ["/nope", &unknown, &upper, &short, &below] {
        let answer = served.view(&framed(path));
        assert_eq!(answer.status, 404, "{path}: {answer:?}");
        assert_eq!(answer.error(), "Nothing is here.");
    }
    // A browser that does not say where a fetch is from is let through, as for the UI.
    assert_eq!(served.view(&Asked::new("GET", &path)).status, 200);
}

#[test]
fn a_revoked_device_is_no_longer_served_the_views_it_was_handed() {
    let served = served();
    let token = served.paired();
    let other = served.paired();
    let mine = format!("/{}", served.view_put(&token, "<p>mine</p>"));
    let theirs = format!("/{}", served.view_put(&other, "<p>theirs</p>"));
    assert_eq!(served.view(&framed(&mine)).status, 200);
    assert_eq!(served.view(&framed(&theirs)).status, 200);

    let device = served.core.paired_device(&token).expect("paired").id;
    served.core.pairing_revoke(device).expect("revokes");
    let answer = served.view(&framed(&mine));
    assert_eq!(answer.status, 404, "{answer:?}");
    assert_eq!(answer.error(), "Nothing is here.");
    assert_eq!(served.view(&framed(&theirs)).status, 200);
}

/// What the device with `token` is told that found `found` out about its page.
fn rule_for(served: &Served, token: &str, found: &Value) -> Value {
    served.ok(token, "view_rule", json!({ "found": found }))
}

#[test]
fn a_page_is_told_its_rule_by_what_the_check_said_there() {
    let served = served();
    let token = served.paired();
    let told = |found: Value| rule_for(&served, &token, &found);
    assert_eq!(told(json!("nowhere")), json!({ "rule": "not_shown" }));
    for (said, rule) in [
        (json!({ "swarmedViewListHeld": true }), "held"),
        (json!({ "swarmedViewListHeld": false }), "after_press"),
        (Value::Null, "after_press"),
    ] {
        assert_eq!(told(json!({ "checked": said })), json!({ "rule": rule }));
    }
    // No page elsewhere is taken for the window.
    let claimed = json!({ "found": "window" });
    let refused = served.call(&token, "view_rule", &claimed);
    assert_eq!(refused.status, 400, "{refused:?}");
}

#[test]
fn the_check_is_served_as_a_view_is_and_may_ask_its_own_server_alone() {
    let served = served();
    let token = served.paired();
    let other = served.paired();
    let checks = [&token, &other].map(|token| {
        let told = rule_for(&served, token, &json!("somewhere"));
        let id = told["check"].as_str().expect("an id").to_owned();
        assert!(is_id(&id), "{told}");
        format!("/{id}")
    });
    assert_ne!(checks[0], checks[1]);

    let (ui, views) = (served.address.port(), served.views.port());
    for name in ["127.0.0.1", "localhost"] {
        let host = format!("{name}:{views}");
        let answer = served.view(&Asked {
            host: Some(&host),
            ..framed(&checks[0])
        });
        assert_eq!(answer.status, 200, "{answer:?}");
        assert_eq!(answer.body, VIEW_CHECK.as_bytes());
        let own = format!("{VIEW_POLICY}; connect-src http://{host}");
        assert_sandboxed(&answer, &own, &format!("http://{name}:{ui}"));
        assert_eq!(answer.header("Connection-Allowlist"), Some("()"));
        assert_eq!(answer.header("Cache-Control"), Some("no-store"));
    }
    // Its own fetch is refused as any is that is not for a frame, which is an answer all the same.
    let asks = Asked::new("GET", &checks[0])
        .header("Sec-Fetch-Dest", "empty")
        .header("Sec-Fetch-Site", "cross-site");
    assert_eq!(served.view(&asks).status, 403);

    let device = served.core.paired_device(&token).expect("paired").id;
    served.core.pairing_revoke(device).expect("revokes");
    let answer = served.view(&framed(&checks[0]));
    assert_eq!(answer.status, 404, "{answer:?}");
    assert_eq!(served.view(&framed(&checks[1])).status, 200);
}

#[test]
fn an_mcp_app_is_served_under_its_own_policy_and_only_from_the_sessions_folder() {
    let served = served();
    let token = served.paired();
    let session = served.session_in(&token, "one");
    served.ok(
        &token,
        "session_send",
        json!({ "id": session, "text": "app" }),
    );
    let app = served.wait_for_event(&token, &session, "app");
    let document = app["document"].as_str().expect("the app's file");
    let csp = json!({ "connect": ["https://api.example.com", "wss://live.example.com:8443"],
                      "resources": ["https://*.files.example.com"], "frames": [],
                      "base_uris": [] });
    let put = |document: &Value| {
        json!({ "id": session, "toolUseId": "tool-app",
                "document": document, "csp": csp })
    };
    let shown = served.ok(&token, "app_put", put(&app["document"]));
    let id = shown["id"].as_str().expect("an id");
    assert!(is_id(id), "{id}");
    let reaches = json!([
        "https://api.example.com",
        "wss://live.example.com:8443",
        "https://*.files.example.com"
    ]);
    assert_eq!(shown["reaches"], reaches);
    let declared: AppCsp = serde_json::from_value(csp.clone()).expect("a declaration");
    let number = session.as_i64().expect("an id");
    let core = served
        .core
        .app_put(number, "tool-app", Path::new(document), &declared);
    assert_ne!(core.expect("shown").id, id);

    let answer = served.view(&framed(&format!("/{id}")));
    assert_eq!(answer.status, 200, "{answer:?}");
    let html = std::fs::read(document).expect("the app's file");
    assert_eq!(answer.body, html);
    let own = shown["policy"].as_str().expect("its policy");
    assert!(
        own.contains("connect-src https://api.example.com wss://live.example.com:8443;"),
        "{own}"
    );
    assert_ne!(own, VIEW_POLICY);
    let ui = served.address.port();
    assert_sandboxed(&answer, own, &format!("http://127.0.0.1:{ui}"));
    // What its policy lets it reach, by the names that the list takes.
    let list = r#"("https://api.example.com" "https://live.example.com:8443" "https://*.files.example.com")"#;
    assert_eq!(answer.header("Connection-Allowlist"), Some(list));

    // One that declared nothing connects to nothing.
    let mut quiet = put(&app["document"]);
    quiet["csp"] = json!({ "connect": [], "resources": [], "frames": [], "base_uris": [] });
    let quiet = served.ok(&token, "app_put", quiet);
    let path = format!("/{}", quiet["id"].as_str().expect("an id"));
    let answer = served.view(&framed(&path));
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(answer.header("Connection-Allowlist"), Some("()"));

    // Only a file kept as an app right in the session's own folder is handed out.
    let named_as_one = served.repo.join("app-0000000000000000.html");
    std::fs::write(&named_as_one, "<p>not kept</p>").expect("writes");
    for outside in [json!(served.repo.join("README.md")), json!(named_as_one)] {
        let said = served.refused(&token, "app_put", put(&outside));
        assert!(said.starts_with("no app is kept for"), "{said}");
    }
}

#[test]
fn the_ui_frames_the_views_port_at_the_name_it_was_reached_by_and_says_which_port_it_is() {
    let served = served();
    let token = served.paired();
    let listing = served.send(&Asked::new("GET", "/api").token(&token)).json();
    assert_eq!(listing["views"], served.views.port());
    // The largest body a call may have, for the window to check before it sends one.
    assert_eq!(listing["max_body_bytes"], MAX_BODY_BYTES);
    assert_eq!(listing["max_body_bytes"], 8_388_608);

    let views = served.views.port();
    let localhost = format!("localhost:{}", served.address.port());
    let page = served.send(&Asked {
        host: Some(&localhost),
        ..Asked::new("GET", "/")
    });
    assert_eq!(page.status, 200, "{page:?}");
    let policy = page.header("Content-Security-Policy").expect("a policy");
    assert!(
        policy.contains(&format!("frame-src http://localhost:{views};")),
        "{policy}"
    );
    assert!(policy.contains("frame-ancestors 'none'"), "{policy}");
    assert!(!policy.contains("frame-src 'none'"), "{policy}");
}

#[test]
fn a_views_port_another_program_holds_keeps_the_ui_port_from_being_listened_on_too() {
    let served = served();
    let desk = Desk::new(Arc::downgrade(&served.core), Arc::new(Files));
    let desk = Arc::new(desk);
    let start = |ui: SocketAddr| {
        served
            .runtime
            .block_on(async { Listening::start(&desk, &[ui], false) })
    };
    // A loopback pair whose second port another program holds; tried again should the first
    // be taken too, which is said otherwise. No other program is given either of them.
    let (held, ui, said) = (0..20)
        .find_map(|_| {
            let ui = SocketAddr::from(([127, 0, 0, 1], free_port()));
            let held = TcpListener::bind((ui.ip(), ui.port() + 1)).ok()?;
            let said = start(ui).err()?;
            said.contains(" for agents' views")
                .then_some((held, ui, said))
        })
        .expect("a free port below a held one");
    let views = held.local_addr().expect("bound").to_string();
    assert!(said.contains(&views), "{said}");
    // The UI's port was let go of with it. On macOS a program that another test started just as it
    // was listened on has it too until it ends, so it may take a moment to be free.
    let again = polled(|| TcpListener::bind(ui).ok());
    assert!(again.is_some(), "{ui} is still held");
}
