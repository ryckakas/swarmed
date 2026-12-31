//! Which rule a page shows agents' views and MCP apps by: a question of whether what shows them
//! keeps them off the network, which not every browser does by itself.
//!
//! - **There are three** ([`ViewRule`]), and it is decided here alone, for the window and for every
//!   page elsewhere. A page asks, and draws what it is told.
//! - **A page elsewhere has it checked,** and is not taken at its browser's name or version. It
//!   loads [`VIEW_CHECK`] in a frame out of sight, by the same door and with the same headers as
//!   any view, and says what that said. Only the one word that the headers make a browser say
//!   counts: silence, anything else and half of it is a browser that cannot keep a view in.
//! - **The check asks in two ways only,** by a fetch and by a peer connection. That a browser which
//!   heeds the header looks up no name and makes no connection ahead either was measured in Chrome
//!   160, and is not asked each time.
//! - **The page in the app's window looks at itself** for the two features that are turned off there
//!   (`crates/webkit`). Its views are kept in only if it finds neither: a macOS that lacks a switch
//!   for one leaves it on, and nobody but the page can tell for certain.
//! - **The window has a function of its own** ([`Core::view_rule_in_window`]), which the server for
//!   devices does not call. So no page elsewhere is taken for the window, whatever it says.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::Core;

/// The document that finds out whether a browser heeds a `Connection-Allowlist`, which it has to be
/// sent with, letting nothing through ([`super::DocumentPolicy::of_check`]).
///
/// It asks its own server, and only if that is kept from it, makes a connection to nobody. A browser
/// that heeds the list calls that failed, or does not let it be made at all: Chromium did the second
/// in version 149 and does the first in 152. One that has no such connections to offer says nothing
/// of the list by that. What it found goes to the page that frames it, once. Where the list is not
/// heeded it reaches its own server and no one else.
pub const VIEW_CHECK: &str = include_str!("check.html");

/// The id the core names [`VIEW_CHECK`] by: the server hands it out under one of its own.
const CHECK_ID: &str = "check";

/// Which rule a page shows agents' views and MCP apps by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewRule {
    /// They are kept off the network, but for what an app declared, and show by themselves.
    Held,
    /// They cannot be kept off it: each waits for a press of the user's.
    AfterPress,
    /// There is nowhere to load one from: they show on the Mac.
    NotShown,
}

/// What a page elsewhere found out about itself, as it says it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageFound {
    /// It has nowhere to load a view from.
    Nowhere,
    /// It has, and has not loaded the check yet.
    Somewhere,
    /// Whether the check said that a view is kept in there. What it said is sent as it came, or as
    /// `null` if it said nothing in time, and is read down to this yes or no as it comes in: so
    /// nothing else that a page sends here gets any further.
    Checked(#[serde(deserialize_with = "says_held")] bool),
}

/// Whether what the check `said` is the one word that the headers make a browser say.
fn says_held<'de, D: Deserializer<'de>>(said: D) -> Result<bool, D::Error> {
    Value::deserialize(said).map(|said| said == json!({ "swarmedViewListHeld": true }))
}

/// What a page that asks for its rule is told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewAnswer {
    /// To load the check, by this id, and to ask again with what it said.
    Check(String),
    /// The rule it goes by.
    Rule(ViewRule),
}

/// What a page elsewhere is told that found `found`.
fn elsewhere(found: &PageFound) -> ViewAnswer {
    match found {
        PageFound::Nowhere => ViewAnswer::Rule(ViewRule::NotShown),
        PageFound::Somewhere => ViewAnswer::Check(CHECK_ID.to_owned()),
        PageFound::Checked(true) => ViewAnswer::Rule(ViewRule::Held),
        PageFound::Checked(false) => ViewAnswer::Rule(ViewRule::AfterPress),
    }
}

/// What a page in the app's own window is told that found `found` on a look at itself.
fn in_window(found: &Value) -> ViewAnswer {
    let off = json!({ "peerConnectionsOff": true, "preconnectOff": true });
    ViewAnswer::Rule(if *found == off {
        ViewRule::Held
    } else {
        ViewRule::AfterPress
    })
}

