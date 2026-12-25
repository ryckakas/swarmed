//! Voice input's recogniser: Apple's Speech framework, on the device, in a program of its own,
//! `swarmed-dictation`, which the Swarmed app carries beside its own executable and starts.
//!
//! The core says how a run goes (`crates/core/src/dictation.rs`), and what this program is asked
//! and how it answers (`child.rs` there): `swarmed-dictation [--language <id>]` listens until
//! stdin closes, printing one event a line as JSON, `ended` last, and `swarmed-dictation
//! --languages` prints the languages with a model on this Mac. This program holds only the calls
//! into the framework and the microphone, which it captures itself with `cpal` (`heard/ear.rs`);
//! the rules it hears by are the core's, and tested there.
//!
//! It is the only program built for macOS 13 (`build.rs`) and the only one that links Swift, so
//! that the app opens on older systems, where the core never starts this one. Off macOS it lists
//! no language and says `unavailable`.
//!
//! What it hears goes to its stdout, to the run that asked, and nowhere else: it logs nothing,
//! and the core discards what it prints to stderr.
//!
//! `pnpm app` builds this program once, before `tauri dev`: a change to it, or to the core's
//! `dictation/child.rs`, needs `pnpm app` started again.

// The one exception to the duplicate-version rule besides Tauri's
// (`docs/development/lints-and-ci.md`).
#![allow(
    clippy::multiple_crate_versions,
    reason = "cpal's Android backend (ndk 0.9, jni 0.22) brings thiserror 1 and a second \
              jni-sys; never built for macOS"
)]

use std::io::{self, Read, Write};

use swarmed_core::DictationEvent;
use swarmed_core::dictation_child::{Asked, Out, asked};

fn main() {
    // An error here is a pipe the parent closed: nobody is left to tell.
    serve(std::env::args().skip(1), io::stdin(), io::stdout().lock()).ok();
}

/// Serves one run, or the languages there are, as `args` ask: `input` is closed to stop the run,
/// and `output` takes one JSON line for each event, `ended` last.
fn serve(
    args: impl IntoIterator<Item = String>,
    input: impl Read + Send + 'static,
    output: impl Write,
) -> io::Result<()> {
    let mut out = Out::new(output);
    match asked(args) {
        Asked::Languages => out.languages(&heard::languages()),
        Asked::Listen(language) => {
            heard::listen(language.as_deref(), input, &mut out)?;
            out.say(&DictationEvent::Ended)
        }
    }
}

/// The recogniser: Apple's Speech framework, on the device.
#[cfg(target_os = "macos")]
mod heard;

/// Where nothing can be recognised: off a Mac.
#[cfg(not(target_os = "macos"))]
mod heard {
    use std::io::{self, Read, Write};

    use swarmed_core::DictationEvent;
    use swarmed_core::dictation_child::Out;

    pub(super) fn languages() -> Vec<String> {
        Vec::new()
    }

    pub(super) fn listen(
        _language: Option<&str>,
        input: impl Read,
        out: &mut Out<impl Write>,
    ) -> io::Result<()> {
        // Nothing listens, so there is nothing to stop.
        drop(input);
        out.say(&DictationEvent::Unavailable)
    }
}

/// On a Mac the recogniser would ask the system for permission, which no test may.
#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::*;

    #[test]
    fn off_a_mac_it_lists_no_language_and_hears_nothing() {
        let mut printed = Vec::new();
        let languages = ["--languages".to_string()];
        serve(languages, io::empty(), &mut printed).expect("serves");
        assert_eq!(String::from_utf8_lossy(&printed), "[]\n");

        let mut printed = Vec::new();
        serve(Vec::new(), io::empty(), &mut printed).expect("serves");
        assert_eq!(
            String::from_utf8_lossy(&printed),
            "{\"kind\":\"unavailable\"}\n{\"kind\":\"ended\"}\n"
        );
    }
}
