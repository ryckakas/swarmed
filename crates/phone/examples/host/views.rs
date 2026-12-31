//! Agents' views and MCP apps, as a real host gives them to a phone
//! (`crates/serve/src/phone/requests/view.rs`): handed out under a random id to one phone, and given
//! to that phone alone, with the two headers that keep a document off the network.
//!
//! - **A view is what the page hands over,** and what it gets back. It is kept in memory, for the
//!   phone that it came from.
//! - **An app is the one in `app.html`,** whatever file the page names. What its server declared, and
//!   what that comes to, is made up as other answers are (`made-up/app_put.json`). A tool that it
//!   calls waits for the user, as a real one can ([`called`]).
//! - **The check is the real one,** word for word, and what it says is read as in
//!   `crates/core/src/views/rule.rs`.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use iroh::SecretKey;
use serde_json::{Value, json};
use swarmed_protocol::{PAGE_ADDRESS, VIEWS_ADDRESS};

use crate::Key;
use crate::made_up::MadeUp;
use crate::reply::Reply;

/// The header that says what anything in a document may connect to.
const LIST: &str = "Connection-Allowlist";

/// The list that lets a document connect to nothing.
const NOTHING: &str = "()";

/// What a view may load by the ways that a policy names: nothing from anywhere.
pub(crate) const VIEW_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; \
    script-src 'unsafe-inline'; img-src data:; font-src data:; form-action 'none'; base-uri 'none'";

const CHECK: &str = include_str!("../../../core/src/views/check.html");
const APP: &str = include_str!("app.html");

/// How many documents a phone has here at once, as at a real host. The oldest go first.
pub(crate) const MOST: usize = 200;

/// The one tool of its server that the made-up app calls.
const TOOL: &str = "refresh";

/// What was handed out, oldest first.
#[derive(Default)]
pub(crate) struct Views(Mutex<VecDeque<Shown>>);

struct Shown {
    id: String,
    phone: Key,
    html: String,
    policy: String,
    list: String,
}

impl Views {
    /// Hands the view `document` out to `phone`, and gives the id it has there.
    pub(crate) fn puts_a_view(&self, phone: Key, document: &Value) -> Result<Value, String> {
        let html = document.as_str().ok_or("There is no document.")?;
        Ok(json!(self.puts(phone, html, VIEW_POLICY, NOTHING)))
    }

    /// Tells `phone` the rule that its page shows views by, or hands it the check first. `found` is
    /// what the page found out about itself.
    pub(crate) fn rules(&self, phone: Key, found: &Value) -> Result<Value, String> {
        if found == "nowhere" {
            return Ok(json!({ "rule": "not_shown" }));
        }
        if found == "somewhere" {
            let policy = format!("{VIEW_POLICY}; connect-src {VIEWS_ADDRESS}");
            let id = self.puts(phone, CHECK, &policy, NOTHING);
            return Ok(json!({ "check": id }));
        }
        let said = found.get("checked").ok_or("No page finds that.")?;
        let is_held = *said == json!({ "swarmedViewListHeld": true });
        Ok(json!({ "rule": if is_held { "held" } else { "after_press" } }))
    }

    /// Hands the app out to `phone`, as what is `made_up` of the one that it asks for says.
    pub(crate) fn puts_an_app(
        &self,
        phone: Key,
        asked: &Value,
        made_up: &MadeUp,
    ) -> Result<Value, String> {
        let shown = made_up.answer("app_put", asked);
        let mut shown = shown.ok_or("No app is made up.")??;
        let policy = shown["policy"].as_str().unwrap_or_default();
        let id = self.puts(phone, APP, policy, &listed(&shown["reaches"]));
        shown["id"] = id.into();
        Ok(shown)
    }

    fn puts(&self, phone: Key, html: &str, policy: &str, list: &str) -> String {
        let id = random_id();
        let framed = format!("sandbox allow-scripts; frame-ancestors {PAGE_ADDRESS}");
        let mut shown = self.lock();
        shown.push_back(Shown {
            id: id.clone(),
            phone,
            html: html.to_owned(),
            policy: format!("{policy}; {framed}"),
            list: list.to_owned(),
        });
        let mut its_own = shown.iter().filter(|one| one.phone == phone);
        if its_own.by_ref().nth(MOST).is_some() {
            let oldest = shown.iter().position(|one| one.phone == phone);
            oldest.and_then(|oldest| shown.remove(oldest));
        }
        id
    }

