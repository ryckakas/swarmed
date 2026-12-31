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
//! was last seen, or how it is connected for a phone app that is. That comes from the store, since
//! the Swarmed the phone is connected to is another process. Only once a phone app is among them,
//! each line goes on with which kind it is, and that of a phone app that has connected since with its
//! version and what has to be updated. Last is how its notices stand, if it gets any or did.
//! `revoke` takes a device's id, of either kind: its token or key is unknown from its next
//! request on.
//!
//! `pair --app` pairs the phone app, which is not released (`phone_pairing.rs`). No help names it.
//!
//! Only the user pairs and revokes: both are refused in an agent's shell, a session's, where
//! `SWARMED_SESSION` is set, or a chat's, which gets `SWARMED_BROWSER`. A device paired by an
//! agent would answer that agent's own permission requests. Listing still works there.
//! `swarmed serve` is refused there the same way ([`by_the_user_here`]).

use std::io::IsTerminal;

use anyhow::{Result, bail};
use clap::Subcommand;
use jiff::tz::TimeZone;
use swarmed_core::{
    CODE_LIFETIME, Core, DeviceKind, PairedDevice, PhoneAppMark, RemoteStatus, SESSION_ENV,
    TailscaleState, phone_words,
};

use crate::limits::{ago, seconds_now};
use crate::times::local;
use crate::{phone_pairing, say};

