//! What crosses to Kotlin, called as Kotlin calls it: from threads that know nothing of Tokio, or
//! that have a runtime of their own.

mod calls;
mod host;
mod lookup;
mod phone;
mod push;
mod values;

use std::sync::Arc;
use std::time::Duration;

use tokio::time::{sleep, timeout};

use crate::{Engine, Family, Lookup, LookupError, Phone, PhoneKey};

/// Longer than anything here takes, so that a test that hangs fails.
const PATIENCE: Duration = Duration::from_secs(20);

fn engine() -> Arc<Engine> {
    Engine::start().expect("a runtime")
}

fn key() -> Arc<PhoneKey> {
    PhoneKey::generate().expect("random numbers")
}

fn phone(engine: &Engine) -> Arc<Phone> {
    engine.phone(&key(), "0.4.41 (tests)".into(), Arc::new(Nothing))
}

/// Finds nothing. The tests' relays are found by their address.
struct Nothing;

#[async_trait::async_trait]
impl Lookup for Nothing {
    async fn addresses(&self, _: String, _: Family) -> Result<Vec<Vec<u8>>, LookupError> {
        Err(LookupError::NotFound)
    }
}

/// What `waited` comes to, which it has to within the time.
async fn soon<T>(waited: impl Future<Output = T>) -> T {
    timeout(PATIENCE, waited).await.expect("an end")
}

/// Waits until `is` holds.
async fn until(what: &str, is: impl Fn() -> bool) {
    let holds = async {
        while !is() {
            sleep(Duration::from_millis(5)).await;
        }
    };
    assert!(timeout(PATIENCE, holds).await.is_ok(), "never: {what}");
}
