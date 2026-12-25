//! Pairs with a Swarmed as the phone app does: a test program for a person, against their own
//! Swarmed and over the relays it really uses.
//!
//! ```sh
//! cargo run -p swarmed-phone --example pair
//! ```
//!
//! It asks for the text under the QR code on standard input. It takes no argument, since a shell
//! keeps those in its history. The key it pairs is made as it starts and is written nowhere: once
//! it ends, nothing can reach the host with it, and the device is only left to be revoked.
//!
//! Not with `--all-features`: with `loopback` on, a code's relays are taken only if they are on
//! this computer.

use std::error::Error;
use std::io::{BufRead, Write, stderr, stdin, stdout};
use std::process::ExitCode;
use std::time::Instant;

use swarmed_phone::{BadCode, Code, Pair, Phone, PhoneKey};

/// What the host calls this program in its question and in its list of devices.
const NAME: &str = "Test program for pairing";

fn main() -> ExitCode {
    let done = asked_for_code().and_then(|code| {
        let paired = pairs(&code);
        // Also after an error: the host's user may have said yes all the same.
        say(&format!(
            "The key made for this is forgotten now. If `swarmed device list` has \"{NAME}\" in \
             it, revoke it with `swarmed device revoke <id>`."
        ))?;
        paired
    });
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Nobody is left to tell if this cannot be written either.
            let _written = writeln!(stderr(), "It failed: {error}.");
            ExitCode::FAILURE
        }
    }
}

/// Reads the code, which a terminal may have broken into several lines, up to where it is whole.
fn asked_for_code() -> Result<Code, Box<dyn Error>> {
    say("Paste the text under the QR code, SWARMED1-..., and press Enter:")?;
    let mut text = String::new();
    for line in stdin().lock().lines() {
        let line = line?;
        text.push_str(&line);
        match Code::read(&text) {
            Ok(code) => return Ok(code),
            // More of it may follow, but not after an empty line.
            Err(BadCode::NotOne) if !line.trim().is_empty() => {}
            Err(bad) => return Err(bad.into()),
        }
    }
    Err(BadCode::NotOne.into())
}

#[tokio::main]
async fn pairs(code: &Code) -> Result<(), Box<dyn Error>> {
    let phone = Phone::new(PhoneKey::generate(), env!("CARGO_PKG_VERSION"));
    let paired = pairs_with(&phone, code).await;
    phone.close().await;
    paired
}

async fn pairs_with(phone: &Phone, code: &Code) -> Result<(), Box<dyn Error>> {
    say("Calling the host...")?;
    let start = Instant::now();
    if let Pair::Asked(pairing) = phone.pair(code, NAME).await? {
        say(&format!(
            "{} answered after {:.1} s. The number is:\n\n    {}\n\n\
             Say yes there only if it shows the same.",
            pairing.host_name(),
            start.elapsed().as_secs_f32(),
            pairing.number()
        ))?;
        pairing.answered().await?;
    }
    say("Paired. Calling again, as the app does from now on...")?;
    let start = Instant::now();
    let link = phone.reach(code.host()).await?;
    say(&format!(
        "In after {:.1} s: the host runs Swarmed {}.",
        start.elapsed().as_secs_f32(),
        link.welcome().version
    ))
}

fn say(text: &str) -> Result<(), Box<dyn Error>> {
    writeln!(stdout(), "{text}")?;
    Ok(())
}