    /// The document at `path`, a slash and its id, if it was handed out to `phone`.
    pub(crate) fn given(&self, phone: &Key, path: &str) -> Option<Reply> {
        let id = path.strip_prefix('/')?;
        let shown = self.lock();
        let found = shown
            .iter()
            .find(|one| one.id == id && one.phone == *phone)?;
        let html = found.html.clone().into_bytes();
        let reply = Reply::new("text/html; charset=utf-8", html)
            .with("Content-Security-Policy", &found.policy)
            .with(LIST, &found.list)
            .with("Cache-Control", "no-store");
        Some(reply)
    }

    fn lock(&self) -> MutexGuard<'_, VecDeque<Shown>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What the door to documents says that gives none.
pub(crate) fn refused(reply: Reply) -> Reply {
    reply.with(LIST, NOTHING)
}

/// The same as from a Swarmed that does not send the list yet.
pub(crate) fn without_a_list(reply: Reply) -> Reply {
    reply.without(LIST)
}

/// The list of the origins in `reaches`, each of which is an `https:` one.
fn listed(reaches: &Value) -> String {
    let reaches = reaches.as_array().into_iter().flatten();
    let entries = reaches.filter_map(Value::as_str);
    let entries: Vec<_> = entries.map(|origin| format!("\"{origin}\"")).collect();
    format!("({})", entries.join(" "))
}

/// 16 random bytes in small hexadecimal digits, as every id of a document is.
fn random_id() -> String {
    let id = SecretKey::generate().public().to_string();
    id.chars().take(32).collect()
}

/// What an app gets that called `tool`, once the user `allowed` it or did not.
pub(crate) fn called(tool: &str, allowed: bool) -> Result<Value, String> {
    if tool != TOOL {
        return Err(format!("this app may not call the tool `{tool}`"));
    }
    if !allowed {
        return Err("The user did not allow it.".to_owned());
    }
    Ok(json!({
        "content": [{ "type": "text", "text": "Measured again." }],
        "structuredContent": { "bars": [31, 34, 38, 41, 43, 42, 39] },
    }))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{MOST, Views, listed, random_id};

    const PHONE: [u8; 32] = [1; 32];
    const ANOTHER: [u8; 32] = [2; 32];

    fn put(views: &Views, phone: [u8; 32], document: &str) -> String {
        let id = views.puts_a_view(phone, &json!(document)).expect("an id");
        format!("/{}", id.as_str().expect("an id"))
    }

    #[test]
    fn a_document_is_given_to_the_phone_that_it_was_handed_to_alone() {
        let views = Views::default();
        let path = put(&views, PHONE, "one");
        assert!(views.given(&PHONE, &path).is_some());
        assert!(views.given(&ANOTHER, &path).is_none());
        assert!(views.given(&PHONE, &path[1..]).is_none());
        assert!(views.puts_a_view(PHONE, &Value::Null).is_err());
    }

    #[test]
    fn the_oldest_of_a_phone_makes_room_and_no_others() {
        let views = Views::default();
        let kept = put(&views, ANOTHER, "another's");
        let paths: Vec<_> = (0..=MOST).map(|_| put(&views, PHONE, "one")).collect();
        assert!(views.given(&PHONE, &paths[0]).is_none());
        assert!(views.given(&PHONE, &paths[1]).is_some());
        assert!(views.given(&PHONE, &paths[MOST]).is_some());
        assert!(views.given(&ANOTHER, &kept).is_some());
    }

    #[test]
    fn an_id_is_as_a_real_hosts() {
        let hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        let id = random_id();
        assert!(id.len() == 32 && id.bytes().all(hex), "{id}");
        assert_ne!(id, random_id());
    }

    #[test]
    fn a_list_names_each_origin_in_quotes() {
        assert_eq!(listed(&json!([])), "()");
        let two = json!(["https://a.example", "https://b.example"]);
        assert_eq!(listed(&two), r#"("https://a.example" "https://b.example")"#);
    }
}
