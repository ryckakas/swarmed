//! Builds the recogniser for macOS 13, the oldest the Speech framework's Swift bridge runs on.
//!
//! The bridge, the `speech` crate's, is Swift built for macOS 13 that uses Swift concurrency.
//! Linked for an older macOS, as Rust links by default, a program looks for
//! `libswift_Concurrency` through `@rpath`, finds none and stops as it starts; linked for macOS
//! 13, it takes the system's. Only this program is built so, through the deployment target its
//! compiler is given here: the app, built for the oldest macOS that `tauri.conf.json` names, and the
//! command, which keeps Rust's default, run on older systems, where the core never starts this one.

use std::io::{self, Write};

/// The oldest macOS this program runs on. The core starts it on no older one (`OLDEST_MACOS` in
/// `crates/core/src/dictation.rs`).
const OLDEST_MACOS: &str = "13.0";

fn main() -> io::Result<()> {
    let mut cargo = io::stdout().lock();
    writeln!(cargo, "cargo::rerun-if-changed=build.rs")?;
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        writeln!(
            cargo,
            "cargo::rustc-env=MACOSX_DEPLOYMENT_TARGET={OLDEST_MACOS}"
        )?;
    }
    Ok(())
}
