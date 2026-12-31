//! What stands in for the Mac that these tests run on, so that none of them asks the real one whether
//! somebody sits there: a program in place of `ioreg`, that says what the test has it say.

use std::path::PathBuf;
use std::time::Duration;

use swarmed_core::Core;

use crate::common::{Fixture, executable};

/// Longer than a script takes on a busy machine: the whole suite runs at once.
const LONG: Duration = Duration::from_secs(60);

/// Prints what is in the file for what it is asked, and only if it is asked as the real one has to be.
const PRINTS: &str = "echo \"$*\" >> calls\n\
    case \"$*\" in\n\
    '-w0 -d1 -n Root') cat root ;;\n\
    '-w0 -rd1 -c IOHIDSystem') cat input ;;\n\
    *) exit 64 ;;\n\
    esac";

/// The Mac of a fixture, which all cores on its data ask.
pub(super) struct Mac(PathBuf);

impl Mac {
    pub(super) fn of(fx: &Fixture) -> Self {
        Self(fx.paths.data_dir.join("mac"))
    }

    /// Has `core` ask this one, at which nobody is unless a test says so.
    pub(super) fn asked_by(&self, core: &mut Core) {
        if !self.0.exists() {
            std::fs::create_dir_all(&self.0).expect("test setup");
            self.nobody();
            self.runs("ioreg", PRINTS);
        }
        core.set_ioreg_program(self.0.join("ioreg"), LONG);
    }

    /// Has `core` ask a program that runs `script` instead, for `within` at most.
    pub(super) fn asked_through(&self, core: &mut Core, script: &str, within: Duration) {
        self.runs("another", script);
        core.set_ioreg_program(self.0.join("another"), within);
    }

    fn runs(&self, name: &str, script: &str) {
        let script = format!("#!/bin/sh\ncd '{}' || exit 1\n{script}\n", self.0.display());
        executable(&self.0.join(name), &script);
    }

    /// From now on nobody has touched it for this many seconds, and it is `locked` or not.
    pub(super) fn untouched(&self, seconds: u64, locked: bool) {
        let nanos = seconds * 1_000_000_000;
        let locked = if locked { "Yes" } else { "No" };
        for (name, line) in [
            ("input", format!("      \"HIDIdleTime\" = {nanos}\n")),
            ("root", format!("      \"IOConsoleLocked\" = {locked}\n")),
        ] {
            std::fs::write(self.0.join(name), line).expect("writes");
        }
    }

    /// Where a script that it is asked through has the file called `name`.
    pub(super) fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Somebody uses it.
    pub(super) fn somebody(&self) {
        self.untouched(0, false);
    }

    /// Nobody has for a day.
    pub(super) fn nobody(&self) {
        self.untouched(24 * 60 * 60, false);
    }

    /// How often the program was started so far.
    pub(super) fn calls(&self) -> usize {
        let calls = std::fs::read_to_string(self.0.join("calls"));
        calls.unwrap_or_default().lines().count()
    }
}
