//! What both ways in share (`desk.rs`): it outlives the server for browsers, and what one device
//! was handed is no other's, whichever way in that one comes by.

use std::sync::Arc;

use serde_json::json;
use swarmed_core::VIEW_POLICY;
use swarmed_phone::PhoneKey;
use swarmed_protocol::PAGE_ADDRESS;

use super::served;
use super::views::{DOCUMENT, framed};
use crate::views::Kind;

#[test]
fn what_a_browser_was_handed_is_there_still_once_the_server_listens_anew() {
    let mut served = served();
    let token = served.paired();
    let path = format!("/{}", served.view_put(&token, DOCUMENT));
    let before = served.address;
    served.moves();
    assert_ne!(served.address, before);
    let answer = served.view(&framed(&path));
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(answer.body, DOCUMENT.as_bytes());
    // Under the policy of the server that is there now.
    let policy = answer.header("Content-Security-Policy").expect("a policy");
    let ui = format!("frame-ancestors http://{}", served.address);
    assert!(policy.ends_with(&ui), "{policy}");
}

#[test]
fn a_document_handed_to_a_phone_is_that_phones_alone() {
    let served = served();
    let paired = |name: &str| {
        let key = PhoneKey::generate().public();
        served.core.phone_app_add(name, &key).expect("pairs").id
    };
    let (phone, other) = (paired("Phone"), paired("Another"));
    let documents = served.desk.documents();
    let core_id = json!(served.core.view_put(DOCUMENT.to_owned()));
    let id = documents.handed(phone, Kind::View, core_id);
    let id = id.expect("handed out").as_str().expect("an id").to_owned();
    let read_by = |device: i64| {
        let found = documents.found(&id).expect("is kept");
        let core = Arc::clone(&served.core);
        let reading = found.read(core, move |paired| paired.id == device, PAGE_ADDRESS);
        served.runtime.block_on(reading)
    };

    let policy = format!("{VIEW_POLICY}; sandbox allow-scripts; frame-ancestors {PAGE_ADDRESS}");
    assert_eq!(read_by(phone), Some((DOCUMENT.to_owned(), policy)));
    assert_eq!(read_by(other), None);
    // Whoever reaches the port for browsers may know the id and is still not given it.
    let answer = served.view(&framed(&format!("/{id}")));
    assert_eq!(answer.status, 404, "{answer:?}");

    served.core.pairing_revoke(phone).expect("revokes");
    assert_eq!(read_by(phone), None);
}
