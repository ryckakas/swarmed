use super::*;

fn window(percent: f64, minutes: i64) -> Value {
    json!({"usedPercent": percent, "windowDurationMins": minutes, "resetsAt": 2_000_000_000})
}

#[test]
fn weekly_is_identified_by_duration_in_either_slot() {
    let usage = parse(
        json!({"rateLimits": {
            "primary": window(35.5, 10_080), "secondary": window(12.0, 300),
            "email": "private@example.com", "unknownFutureField": true
        }}),
        100,
    )
    .expect("reads quota");
    let weekly = &usage.windows[0];
    assert_eq!(weekly.name, "weekly");
    assert_eq!(weekly.used, 0.355);
    assert_eq!(weekly.resets_at, Some(2_000_000_000));
    assert_eq!(weekly.heard_at, 100);
    assert!(weekly.asked);
    assert_eq!(usage.windows[1].name, "5-hour");
    assert!(usage.extra.is_none());
    assert!(usage.pays.is_none());
    let stored = serde_json::to_string(&usage).expect("serializes");
    assert!(!stored.contains("private@example.com"));
    assert!(!stored.contains("unknownFutureField"));
}

#[test]
fn bucket_map_wins_over_legacy_and_preserves_separate_windows() {
    let usage = parse(
        json!({
            "rateLimits": {"primary": window(99.0, 300)},
            "rateLimitsByLimitId": {
                "codex": {"primary": window(25.0, 300), "secondary": window(40.0, 10_080)},
                "reviews": {"limitName": "Code review", "secondary": window(50.0, 10_080)}
            }
        }),
        100,
    )
    .expect("reads every bucket");
    assert_eq!(usage.windows.len(), 3);
    assert_eq!(usage.windows[0].used, 0.25);
    assert_eq!(usage.windows[1].name, "weekly");
    assert_eq!(usage.windows[2].name, "weekly Code review");
    assert_ne!(usage.windows[1].kind, usage.windows[2].kind);
}

#[test]
fn absent_windows_are_unknown_and_invalid_figures_are_not_zero() {
    for result in [
        json!({}),
        json!({"rateLimits": {}}),
        json!({"rateLimits": {"primary": window(-1.0, 300)}}),
    ] {
        assert!(parse(result, 100).is_err());
    }
    let usage = parse(
        json!({"rateLimits": {"secondary": {"usedPercent": 30.0}}}),
        100,
    )
    .expect("duration and reset are optional");
    assert_eq!(usage.windows[0].name, "secondary window");
    assert_eq!(usage.windows[0].resets_at, None);
}

#[test]
fn a_rounded_hundred_does_not_claim_that_requests_are_stopped() {
    let bucket = json!({"primary": window(100.0, 300)});
    let usage = parse(json!({"rateLimits": bucket}), 100).expect("reads");
    assert_eq!(usage.windows[0].status, "allowed");
    let usage = parse(
        json!({"rateLimits": {
            "primary": window(100.0, 300), "secondary": window(10.0, 10_080),
            "rateLimitReachedType": "rateLimit"
        }}),
        100,
    )
    .expect("reads");
    assert_eq!(usage.windows[0].status, "rejected");
    assert_eq!(usage.windows[1].status, "allowed");
}

#[cfg(unix)]
fn script(contents: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("creates fixture");
    let source = dir.path().join("source");
    let program = dir.path().join("codex");
    std::fs::write(&source, contents).expect("writes fixture");
    assert!(
        std::process::Command::new("install")
            .args(["-m", "755"])
            .arg(&source)
            .arg(&program)
            .status()
            .expect("installs fixture")
            .success()
    );
    (dir, program)
}

#[cfg(unix)]
#[tokio::test]
async fn protocol_initializes_then_asks_only_for_limits_and_reaps_the_process() {
    let (_dir, program) = script(
        r#"#!/bin/sh
test "$1" = app-server || exit 1
IFS= read -r request
case "$request" in *'"method":"initialize"'*) ;; *) exit 2 ;; esac
printf '%s\n' '{"id":1,"result":{"userAgent":"private account data"}}'
IFS= read -r request
test "$request" = '{"method":"initialized"}' || exit 3
IFS= read -r request
test "$request" = '{"id":2,"method":"account/rateLimits/read"}' || exit 4
printf '%s\n' '{"method":"account/updated","params":{"email":"private@example.com"}}'
printf '%s\n' '{"id":2,"result":{"rateLimits":{"secondary":{"usedPercent":65,"windowDurationMins":10080}}}}'
exec sleep 30
"#,
    );
    let usage = read(&program, &SecretEnv::default())
        .await
        .expect("only quota requested");
    assert_eq!(usage.windows[0].used, 0.65);
    assert_eq!(usage.windows[0].name, "weekly");
}

#[cfg(unix)]
#[tokio::test]
async fn protocol_failures_do_not_expose_raw_account_errors() {
    // The request is read before the answer, as a real app server does: a script that answered
    // and quit unread could be gone before `initialize` is written, failing it on a closed pipe.
    let (_dir, program) = script(
        r#"#!/bin/sh
IFS= read -r request
printf '%s\n' '{"id":1,"error":{"message":"private account data"}}'
"#,
    );
    let error = read(&program, &SecretEnv::default())
        .await
        .expect_err("refused");
    assert!(!error.contains("private account data"));
    assert!(error.contains("codex login"));
}

#[cfg(unix)]
#[tokio::test]
async fn a_codex_without_the_usage_request_is_told_to_update_not_to_sign_in() {
    // An older Codex initializes and then does not know the method. Only the code is read.
    let (_dir, program) = script(
        r#"#!/bin/sh
IFS= read -r request
printf '%s\n' '{"id":1,"result":{}}'
IFS= read -r request
IFS= read -r request
printf '%s\n' '{"id":2,"error":{"code":-32601,"message":"Method not found: private account data"}}'
"#,
    );
    let error = read(&program, &SecretEnv::default())
        .await
        .expect_err("refused");
    assert!(error.contains("Update the Codex CLI"), "{error}");
    assert!(!error.contains("codex login"), "{error}");
    assert!(!error.contains("private account data"));

    // So is one that does not know `initialize`; any other code is no reason to update.
    let unknown = json!({"id": 1, "error": {"code": -32601}});
    assert_eq!(refusal(&unknown), TOO_OLD);
    for other in [
        json!({"id": 2, "error": {"code": -32600, "message": "Update the Codex CLI"}}),
        json!({"id": 2, "error": {"code": "-32601"}}),
        json!({"id": 2}),
    ] {
        assert_eq!(refusal(&other), NO_QUOTA);
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_stalled_reader_times_out_without_waiting_for_a_model() {
    let (_dir, program) = script("#!/bin/sh\nexec sleep 30\n");
    let error = read_with_timeout(&program, &SecretEnv::default(), Duration::from_millis(150))
        .await
        .expect_err("times out");
    assert!(error.contains("in time"));
}
