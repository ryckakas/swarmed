//! Looking names up by the app, and what iroh asks it for. The names here have no address anywhere.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use iroh::dns::{DnsError, DnsResolver};
use tokio::time::timeout;

use super::PATIENCE;
use crate::names::{LooksUp, by_app};
use crate::{Family, LookUp, Names, NotFound};

const V4: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1));
const V6: IpAddr = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1));

/// The app's side of a test: it has the same addresses for every name, and keeps what it was
/// asked.
pub(super) struct Book {
    /// None where a lookup never comes to an end.
    gives: Option<Vec<IpAddr>>,
    asked: Mutex<Vec<(String, Family)>>,
    /// Held by every lookup that goes on.
    goes_on: Arc<()>,
}

impl Book {
    pub(super) fn with(addresses: &[IpAddr]) -> Arc<Self> {
        Self::giving(Some(addresses.to_vec()))
    }

    fn giving(gives: Option<Vec<IpAddr>>) -> Arc<Self> {
        Arc::new(Self {
            gives,
            asked: Mutex::default(),
            goes_on: Arc::default(),
        })
    }

    pub(super) fn looks_up(self: &Arc<Self>) -> LooksUp {
        LooksUp::App(Arc::<Self>::clone(self))
    }

    pub(super) fn asked(&self) -> Vec<(String, Family)> {
        let asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.clone()
    }

    fn lookups_going_on(&self) -> usize {
        Arc::strong_count(&self.goes_on) - 1
    }
}

impl Names for Book {
    fn look_up(&self, name: String, family: Family) -> LookUp {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.push((name, family));
        let (gives, goes_on) = (self.gives.clone(), Arc::clone(&self.goes_on));
        Box::pin(async move {
            let found = match gives {
                Some(gives) if gives.is_empty() => Err(NotFound),
                Some(gives) => Ok(gives),
                None => std::future::pending().await,
            };
            drop(goes_on);
            found
        })
    }
}

fn resolver(book: &Arc<Book>) -> DnsResolver {
    book.looks_up().resolver()
}

async fn ipv4(resolver: &DnsResolver) -> Result<Vec<IpAddr>, DnsError> {
    let found = resolver.lookup_ipv4("relay.test", PATIENCE).await?;
    Ok(found.collect())
}

async fn ipv6(resolver: &DnsResolver) -> Result<Vec<IpAddr>, DnsError> {
    let found = resolver.lookup_ipv6("relay.test", PATIENCE).await?;
    Ok(found.collect())
}

#[tokio::test]
async fn a_name_has_the_addresses_the_app_finds_in_the_family_asked_for() {
    let book = Book::with(&[V6, V4]);
    let resolver = resolver(&book);
    assert_eq!(ipv4(&resolver).await.expect("an address"), [V4]);
    assert_eq!(ipv6(&resolver).await.expect("an address"), [V6]);
    let asked = |family| ("relay.test".to_string(), family);
    assert_eq!(book.asked(), [asked(Family::V4), asked(Family::V6)]);
}

#[tokio::test]
async fn a_lookup_without_an_address_of_the_family_has_failed() {
    let nothing = resolver(&Book::with(&[]));
    assert!(ipv4(&nothing).await.is_err());
    assert!(ipv6(&nothing).await.is_err());
    assert!(ipv4(&resolver(&Book::with(&[V6]))).await.is_err());
    assert!(ipv6(&resolver(&Book::with(&[V4]))).await.is_err());
}

#[tokio::test]
async fn texts_are_asked_of_nobody() {
    let book = Book::with(&[V4]);
    let resolver = resolver(&book);
    let texts = resolver.lookup_txt("_iroh.test", PATIENCE).await;
    assert!(texts.is_err());
    assert_eq!(book.asked(), []);
}

#[tokio::test]
async fn a_lookup_without_an_end_is_given_up_in_time() {
    let book = Book::giving(None);
    let resolver = by_app(Arc::<Book>::clone(&book), Duration::from_millis(20));
    let found = timeout(PATIENCE, ipv4(&resolver)).await;
    assert!(found.expect("our own limit").is_err());
    assert_eq!((book.asked().len(), book.lookups_going_on()), (1, 0));
}

#[tokio::test]
async fn a_lookup_nobody_waits_for_is_given_up() {
    let book = Book::giving(None);
    let resolver = resolver(&book);
    let mut lookup = Box::pin(ipv4(&resolver));
    let waited = timeout(Duration::from_millis(20), &mut lookup).await;
    assert!(waited.is_err());
    assert_eq!(book.lookups_going_on(), 1);
    drop(lookup);
    assert_eq!(book.lookups_going_on(), 0);
}

#[tokio::test]
async fn after_the_network_changed_the_same_app_is_asked() {
    let book = Book::with(&[V4]);
    let resolver = resolver(&book);
    for asked in 1..=3 {
        assert_eq!(ipv4(&resolver).await.expect("an address"), [V4]);
        assert_eq!(book.asked().len(), asked);
        resolver.reset();
        resolver.clear_cache();
    }
}
