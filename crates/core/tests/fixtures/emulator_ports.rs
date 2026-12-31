//! The lock on the ports emulators start on, for the tests that take real ones: the range is the
//! whole computer's, and so shared by runs of the tests side by side, as in two worktrees.
//!
//! Three places take it, each by this file: the core's device tests (`integration/devices.rs`) and
//! the app's (`crates/app/src/tests.rs`) while a stand-in emulator starts, and the tests of the look
//! at the ports (`src/devices/android/ports.rs`).

use std::fs::File;

/// The lock, for the caller to take. It is held until the file is closed.
pub(crate) fn lock_file() -> File {
    let path = std::env::temp_dir().join("swarmed-tests-emulator-ports.lock");
    // To lock it, reading is enough. Where the users of a computer share the folder, as on Linux,
    // the file may be another's, which cannot be opened for writing.
    File::open(&path)
        .or_else(|_| File::create(&path))
        .expect("opens the lock")
}
