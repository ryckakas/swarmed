//! Whom shells are served to (`caller.rs`): to a phone never, while `remote_shell` is on and a
//! browser has them. Neither what is listed and run nor what is streamed holds any for it, and a
//! phone's stream ends when it is revoked, not when that setting changes.

use std::sync::Arc;

use serde_json::{Value, json};
use swarmed_core::Core;
use swarmed_core::agent::AgentEvent;
use swarmed_phone::PhoneKey;
use tokio::sync::watch;

use super::{Served, WAIT_LIMIT, served};
use crate::caller::Caller;
use crate::desk;
use crate::events::{Following, Line};
use crate::table::{NOT_SERVED, SERVED, SHELL};

/// What the scripted agent's screens hold.
const ON_THE_SCREEN: &str = "Scripted";

/// A phone paired with `served`.
fn phone(served: &Served) -> Caller {
    let key = PhoneKey::generate().public();
    let device = served.core.phone_app_add("Phone", &key).expect("pairs").id;
    Caller::Phone { device }
}

/// What `caller` follows, for as long as its id is among the paired devices.
fn followed(served: &Served, caller: Caller, shell: Option<watch::Receiver<bool>>) -> Following {
    let _runtime = served.runtime.enter();
    let still_paired = move |core: &Core| {
        let paired = core.paired_devices().unwrap_or_default();
        paired.iter().any(|device| device.id == caller.device())
    };
    let hooks = served.desk.hook_lines();
    Following::new(&served.core, hooks, caller, still_paired, shell)
}

/// The next line but pings, or none once the stream has ended.
fn next(served: &Served, following: &mut Following) -> Option<Line> {
    let next = async {
        let mut line = following.next().await;
        while matches!(line, Some(Line::Ping(_))) {
            line = following.next().await;
        }
        line
    };
    let next = served
        .runtime
        .block_on(async { tokio::time::timeout(WAIT_LIMIT, next).await });
    next.expect("a line, or the end, in time")
}

#[test]
fn shells_are_served_to_a_browser_while_the_setting_says_so_and_to_a_phone_never() {
    let browser = |shell| Caller::Browser { device: 7, shell };
    let phone = Caller::Phone { device: 7 };
    assert!(browser(true).shells());
    assert!(!browser(false).shells());
    assert!(!phone.shells());
    assert_eq!((browser(true).device(), phone.device()), (7, 7));
}

#[test]
fn a_phone_is_listed_no_command_of_shells_and_told_that_they_are_done_on_the_mac() {
    let served = served();
    served.shells(true);
    let phone = phone(&served);
    let listing = served.desk.listing(phone);
    let listed = listing["commands"].as_array().expect("a list");
    assert_eq!(listed.len(), SERVED.len());
    for name in SHELL.iter().map(|command| command.name) {
        assert!(listed.iter().all(|command| command["name"] != name));
    }

    let of_shells = SHELL.iter().map(|command| command.name);
    for name in of_shells.chain(NOT_SERVED.iter().copied()) {
        let refused = desk::served(name, phone).err().expect(name);
        assert_eq!(refused.status, 404, "{name}");
        assert_eq!(
            refused.message,
            format!("`{name}` is not served to a phone: it is done only on the Mac itself.")
        );
    }
    let unknown = desk::served("nonsense", phone).err().expect("refused");
    assert_eq!(unknown.message, "There is no command `nonsense`.");
    assert!(desk::served("overview", phone).is_ok());
}

#[test]
fn a_phone_reads_a_screen_by_its_name_alone_while_a_browser_has_it_whole() {
    let served = served();
    served.shells(true);
    let token = served.paired();
    let phone = phone(&served);
    let mut following = followed(&served, phone, None);
    let id = served.session_in(&token, "one");
    served.ok(
        &token,
        "session_send",
        json!({ "id": id, "text": "/usage" }),
    );
    let screen = loop {
        let line = next(&served, &mut following).expect("the stream goes on");
        let Line::Session(event) = line else { continue };
        if matches!(event.event, AgentEvent::Screen { .. }) {
            break serde_json::to_string(&event).expect("JSON");
        }
    };
    assert!(!screen.contains(ON_THE_SCREEN), "{screen}");

    let read = |caller: Caller| -> Value {
        let command = desk::served("session_events", caller).expect("served");
        let core = Arc::clone(&served.core);
        let run = served.desk.run(core, command, caller, json!({ "id": id }));
        served.runtime.block_on(run).expect("answers")
    };
    let to_phone = read(phone).to_string();
    assert!(to_phone.contains("\"screen\""), "{to_phone}");
    assert!(!to_phone.contains(ON_THE_SCREEN), "{to_phone}");
    let browser = Caller::Browser {
        device: phone.device(),
        shell: true,
    };
    let to_browser = read(browser).to_string();
    assert!(to_browser.contains(ON_THE_SCREEN), "{to_browser}");
}

#[test]
fn a_stream_ends_as_the_setting_changes_only_where_it_was_to_and_a_phones_when_it_is_revoked() {
    let served = served();
    let phone = phone(&served);
    let browser = Caller::Browser {
        device: phone.device(),
        shell: false,
    };
    let (says, shell) = watch::channel(false);
    let mut to_browser = followed(&served, browser, Some(shell));
    let mut to_phone = followed(&served, phone, None);
    says.send(true).expect("is heard");
    served.shells(true);
    assert!(next(&served, &mut to_browser).is_none());

    // The next line of the phone's is of what happens, not its end.
    let other = PhoneKey::generate().public();
    served.core.phone_app_add("Another", &other).expect("pairs");
    let line = next(&served, &mut to_phone);
    assert!(matches!(line, Some(Line::Session(_))));

    served.core.pairing_revoke(phone.device()).expect("revokes");
    let ended = (0..10).any(|_| next(&served, &mut to_phone).is_none());
    assert!(ended, "a revoked phone's stream goes on");
}
