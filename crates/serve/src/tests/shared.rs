//! What both ways in share (`desk.rs`): it outlives the server for browsers, and what one device
//! was handed is no other's, whichever way in that one comes by.

use std::sync::Arc;

use serde_json::json;
use swarmed_core::{DocumentPolicy, PageFound, VIEW_CHECK, VIEW_POLICY};
use swarmed_phone::{PhoneKey, Request};
use swarmed_protocol::{PAGE_ADDRESS, VIEWS_ADDRESS};

use super::served;
use super::views::{DOCUMENT, framed};
use crate::views::{Kind, MAX_SHOWN, Place};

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

/// Every put is a new id: a page that draws one view again and again spends many.
#[test]
fn a_device_that_is_handed_many_documents_drops_its_own_oldest_and_no_others() {
    let served = served();
    let (browser, phone) = (served.paired(), served.phone());
    let of_browser = format!("/{}", served.view_put(&browser, DOCUMENT));
    let of_phone = |id: &str| served.phone_asks(&Request::view(format!("/{id}"))).status;
    let first = served.view_put(&phone, "<p>drawn again</p>");
    assert_eq!(of_phone(&first), 200);
    let mut newest = String::new();
    for _ in 0..MAX_SHOWN {
        newest = served.view_put(&phone, "<p>drawn again</p>");
    }
    assert_eq!((of_phone(&first), of_phone(&newest)), (404, 200));
    assert_eq!(served.view(&framed(&of_browser)).status, 200);

    for _ in 0..MAX_SHOWN {
        served.view_put(&browser, DOCUMENT);
    }
    assert_eq!(served.view(&framed(&of_browser)).status, 404);
    assert_eq!(of_phone(&newest), 200);
}

/// What the policy of every document ends with that a phone's page frames.
fn in_the_page() -> String {
    format!("sandbox allow-scripts; frame-ancestors {PAGE_ADDRESS}")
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
        let place = Place {
            documents: VIEWS_ADDRESS,
            page: PAGE_ADDRESS,
        };
        let reading = found.read(core, move |paired| paired.id == device, place);
        served.runtime.block_on(reading)
    };

    let sent = DocumentPolicy::of_view().and(&in_the_page());
    assert_eq!(&*sent, format!("{VIEW_POLICY}; {}", in_the_page()));
    assert_eq!(read_by(phone), Some((DOCUMENT.to_owned(), sent)));
    assert_eq!(read_by(other), None);
    // Whoever reaches the port for browsers may know the id and is still not given it.
    let answer = served.view(&framed(&format!("/{id}")));
    assert_eq!(answer.status, 404, "{answer:?}");

    served.core.pairing_revoke(phone).expect("revokes");
    assert_eq!(read_by(phone), None);
}

/// A phone is told its rule by the check too, which comes through its own door. It may ask the
/// address that its documents come from, and no other.
#[test]
fn the_check_comes_through_a_phones_door_as_its_views_do() {
    let served = served();
    let key = PhoneKey::generate().public();
    let phone = served.core.phone_app_add("Phone", &key).expect("pairs").id;
    let documents = served.desk.documents();
    let told = served.core.view_rule_elsewhere(&PageFound::Somewhere);
    let told = serde_json::to_value(told).expect("an answer");
    let handed = documents.handed(phone, Kind::Check, told);
    let handed = handed.expect("handed out");
    let id = handed["check"].as_str().expect("an id");
    let read = || {
        let own = documents.of(phone, Arc::clone(&served.core));
        served.runtime.block_on(own.read(id, PAGE_ADDRESS))
    };
    let sent = DocumentPolicy::of_check(VIEWS_ADDRESS).and(&in_the_page());
    assert_eq!(read(), Some((VIEW_CHECK.to_owned(), sent)));

    served.core.pairing_revoke(phone).expect("revokes");
    assert_eq!(read(), None);
}
