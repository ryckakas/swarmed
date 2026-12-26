//! That a panic in here leaves nothing on the process's output, where Android's log would find it.
//!
//! A test of its own, since the crate's own tests have to say why they fail.

use std::env;
use std::process::Command;

use swarmed_phone_ffi::{Broken, Engine, Trial};

/// Set for the process that panics.
const PANICS: &str = "SWARMED_PHONE_FFI_PANICS";

#[tokio::test]
async fn a_panic_prints_nothing() {
    if env::var_os(PANICS).is_some() {
        // Only here: once it has started, the asserts below would fail without a word.
        let engine = Engine::start().expect("a runtime");
        let broken = engine.tries(Trial::Panics).await;
        assert!(matches!(broken, Err(Broken::Broke { .. })), "{broken:?}");
        return;
    }
    let itself = env::current_exe().expect("this program");
    let panics = Command::new(itself)
        .args(["--exact", "a_panic_prints_nothing", "--nocapture"])
        .env(PANICS, "1")
        .output()
        .expect("it runs");
    let printed = [panics.stdout, panics.stderr].concat();
    let printed = String::from_utf8_lossy(&printed);
    assert!(panics.status.success(), "{printed}");
    assert!(printed.contains("1 passed"), "{printed}");
    for word in ["panicked", "must not leave", "calls.rs"] {
        assert!(!printed.contains(word), "{printed}");
    }
}