impl Core {
    /// The rule for a page elsewhere that found `found`, or the check it has to load first.
    #[must_use]
    pub fn view_rule_elsewhere(&self, found: &PageFound) -> ViewAnswer {
        elsewhere(found)
    }

    /// The rule for a page in the app's own window, which is never to be had from elsewhere, that
    /// found `found` on a look at itself.
    #[must_use]
    pub fn view_rule_in_window(&self, found: &Value) -> ViewAnswer {
        in_window(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a page is told that says `found`, both as they are sent.
    fn told(found: &Value) -> Value {
        let found = serde_json::from_value(found.clone()).expect("a page says this");
        serde_json::to_value(elsewhere(&found)).expect("an answer")
    }

    #[test]
    fn a_page_with_nowhere_to_load_a_view_from_shows_none() {
        assert_eq!(told(&json!("nowhere")), json!({ "rule": "not_shown" }));
    }

    #[test]
    fn a_page_that_can_load_one_has_the_check_say_its_word_first() {
        assert_eq!(told(&json!("somewhere")), json!({ "check": "check" }));
    }

    #[test]
    fn only_what_the_headers_make_a_browser_say_holds_a_view() {
        let said = |said: Value| told(&json!({ "checked": said }));
        assert_eq!(
            said(json!({ "swarmedViewListHeld": true })),
            json!({ "rule": "held" })
        );
        for other in [
            // No word in time, and the plain no.
            Value::Null,
            json!({ "swarmedViewListHeld": false }),
            // Half a word, more than it, and what looks like it.
            json!({}),
            json!({ "swarmedViewListHeld": null }),
            json!({ "swarmedViewListHeld": "true" }),
            json!({ "swarmedViewListHeld": 1 }),
            json!({ "swarmedViewListHeld": true, "but": "not" }),
            json!({ "swarmedviewlistheld": true }),
            json!([{ "swarmedViewListHeld": true }]),
            json!("swarmedViewListHeld"),
            json!(true),
            json!("held"),
            json!({ "rule": "held" }),
        ] {
            assert_eq!(
                said(other.clone()),
                json!({ "rule": "after_press" }),
                "{other}"
            );
        }
    }

    #[test]
    fn a_page_in_the_window_holds_a_view_only_with_both_features_off() {
        let told = |found: Value| serde_json::to_value(in_window(&found)).expect("an answer");
        assert_eq!(
            told(json!({ "peerConnectionsOff": true, "preconnectOff": true })),
            json!({ "rule": "held" })
        );
        for other in [
            // One of them on, or both.
            json!({ "peerConnectionsOff": false, "preconnectOff": true }),
            json!({ "peerConnectionsOff": true, "preconnectOff": false }),
            json!({ "peerConnectionsOff": false, "preconnectOff": false }),
            // One left out, or both, or nothing said at all.
            json!({ "peerConnectionsOff": true }),
            json!({ "preconnectOff": true }),
            json!({}),
            Value::Null,
            // More than was asked for, and what looks like it.
            json!({ "peerConnectionsOff": true, "preconnectOff": true, "but": "not" }),
            json!({ "peerConnectionsOff": "true", "preconnectOff": true }),
            json!({ "peerConnectionsOff": 1, "preconnectOff": 1 }),
            json!({ "peerConnectionsOff": null, "preconnectOff": true }),
            json!([true, true]),
            json!(true),
            json!("held"),
            // What a page elsewhere says of itself.
            json!("somewhere"),
            json!({ "checked": { "swarmedViewListHeld": true } }),
        ] {
            assert_eq!(
                told(other.clone()),
                json!({ "rule": "after_press" }),
                "{other}"
            );
        }
    }

    #[test]
    fn a_page_elsewhere_cannot_say_that_it_is_the_window() {
        for claimed in [
            json!({ "peerConnectionsOff": true, "preconnectOff": true }),
            json!("window"),
            json!("held"),
            json!({ "window": true }),
            json!(null),
        ] {
            let read = serde_json::from_value::<PageFound>(claimed.clone());
            assert!(read.is_err(), "{claimed}");
        }
    }

    // What it does is tested by running it: `viewCheck.test.ts` in the UI.
    #[test]
    fn the_check_names_no_address_and_so_asks_its_own_server_alone() {
        assert!(!VIEW_CHECK.contains("//www") && !VIEW_CHECK.contains("http"));
    }
}
