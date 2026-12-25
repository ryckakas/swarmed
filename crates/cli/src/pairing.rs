//! `swarmed device`: the browsers on other devices paired with Swarmed for remote access
//! (`pairing.rs` and `remote_access.rs` in the core). Not `swarmed task device`, a task's iOS
//! Simulator or Android emulator.
//!
//! `pair` prints a one-time code, valid for five minutes, the address a phone on the tailnet
//! opens to redeem it and that address's QR code, drawn with half blocks: two rows of modules
//! to a line, black on white with a quiet zone around it when printed to a terminal, whatever
//! its colours, so that a camera reads it. Then what stands in the way: remote access off, no
//! Tailscale, or no Swarmed open to serve it, the app or `swarmed serve` (only the one that
//! keeps house serves).
//! `list` prints one line per device, tab-separated: id, name, when it was paired and when it
//! was last seen. `revoke` takes a device's id: its token is unknown from its next request on.
//!
//! Only the user pairs and revokes: both are refused in an agent's shell, a session's, where
//! `SWARMED_SESSION` is set, or a chat's, which gets `SWARMED_BROWSER`. A device paired by an
//! agent would answer that agent's own permission requests. Listing still works there.
//! `swarmed serve` is refused there the same way ([`by_the_user_here`]).

use std::io::IsTerminal;

use anyhow::{Result, bail};
use clap::Subcommand;
use jiff::tz::TimeZone;
use swarmed_core::{CODE_LIFETIME, Core, PairedDevice, RemoteStatus, SESSION_ENV, TailscaleState};

use crate::limits::{ago, seconds_now};
use crate::say;
use crate::times::local;

#[derive(Debug, Subcommand)]
pub(crate) enum DeviceCommand {
    /// Make a one-time code that pairs a browser on another device, valid for five minutes:
    /// printed with the address to open on a phone on your tailnet, and its QR code.
    Pair,
    /// List the paired devices: id, name, when each was paired and when it was last seen.
    List,
    /// Revoke a paired device, by the id `swarmed device list` shows: its browser can reach
    /// Swarmed no more.
    Revoke { id: i64 },
}

/// The address of the task's browser that every session's agent is given, a chat's too
/// (`browser/agents.rs` in the core).
const BROWSER_ENV: &str = "SWARMED_BROWSER";

/// How many modules of light a QR code needs around it to be read.
const QUIET_ZONE: usize = 4;

/// What only the user does here, said when it is refused in an agent's shell.
const PAIRS: &str = "pairs and revokes devices";

/// Black on white, from the 256 colours, which a terminal's theme leaves as they are.
const BLACK_ON_WHITE: &str = "\x1b[38;5;16;48;5;231m";
const PLAIN: &str = "\x1b[0m";

/// Refuses what only the user does, `doing` (such as "pairs and revokes devices"), when this
/// runs in an agent's shell, by the variables Swarmed gives one.
pub(crate) fn by_the_user_here(doing: &str) -> Result<()> {
    let variable = |name| std::env::var(name).ok();
    by_the_user(
        doing,
        variable(SESSION_ENV).as_deref(),
        variable(BROWSER_ENV).as_deref(),
    )
}

/// Refuses what only the user does, `doing`, in an agent's shell: that of session `session`,
/// or one given the task's browser at `browser`, as a chat's agent is with no session
/// variable.
fn by_the_user(doing: &str, session: Option<&str>, browser: Option<&str>) -> Result<()> {
    let shell = match (set(session), set(browser)) {
        (Some(session), _) => format!("session {session}'s shell ({SESSION_ENV} is set)"),
        (None, Some(_)) => format!("an agent's shell ({BROWSER_ENV} is set)"),
        (None, None) => return Ok(()),
    };
    bail!(
        "only the user {doing}, and this runs in {shell}: a paired device reads every \
         conversation and answers permission requests. Do it in Settings, or in a terminal of \
         your own"
    )
}

