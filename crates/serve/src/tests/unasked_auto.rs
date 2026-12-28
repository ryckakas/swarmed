//! No paired device puts a session in Auto on an agent that asks nothing in it, by any of the ways
//! in that `bypass.rs` finds and tries for Bypass, and as every device it tries them as.

use serde_json::{Value, json};
use swarmed_core::SessionOptions;
use swarmed_core::agent::Supervision;

use super::Served;
use super::bypass::{
    after_the_plan_of, all_there_is, as_every_device, assert_proposals_wait_for_the_mac,
    assert_refused, choosing, forms, supervision_of,
};

/// One that is known to ask nothing in Auto, and one set up by hand, of which nothing is known.
const UNASKED: [&str; 2] = ["grok", "goose"];

/// A session of task `one`, which is made if it is not there, that the user started on `agent` in
/// `supervision` on the Mac.
fn on(served: &Served, token: &str, agent: &str, supervision: Supervision) -> Value {
    served.session_in(token, "one");
    let options = SessionOptions {
        agent: Some(agent.to_owned()),
        supervision,
        ..SessionOptions::default()
    };
    let session = served.core.session_new("demo", "one", &options);
    json!(session.expect("the Mac may").id)
}

/// Asserts that a device starts nothing on `agent` in Auto and puts no session of it there, however
/// it writes that.
fn assert_never_in_auto(served: &Served, token: &str, agent: &str) {
    let id = on(served, token, agent, Supervision::Ask);
    let before = all_there_is(served, token);
    let every = forms("auto");
    let every = every
        .iter()
        .flat_map(|how| choosing(&json!(agent), &id, how));
    for (command, arguments) in every {
        assert_refused(served, token, command, &arguments);
    }
    assert_eq!(all_there_is(served, token), before);
}

/// Has a device start and set what `agent` runs with in `supervision`, by every command that can,
/// and returns the session it set.
fn chosen(served: &Served, token: &str, agent: &str, supervision: &str) -> Value {
    let id = on(served, token, agent, Supervision::Ask);
    let [how, ..] = forms(supervision);
    for (command, arguments) in choosing(&json!(agent), &id, &how) {
        served.ok(token, command, arguments);
    }
    id
}

#[test]
fn a_device_starts_and_puts_nothing_in_auto_where_the_agent_asks_nothing_in_it() {
    as_every_device(|served, token| {
        // What is refused comes first, for every agent: the tasks and sessions started after it go
        // on by themselves, and would change what there is in the middle of a comparison.
        for agent in UNASKED {
            assert_never_in_auto(served, token, agent);
        }
        for agent in UNASKED {
            chosen(served, token, agent, "ask");
        }
        let id = chosen(served, token, "codex", "auto");
        assert_eq!(supervision_of(served, &id), Supervision::Auto);
    });
}

#[test]
fn the_refusal_names_the_mode_and_the_agent() {
    as_every_device(|served, token| {
        let id = on(served, token, "grok", Supervision::Ask);
        let [auto, ..] = forms("auto");
        let asked = json!({ "id": id, "how": auto });
        let said = served.call(token, "session_configure", &asked).error();
        assert!(
            said.contains("\"Auto mode\" (`auto`), in which Grok Build asks nothing"),
            "{said}"
        );
    });
}

/// Asserts that a session of `agent` which the user set to Auto on the Mac stays in it as a device
/// changes it, and goes from it to asking alone, without a way back.
fn assert_only_left(served: &Served, token: &str, agent: &str) {
    let id = on(served, token, agent, Supervision::Auto);
    let configured = |how: &Value| json!({ "id": id, "how": how });
    for how in &forms("auto") {
        let now = served.ok(token, "session_configure", configured(how));
        assert_eq!(
            (&now["model"], &now["supervision"]),
            (&json!("opus"), &json!("auto"))
        );
    }
    let [bypass, ..] = forms("bypass");
    assert_refused(served, token, "session_configure", &configured(&bypass));
    assert_eq!(supervision_of(served, &id), Supervision::Auto);
    let [ask, ..] = forms("ask");
    served.ok(token, "session_configure", configured(&ask));
    for how in &forms("auto") {
        assert_refused(served, token, "session_configure", &configured(how));
    }
    assert_eq!(supervision_of(served, &id), Supervision::Ask);
}

#[test]
fn a_session_in_it_stays_in_it_as_a_device_changes_it_and_goes_from_it_to_asking_alone() {
    as_every_device(|served, token| {
        for agent in UNASKED {
            assert_only_left(served, token, agent);
        }
    });
}

/// Asserts what a session with `role` goes on in once its plan is approved, on an agent that asks
/// nothing in Auto and on one that asks, from a device and on the Mac.
fn assert_goes_on(served: &Served, token: &str, role: Option<&str>) {
    let allow = |id: i64, request: &str| {
        let allow = json!({ "id": id, "requestId": request });
        served.ok(token, "session_allow", allow);
    };
    let on_the_mac = |id: i64, request: &str| {
        served.core.session_allow(id, request).expect("approves");
    };
    let on = |agent| (Some(agent), role);
    let unasked = after_the_plan_of(served, token, on("goose"), allow);
    assert_eq!(unasked, Supervision::Ask, "{role:?}");
    let asking = after_the_plan_of(served, token, on("codex"), allow);
    assert_eq!(asking, Supervision::Auto, "{role:?}");
    // Answered as a question is, it stays in plan mode, but for a role that hands its plan on.
    let answered = after_the_plan_of(served, token, on("goose"), |id, request| {
        let answer = json!({ "id": id, "requestId": request, "answers": {} });
        served.ok(token, "session_answer", answer);
    });
    let left = role.map_or(Supervision::Plan, |_| Supervision::Ask);
    assert_eq!(answered, left, "{role:?}");
    let mac = after_the_plan_of(served, token, on("goose"), on_the_mac);
    assert_eq!(mac, Supervision::Auto, "{role:?}");
}

#[test]
fn a_plan_approved_on_a_device_goes_on_asking_where_its_agent_asks_nothing_in_auto() {
    as_every_device(|served, token| {
        served.session_in(token, "one");
        // One value for every agent: what Auto comes to on this one is for the page to show.
        let told = served.ok(token, "settings", json!({}))["default_supervision"].take();
        assert_eq!(told, "auto");
        // By the default, and as a role hands its plan on.
        assert_goes_on(served, token, None);
        assert_goes_on(served, token, Some("planner"));
    });
}

#[test]
fn a_schedule_or_watch_in_auto_waits_for_the_mac_where_its_agent_asks_nothing_in_it() {
    as_every_device(|served, token| {
        let id = on(served, token, "grok", Supervision::Auto);
        assert_proposals_wait_for_the_mac(served, token, &id);
    });
}
