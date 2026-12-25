//! The fingerprint of the UI's files, which an open page knows a newer UI by (#846).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};

use super::client::Asked;
use super::{INDEX, Served, served, served_with};
use crate::{Assets, FINGERPRINT};

/// Two values a build could have written.
const ONE: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const ANOTHER: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

/// The UI's files with this fingerprint among them, counting how often it is read.
struct Built {
    fingerprint: Vec<u8>,
    read: AtomicUsize,
}

impl Built {
    fn with(fingerprint: impl Into<Vec<u8>>) -> Arc<Self> {
        Arc::new(Self {
            fingerprint: fingerprint.into(),
            read: AtomicUsize::new(0),
        })
    }
}

impl Assets for Built {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        if path != FINGERPRINT {
            return super::Files.get(path);
        }
        self.read.fetch_add(1, Ordering::SeqCst);
        Some((self.fingerprint.clone(), "text/plain".to_owned()))
    }
}

/// The `ui` that `GET /api` lists, which must be there, if only as `null`.
fn listed(served: &Served) -> Value {
    let token = served.paired();
    let listing = served.send(&Asked::new("GET", "/api").token(&token));
    assert_eq!(listing.status, 200, "{listing:?}");
    let listing = listing.json();
    let ui = listing.get("ui");
    ui.unwrap_or_else(|| panic!("no `ui`: {listing}")).clone()
}

#[test]
fn the_same_files_are_listed_alike_by_two_servers_and_changed_ones_apart() {
    let one = served_with(Built::with(ONE));
    let alike = served_with(Built::with(ONE));
    let changed = served_with(Built::with(ANOTHER));
    assert_eq!(listed(&one), ONE);
    assert_eq!(listed(&alike), ONE);
    assert_eq!(listed(&changed), ANOTHER);
}

#[test]
fn the_file_is_read_as_the_server_starts_and_never_for_a_listing() {
    let built = Built::with(ONE);
    let assets: Arc<dyn Assets> = Arc::<Built>::clone(&built);
    let served = served_with(assets);
    assert_eq!(built.read.load(Ordering::SeqCst), 1);
    assert_eq!(listed(&served), ONE);
    assert_eq!(listed(&served), ONE);
    assert_eq!(built.read.load(Ordering::SeqCst), 1);
    // To a browser it is a file like any other.
    let file = served.send(&Asked::new("GET", "/fingerprint.txt"));
    assert_eq!((file.status, file.body.as_slice()), (200, ONE.as_bytes()));
}

#[test]
fn files_without_a_fingerprint_are_listed_with_none() {
    assert_eq!(listed(&served()), json!(null));
    // As the app answers a file it does not have: with its root page.
    assert_eq!(listed(&served_with(Built::with(INDEX))), json!(null));
}

#[test]
fn only_64_lowercase_hex_characters_are_a_fingerprint() {
    let said = |fingerprint: &[u8]| Built::with(fingerprint).fingerprint();
    assert_eq!(said(ONE.as_bytes()).as_deref(), Some(ONE));
    let refused = [
        String::new(),
        ONE[1..].to_owned(),
        format!("{ONE}0"),
        format!("{ONE}\n"),
        ONE.to_uppercase(),
        ONE.replace('0', "g"),
        // 64 bytes, but not 64 characters.
        "é".repeat(32),
    ];
    for wrong in refused {
        assert_eq!(said(wrong.as_bytes()), None, "{wrong:?}");
    }
    assert_eq!(said(&[0xff; 64]), None);
}
