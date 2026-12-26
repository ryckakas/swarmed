//! What the phone app's Kotlin part calls: `crates/phone` through UniFFI (#863), and nothing else.

uniffi::setup_scaffolding!();

/// The version of this crate, which is Swarmed's.
#[uniffi::export]
#[must_use]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").into()
}

/// The same, as a call that is waited for.
#[uniffi::export]
pub async fn version_later() -> String {
    std::future::ready(version()).await
}