#[derive(Debug, Subcommand)]
pub(crate) enum DeviceCommand {
    /// Make a one-time code that pairs a browser on another device, valid for five minutes:
    /// printed with the address to open on a phone on your tailnet, and its QR code.
    Pair {
        /// Pair the phone app instead, which is not released.
        #[arg(long, hide = true)]
        app: bool,
    },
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
pub(crate) const QUIET_ZONE: usize = 4;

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

/// The lines that draw a QR code given as [`half_blocks`] takes one, light around it included:
/// `coloured` black on white, whatever a terminal's colours, or else nothing but text, as down a
/// pipe.
pub(crate) fn qr_lines(rows: &[String], coloured: bool) -> Vec<String> {
    let (before, after) = if coloured {
        (BLACK_ON_WHITE, PLAIN)
    } else {
        ("", "")
    };
    half_blocks(rows, QUIET_ZONE)
        .into_iter()
        .map(|line| format!("{before}{line}{after}"))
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
        for line in qr_lines(&start.qr, std::io::stdout().is_terminal()) {
            say(&line);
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

/// One device's line: id, name, when paired, when last seen or how it is connected.
fn line(device: &PairedDevice, now: i64) -> String {
    let seen = match (device.connected, device.last_seen_at) {
        (Some(way), _) => phone_words::connected(way).to_string(),
        (None, Some(at)) => format!("seen {}", ago(at, now)),
        (None, None) => "never seen".to_string(),
    };
    format!(
        "{}\t{}\tpaired {}\t{seen}",
        device.id,
        crate::printable(&device.name),
        local(device.paired_at, TimeZone::system())
    )
}

/// What a phone app's line ends with: what it is, its version, what has to be updated, and how its
/// notices stand. The two that it has to say itself are left out until it has, and the last where
/// there is nothing to say of it.
fn phone_app(device: &PairedDevice) -> String {
    let mut fields = vec!["phone app".to_string()];
    if let Some(app) = &device.app {
        fields.push(match app.version.as_str() {
            "" => "no version".to_string(),
            version => crate::printable(version),
        });
        fields.extend(app.mark.map(|mark| to_update(mark, device)));
    }
    fields.extend(
        device
            .push
            .map(|push| phone_words::notices(push).to_string()),
    );
    fields.join("\t")
}

/// What has to be updated by `mark`, and that this was so when `device` was last heard, unless it is
/// connected now.
fn to_update(mark: PhoneAppMark, device: &PairedDevice) -> String {
    let said = phone_words::to_update(mark);
    match device.connected {
        Some(_) => said.to_string(),
        None => format!("{said} {}", phone_words::when_last_heard(mark)),
    }
}

/// The lines of `devices`. Which kind each is, and what comes after it, is there only where one is a
/// phone app, so that nobody else's list changes.
fn listed(devices: &[PairedDevice], now: i64) -> Vec<String> {
    let kinds = devices
        .iter()
        .any(|device| device.kind == DeviceKind::PhoneApp);
    let listed = |device: &PairedDevice| {
        let line = line(device, now);
        match (kinds, device.kind) {
            (false, _) => line,
            (true, DeviceKind::Browser) => format!("{line}\tbrowser"),
            (true, DeviceKind::PhoneApp) => format!("{line}\t{}", phone_app(device)),
        }
    };
    devices.iter().map(listed).collect()
}

pub(crate) async fn run(core: &Core, command: &DeviceCommand) -> Result<()> {
    run_by(core, command, by_the_user_here(PAIRS)).await
}

/// Does `command`, which only the user may, unless it is the list: `by_the_user` says whether it is
/// they who ask.
async fn run_by(core: &Core, command: &DeviceCommand, by_the_user: Result<()>) -> Result<()> {
    if !matches!(command, DeviceCommand::List) {
        by_the_user?;
    }
    match command {
        DeviceCommand::Pair { app: false } => pair(core),
        DeviceCommand::Pair { app: true } => phone_pairing::run(core).await,
        DeviceCommand::List => {
            for line in listed(&core.paired_devices()?, seconds_now()) {
                say(&line);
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
    use clap::CommandFactory;
    use swarmed_core::{PhoneAppSaid, PhonePush, PhoneWay};
    use tempfile::TempDir;

    use super::*;
    use crate::testing::core_on;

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
            connected: None,
            app: None,
            push: None,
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

    #[test]
    fn the_list_says_which_kind_each_is_only_once_a_phone_app_is_on_it() {
        let device = |id, kind| PairedDevice {
            id,
            name: "Pixel".to_string(),
            kind,
            paired_at: 1_000,
            last_seen_at: None,
            connected: None,
            app: None,
            push: None,
        };
        let browser = || device(3, DeviceKind::Browser);
        let alone = listed(&[browser()], 2_000);
        assert_eq!(alone, [line(&browser(), 2_000)]);
        let both = listed(&[browser(), device(4, DeviceKind::PhoneApp)], 2_000);
        assert_eq!(both[0], format!("{}\tbrowser", alone[0]));
        assert!(both[1].starts_with("4\tPixel\t"), "{both:?}");
        assert!(both[1].ends_with("\tnever seen\tphone app"), "{both:?}");
        assert_eq!(listed(&[], 2_000), Vec::<String>::new());
    }

    /// The phone is connected to one Swarmed, and the command runs in another on the same data.
    #[test]
    fn the_list_says_how_a_phone_is_connected_in_place_of_when_it_was_seen() {
        let dir = TempDir::new().expect("temp dir");
        let (host, core) = (core_on(dir.path()), core_on(dir.path()));
        let start = host.pairing_start().expect("starts");
        host.pairing_redeem(&start.code, "Laptop").expect("pairs");
        host.phone_app_add("Pixel", &[1; 32]).expect("pairs");
        let under = host.phone_host_key_or_new().expect("has one");
        let list = || listed(&core.paired_devices().expect("lists"), seconds_now());
        let away = list();
        assert!(away[1].ends_with("\tnever seen\tphone app"), "{away:?}");
        for (way, said) in [
            (PhoneWay::Relay, "Connected through a relay"),
            (PhoneWay::Direct, "Connected directly"),
        ] {
            host.phone_app_connected(&under, &[1; 32], way)
                .expect("notes");
            // Nothing else of either line is another.
            let phone = away[1].replace("never seen", said);
            assert_eq!(list(), [away[0].clone(), phone]);
        }
        host.phone_app_disconnected(&under, &[1; 32])
            .expect("notes");
        let after = list();
        assert!(after[1].contains("\tseen "), "{after:?}");
        assert!(!after[1].contains("Connected"), "{after:?}");
    }

    #[test]
    fn a_phone_apps_line_ends_with_its_version_and_what_has_to_be_updated() {
        let phone = |said: Option<(&str, Option<PhoneAppMark>)>, connected| PairedDevice {
            id: 4,
            name: "Pixel".to_string(),
            kind: DeviceKind::PhoneApp,
            paired_at: 1_000,
            last_seen_at: None,
            connected,
            app: said.map(|(version, mark)| PhoneAppSaid {
                version: version.to_string(),
                mark,
            }),
            push: None,
        };
        let ends = |device: PairedDevice| {
            let listed = listed(std::slice::from_ref(&device), 2_000);
            let before = format!("{}\t", line(&device, 2_000));
            listed[0]
                .strip_prefix(&before)
                .expect("begins as ever")
                .to_string()
        };
        assert_eq!(ends(phone(None, None)), "phone app");
        assert_eq!(
            ends(phone(Some(("0.4.41", None)), None)),
            "phone app\t0.4.41"
        );
        assert_eq!(ends(phone(Some(("", None)), None)), "phone app\tno version");
        let behind = Some(("0.4.41", Some(PhoneAppMark::AppBehind)));
        let said = "phone app\t0.4.41\tWorks now, but will stop working with a later update of \
                    Swarmed. Install a newer phone app on it in time.";
        assert_eq!(ends(phone(behind, Some(PhoneWay::Direct))), said);
        assert_eq!(
            ends(phone(behind, None)),
            format!("{said} As of its last connection.")
        );
        let too_old = Some(("0.4.41", Some(PhoneAppMark::AppTooOld)));
        assert_eq!(
            ends(phone(too_old, None)),
            "phone app\t0.4.41\tToo old for this Swarmed, so it cannot connect. Install a newer \
             phone app on it. As of its last try to connect."
        );
        // How its notices stand comes after that, also for one that has not said what it is.
        let with = |push, device| PairedDevice {
            push: Some(push),
            ..device
        };
        assert_eq!(
            ends(with(PhonePush::On, phone(None, None))),
            "phone app\tNotices on"
        );
        assert_eq!(
            ends(with(PhonePush::Lost, phone(behind, Some(PhoneWay::Direct)))),
            format!("{said}\tNotices stopped: open the app on this phone once")
        );
        assert_eq!(
            ends(with(PhonePush::UnusableKey, phone(None, None))),
            "phone app\tNotices stopped: phone-push.key cannot be used. Delete it in the data \
             directory, then open the app on this phone once"
        );
    }

    #[tokio::test]
    async fn revoke_takes_a_browser_and_a_phone_app() {
        let dir = TempDir::new().expect("temp dir");
        let core = core_on(dir.path());
        let start = core.pairing_start().expect("starts");
        let (_token, browser) = core.pairing_redeem(&start.code, "Laptop").expect("pairs");
        let phone = core.phone_app_add("Pixel", &[1; 32]).expect("pairs");
        let revoke = async |id| run_by(&core, &DeviceCommand::Revoke { id }, Ok(())).await;
        let left = || core.paired_devices().expect("lists");
        revoke(browser.id).await.expect("revokes");
        assert_eq!(left(), std::slice::from_ref(&phone));
        revoke(phone.id).await.expect("revokes");
        assert_eq!(left(), []);
        assert!(revoke(phone.id).await.is_err());
    }

    /// Sees that pairing the phone app is refused in the shell of an agent with these variables, and
    /// that nothing is changed.
    async fn pairs_no_phone(session: Option<&str>, browser: Option<&str>) {
        let dir = TempDir::new().expect("temp dir");
        let core = core_on(dir.path());
        let pair = DeviceCommand::Pair { app: true };
        let refused = run_by(&core, &pair, by_the_user(PAIRS, session, browser)).await;
        let said = refused.expect_err("refused").to_string();
        assert!(said.starts_with("only the user pairs"), "{said}");
        assert!(!core.settings().expect("reads").remote_phone);
        // A pairing makes the host key first of all.
        assert_eq!(core.phone_host_key().expect("reads"), None);
    }

    #[tokio::test]
    async fn an_agents_shell_pairs_no_phone_and_changes_nothing() {
        pairs_no_phone(Some("42"), None).await;
        pairs_no_phone(None, Some("http://127.0.0.1:9222")).await;
    }

    /// The help of `command` and of every one below it, short and long.
    fn helps(command: &mut clap::Command) -> Vec<String> {
        let own = [command.render_help(), command.render_long_help()];
        let mut all: Vec<String> = own.iter().map(ToString::to_string).collect();
        for below in command.get_subcommands_mut() {
            all.extend(helps(below));
        }
        all
    }

    #[test]
    fn no_help_names_pairing_the_phone_app() {
        let mut command = crate::Cli::command();
        command.build();
        let helps = helps(&mut command);
        let of_pair = |help: &&String| help.contains("Usage: swarmed device pair");
        assert_eq!(helps.iter().filter(of_pair).count(), 2);
        for help in &helps {
            let mut words = help.split(|c: char| c != '-' && !c.is_alphanumeric());
            assert!(words.all(|word| word != "--app"), "{help}");
            assert!(!help.to_lowercase().contains("phone app"), "{help}");
        }
    }
}