/// `value`, unless it is missing or blank.
fn set(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

/// The lines of a QR code given as rows of `'1'` (dark) and `'0'` (light), two rows to a line
/// in half blocks, with `quiet` modules of light around it: `█` both dark, `▀` the top one,
/// `▄` the bottom one, a space neither.
fn half_blocks(rows: &[String], quiet: usize) -> Vec<String> {
    let width = rows.first().map_or(0, String::len) + 2 * quiet;
    let light = "0".repeat(width);
    let padded: Vec<String> = std::iter::repeat_n(light.clone(), quiet)
        .chain(rows.iter().map(|row| {
            let margin = "0".repeat(quiet);
            format!("{margin}{row}{margin}")
        }))
        .chain(std::iter::repeat_n(light.clone(), quiet))
        .collect();
    padded
        .chunks(2)
        .map(|pair| {
            let row = |at: usize| pair.get(at).map_or(light.as_bytes(), String::as_bytes);
            let (top, bottom) = (row(0), row(1));
            top.iter()
                .zip(bottom)
                .map(|(top, bottom)| match (top, bottom) {
                    (b'1', b'1') => '█',
                    (b'1', _) => '▀',
                    (_, b'1') => '▄',
                    _ => ' ',
                })
                .collect()
        })
        .collect()
}

/// Prints a pairing code, its address and QR code, then what stands in the way of its use.
fn pair(core: &Core) -> Result<()> {
    let start = core.pairing_start()?;
    let minutes = CODE_LIFETIME / 60;
    say(&format!(
        "Code: {}\t(valid for {minutes} minutes, once)",
        start.code
    ));
    if let Some(url) = &start.url {
        say(&format!("Open on your phone: {url}"));
        // Black on white whatever the terminal's colours, and nothing but text down a pipe.
        let (before, after) = if std::io::stdout().is_terminal() {
            (BLACK_ON_WHITE, PLAIN)
        } else {
            ("", "")
        };
        for line in half_blocks(&start.qr, QUIET_ZONE) {
            say(&format!("{before}{line}{after}"));
        }
    }
    for note in in_the_way(&core.remote_status()) {
        say(&note);
    }
    Ok(())
}

/// What stands in the way of a code being used, as `status` tells it, one line each; where it
/// listens when nothing does.
fn in_the_way(status: &RemoteStatus) -> Vec<String> {
    let mut notes = Vec::new();
    match status.tailscale {
        TailscaleState::Found => {}
        TailscaleState::NotRunning => notes.push(
            "Tailscale is not running, so no other device can reach this Mac: start it, or \
             type the code in a browser on this Mac"
                .to_string(),
        ),
        TailscaleState::NoCommand => notes.push(
            "Tailscale is not found (no `tailscale` command, no Tailscale app), so no other \
             device can reach this Mac: install it, or type the code in a browser on this Mac"
                .to_string(),
        ),
    }
    let addresses = status.addresses.join(", ");
    if !status.on {
        notes.push(format!(
            "Remote access is off: turn it on in Settings, or run swarmed serve, before the \
             code is used. It will listen on {addresses}"
        ));
    } else if status.elsewhere {
        notes.push(format!("Listening on {addresses}"));
    } else {
        notes.push(format!(
            "No Swarmed is open to serve remote access: open the app, or run swarmed serve, \
             before the code is used. It will listen on {addresses}"
        ));
    }
    notes.extend(status.problem.clone());
    notes
}

/// One device's line: id, name, when paired, when last seen.
fn line(device: &PairedDevice, now: i64) -> String {
    let seen = device.last_seen_at.map_or_else(
        || "never seen".to_string(),
        |at| format!("seen {}", ago(at, now)),
    );
    format!(
        "{}\t{}\tpaired {}\t{seen}",
        device.id,
        crate::printable(&device.name),
        local(device.paired_at, TimeZone::system())
    )
}

pub(crate) fn run(core: &Core, command: &DeviceCommand) -> Result<()> {
    if !matches!(command, DeviceCommand::List) {
        by_the_user_here(PAIRS)?;
    }
    match command {
        DeviceCommand::Pair => pair(core),
        DeviceCommand::List => {
            let now = seconds_now();
            for device in core.paired_devices()? {
                say(&line(&device, now));
            }
            Ok(())
        }
        DeviceCommand::Revoke { id } => {
            core.pairing_revoke(*id)?;
            say("revoked");
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use swarmed_core::DeviceKind;

    use super::*;

    #[test]
    fn two_rows_of_modules_make_one_line_of_half_blocks() {
        let rows = ["10", "11", "01"].map(String::from);
        // An odd number of rows: the last line's bottom half is light.
        assert_eq!(half_blocks(&rows, 0), ["█▄", " ▀"]);
        // A row of light above shifts which rows share a line.
        let quiet = half_blocks(&rows, 1);
        assert_eq!(quiet, [" ▄  ", " ▀█ ", "    "]);
        assert_eq!(half_blocks(&[], 0), Vec::<String>::new());
    }

    #[test]
    fn what_stands_in_the_way_is_said() {
        let status = RemoteStatus {
            on: false,
            port: 24_287,
            views_port: Some(24_288),
            addresses: vec!["http://127.0.0.1:24287".to_string()],
            tailscale: TailscaleState::NoCommand,
            elsewhere: false,
            problem: None,
        };
        let said = in_the_way(&status).join("\n");
        assert!(said.contains("Tailscale is not found"), "{said}");
        assert!(said.contains("Remote access is off"), "{said}");
        assert!(said.contains("or run swarmed serve"), "{said}");
        assert!(said.contains("http://127.0.0.1:24287"), "{said}");
        let served = RemoteStatus {
            on: true,
            tailscale: TailscaleState::Found,
            elsewhere: true,
            problem: Some("port 24287 is taken".to_string()),
            ..status.clone()
        };
        assert_eq!(
            in_the_way(&served),
            ["Listening on http://127.0.0.1:24287", "port 24287 is taken"]
        );
        let unserved = RemoteStatus {
            on: true,
            tailscale: TailscaleState::NotRunning,
            ..status
        };
        let said = in_the_way(&unserved).join("\n");
        assert!(said.contains("Tailscale is not running"), "{said}");
        assert!(said.contains("No Swarmed is open"), "{said}");
        assert!(said.contains("run swarmed serve"), "{said}");
    }

    #[test]
    fn only_the_user_pairs_and_revokes() {
        assert!(by_the_user(PAIRS, None, None).is_ok());
        assert!(by_the_user(PAIRS, Some(" "), Some("")).is_ok());
        let said = by_the_user(PAIRS, Some("42"), None)
            .expect_err("refused")
            .to_string();
        assert!(said.contains("session 42's shell"), "{said}");
        assert!(
            said.starts_with("only the user pairs and revokes devices"),
            "{said}"
        );
        let said = by_the_user("serves remote access", None, Some("http://127.0.0.1:9222"))
            .expect_err("refused")
            .to_string();
        assert!(said.contains(BROWSER_ENV), "{said}");
        assert!(
            said.starts_with("only the user serves remote access"),
            "{said}"
        );
    }

    #[test]
    fn a_line_says_when_a_device_was_last_seen() {
        let device = PairedDevice {
            id: 7,
            name: "Phone\u{1b}]0;x\u{7}".to_string(),
            kind: DeviceKind::Browser,
            paired_at: 1_000,
            last_seen_at: None,
        };
        let said = line(&device, 2_000);
        assert!(said.starts_with("7\tPhone]0;x\tpaired "), "{said}");
        assert!(said.ends_with("\tnever seen"), "{said}");
        let seen = PairedDevice {
            last_seen_at: Some(1_000),
            ..device
        };
        assert!(line(&seen, 1_000 + 3 * 60).ends_with("\tseen 3m ago"));
    }
}
