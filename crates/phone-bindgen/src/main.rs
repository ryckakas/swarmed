//! UniFFI's generator, which writes the Kotlin code the phone app calls `crates/phone-ffi` by.
//!
//! It is a crate of its own so that `Cargo.lock` pins it at the version of the scaffolding, which it
//! has to match, and so that nothing of it gets into the app.

fn main() {
    uniffi::uniffi_bindgen_main();
}
