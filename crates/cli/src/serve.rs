//! `swarmed serve`: remote access with no app open, for a machine with no window (#714).
//!
//! It serves what the app serves to a paired browser (`swarmed-serve`), and runs the house's
//! followers the app runs, in the foreground until Ctrl-C or, on Unix, SIGTERM or SIGHUP. In
//! order:
//!
//! - **Refused in an agent's shell**, as pairing is (`pairing.rs`): a paired device reads every
//!   conversation and answers permission requests.
//! - **Refused without the window's files.** They are built into the command
//!   (`build.rs`) only inside the repository, after `pnpm build`, as a release's command is
//!   built: a `swarmed` from `cargo install` has none, and says how to get one that has.
//! - **The `PATH` of the user's shell** is learned when standard input is not a terminal, as
//!   when launchd, systemd or `ssh host cmd` starts it: a bare `PATH` would reach the agents
//!   it starts.
//! - **The setting stays the one switch.** `remote_access` is turned on, and said so, if it was
//!   off. Turned off anywhere afterwards, nothing is served until it is on again, and `serve`
//!   says so; it stays on after `serve` ends.
//! - **A front end that stays, without a window** (`Core::set_stays`, in `main.rs`, and
//!   `Core::arrive_without_window`): first on the data, it keeps house; beside an app that
//!   keeps house, it waits, serves nothing and takes the house once the app quits. A session
//!   it runs may start a task. It shows no notices, so an app that keeps house beside it shows
//!   those of its agents, and starts no interactive helper, having no window to show its
//!   terminal in.
//! - **What the app spawns, minus the window's own**: the session tools, `follow_others`, the
//!   house's followers (continuations, schedules, watches, pull requests, putting away, the
//!   tasks' browsers and devices), the server, and Remote Control resumed. No inbox, Dock,
//!   updates, notifications, menus, or terminal and browser forwarding.
//! - **It says how it stands** each time that changes, looking every [`LOOK_EVERY`]: serving
//!   and where once the server listens (`Core::remote_serving`), with whether terminals,
//!   Claude Code's screens, the tasks' browsers and their emulators are served too
//!   (`remote_shell`) and how to change that; on but not served when it could not listen,
//!   another Swarmed keeping house, or the setting off; then any problem as the status says
//!   it. Nothing is said while the server has yet to try. Nothing of what passes through the
//!   server is printed, as it logs nothing. `remote_shell` is the user's alone, in Settings or
//!   in `settings.toml`: `serve` neither turns it on nor has a flag for it.
//! - **The phone app's way in** is told of in a line of its own, and only while the user has
//!   turned the phone app on: the relay phones find this host at, or since when none answers and
//!   why. Neither the host ID nor an address of this machine is in it.
//! - **Ending** leaves as the app does (`Core::leave`): every stack, browser and device if this
//!   process kept house, otherwise only what it started. SIGHUP ends it too, so closing its
//!   terminal or ssh session leaves cleanly, and `nohup` does not keep it: to run it in the
//!   background, launchd, systemd, tmux or screen does. A second Ctrl-C, SIGTERM or SIGHUP
//!   while it leaves ends the process at once.

use std::io::IsTerminal;
use std::sync::Arc;

use anyhow::{Result, bail};
use swarmed_core::agent::Auth;
use swarmed_core::{
    Core, PhoneConnection, RemoteServing, RemoteStatus, Settings, follow_browsers, follow_devices,
    follow_others, follow_pulls, follow_put_away, follow_resets, follow_schedules, follow_watches,
};
use swarmed_serve::{Assets, LOOK_EVERY, follow_remote};
use tokio::time::MissedTickBehavior;

use crate::phone_pairing::no_way_in;
use crate::{aside, pairing, say};

// The window's files, as `build.rs` found them in `ui/dist`: `static FILES`, sorted by path.
include!(concat!(env!("OUT_DIR"), "/ui.rs"));

/// The UI's root page, without which nothing can be served.
const INDEX: &str = "index.html";

/// Said by a `swarmed` built without the window's files.
const NO_UI: &str = "This swarmed was built without the window's files (ui/dist), as cargo \
                     install builds it: install Swarmed's release, or build it from the \
                     repository after pnpm build.";

/// Said when `serve` turned remote access on.
const SWITCHED_ON: &str = "Remote access was off: it is on now. Turn it off in Settings → \
                           Remote access, or with remote_access = false in settings.toml.";

/// Said while another Swarmed keeps house, and serves.
const ELSEWHERE: &str = "Another Swarmed keeps house on this data and serves in this one's \
                         place; this one takes over once it quits.";

/// Said while the setting is off.
const OFF: &str = "Remote access is off: serving nothing until it is on again.";

/// Said while serving with `remote_shell` on.
const SHELL_SERVED: &str = "Terminals, Claude Code's screens, the tasks' browsers and their \
                            emulators are served to paired browsers too: a paired device can \
                            type into a shell here. Turn that off in Settings → Remote access, \
                            or with remote_shell = false in settings.toml.";

/// Said while serving with `remote_shell` off.
const SHELL_KEPT: &str = "Terminals, Claude Code's screens, the tasks' browsers and their \
                          emulators stay on this machine. Serve them to paired browsers too in \
                          Settings → Remote access, or with remote_shell = true in \
                          settings.toml.";

/// Said while the setting is on and this Swarmed keeps house, but the server could not listen.
const NOT_SERVED: &str = "Remote access is on, but nothing is served: listening is tried again \
                          every few seconds.";

/// Said while the phone app is on and its way in is closed, since nobody needs it.
const NO_PHONE: &str = "The phone app is on. Its way in is closed until a phone is paired or a \
                        pairing code waits.";

/// Said while the way in for phones is being opened.
const PHONES_SOON: &str = "The way in for the phone app is being opened: it connects to a relay.";

/// Said once it is told to end, as it leaves.
const LEAVING: &str = "Ending: stopping what this Swarmed runs. A second Ctrl-C ends it at once.";

/// Said when a second signal ended it before it had left.
const CUT: &str = "Ended at once, without waiting: a stack, browser or device being stopped \
                   may still run.";

/// How serving ended.
#[derive(Debug, PartialEq, Eq)]
enum Ended {
    /// It left as the app does.
    Left,
    /// A second signal came while it left.
    Cut,
}

/// Serves remote access until Ctrl-C, SIGTERM or SIGHUP, keeping house when this process is
/// first.
pub(crate) async fn run(core: Arc<Core>) -> Result<()> {
    pairing::by_the_user_here("serves remote access")?;
    if !has_ui() {
        bail!(NO_UI);
    }
    // Started by launchd, systemd or `ssh host cmd`, it has a bare `PATH`; from a terminal,
    // that terminal's.
    if !std::io::stdin().is_terminal() {
        swarmed_core::learn_shell_path();
    }
    if serve_until(core, Arc::new(EmbeddedUi), ended, say).await? == Ended::Cut {
        aside(CUT);
        cut_short();
    }
    Ok(())
}

/// Ends the process now. Returning would wait: the runtime waits for blocking work still
/// going as it is dropped, such as a stack being stopped.
#[expect(
    clippy::exit,
    reason = "a second signal asks to end at once, without what is left of leaving"
)]
fn cut_short() -> ! {
    std::process::exit(1)
}

/// Whether the window's files were built into this command: a root page with something in it,
/// not the empty one a build without the UI is given to compile
/// (`docs/development/commands.md`).
fn has_ui() -> bool {
    FILES
        .iter()
        .any(|(path, bytes)| *path == INDEX && !bytes.is_empty())
}

/// Serves until the first of `ending()` is done, telling how it stands with `tell`, then
/// leaves, unless the next is done first.
async fn serve_until<F: Future<Output = ()>>(
    core: Arc<Core>,
    assets: Arc<dyn Assets>,
    ending: impl Fn() -> F,
    tell: impl Fn(&str),
) -> Result<Ended> {
    switched_on(&core, &tell)?;
    core.arrive_without_window()?;
    // Bound before any session starts and is given its helper environment.
    if let Err(error) = core.serve_session_tools() {
        aside(&format!("Could not start session tools: {error}"));
    }
    spawn_followers(&core, assets);
    told_until(&core, ending(), &tell).await;
    tell(LEAVING);
    // An ending that has come already cuts it short before anything is stopped.
    tokio::select! {
        biased;
        () = ending() => Ok(Ended::Cut),
        () = core.leave() => Ok(Ended::Left),
    }
}

/// Turns remote access on if it is off, and says so.
fn switched_on(core: &Core, tell: &impl Fn(&str)) -> Result<()> {
    let settings = core.settings()?;
    if settings.remote_access {
        return Ok(());
    }
    core.set_settings(&Settings {
        remote_access: true,
        ..settings
    })?;
    tell(SWITCHED_ON);
    Ok(())
}

/// Spawns what the app spawns as it starts, minus what only a window has.
fn spawn_followers(core: &Arc<Core>, assets: Arc<dyn Assets>) {
    // Said in the locks of the agents it starts from here on, before anything is spawned that
    // could start one.
    drop(tokio::spawn(follow_others(Arc::clone(core))));
    drop(tokio::spawn(follow_resets(Arc::downgrade(core))));
    drop(tokio::spawn(follow_schedules(Arc::downgrade(core))));
    drop(tokio::spawn(follow_watches(Arc::downgrade(core))));
    drop(tokio::spawn(follow_pulls(Arc::downgrade(core))));
    drop(tokio::spawn(follow_put_away(Arc::downgrade(core))));
    drop(tokio::spawn(follow_browsers(Arc::downgrade(core))));
    drop(tokio::spawn(follow_devices(Arc::downgrade(core))));
    drop(tokio::spawn(follow_remote(Arc::downgrade(core), assets)));
    let resuming = Arc::clone(core);
    drop(tokio::spawn(async move {
        resuming.remote_controls_resume(&Auth::default()).ok();
    }));
}

/// Tells how remote access stands each time that changes, until `stop` is done.
async fn told_until(core: &Arc<Core>, stop: impl Future<Output = ()>, tell: &impl Fn(&str)) {
    let mut stop = std::pin::pin!(stop);
    let first = tokio::time::Instant::now() + LOOK_EVERY;
    let mut looks = tokio::time::interval_at(first, LOOK_EVERY);
    // A look that waited on Tailscale is not made up for by looks at once.
    looks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let (mut last, mut last_of_phones) = (Vec::new(), Vec::new());
    loop {
        tokio::select! {
            () = &mut stop => return,
            _ = looks.tick() => {}
        }
        // Blocks while Tailscale is asked.
        let reading = Arc::clone(core);
        let look = move || {
            let status = reading.remote_status();
            let phones = phones(&reading, &status);
            (status, phones)
        };
        let Ok((status, phones)) = tokio::task::spawn_blocking(look).await else {
            continue;
        };
        // Settings that cannot be read count as off, as they do for remote access.
        let shell = core.settings().is_ok_and(|settings| settings.remote_shell);
        let said = standing(&status, core.remote_serving(), shell);
        if !said.is_empty() {
            tell_anew(said, &mut last, tell);
        }
        tell_anew(phones.into_iter().collect(), &mut last_of_phones, tell);
    }
}

/// Tells `said`, unless it is what was told `last`.
fn tell_anew(said: Vec<String>, last: &mut Vec<String>, tell: &impl Fn(&str)) {
    if said == *last {
        return;
    }
    for line in &said {
        tell(line);
    }
    *last = said;
}

/// How remote access stands, in lines for the user: serving, with whether `shell` serves
/// terminals and the tasks' browsers too, on but not served, another Swarmed serving, or off;
/// then the problem, if there is one. Nothing while the server, which `serving` says of, has
/// yet to try.
fn standing(status: &RemoteStatus, serving: RemoteServing, shell: bool) -> Vec<String> {
    let state = if !status.on {
        vec![OFF.to_string()]
    } else if status.elsewhere {
        vec![ELSEWHERE.to_string()]
    } else {
        match serving {
            RemoteServing::Listening => vec![served_at(status), shells(shell).to_string()],
            RemoteServing::CouldNot => vec![NOT_SERVED.to_string()],
            RemoteServing::Idle => return Vec::new(),
        }
    };
    state.into_iter().chain(status.problem.clone()).collect()
}

/// How the way in for phones stands, in a line for the user. None while the phone app is off, or
/// while this Swarmed answers no phone for a reason that is said of remote access already.
fn phones(core: &Core, status: &RemoteStatus) -> Option<String> {
    let on = core.settings().is_ok_and(|settings| settings.remote_phone);
    if !on || !status.on || status.elsewhere {
        return None;
    }
    let stands = core.phone_connection();
    // Off, it may also be about to open.
    let closed =
        stands == PhoneConnection::Off && matches!(core.phone_endpoint_wanted(), Ok(false));
    Some(if closed {
        NO_PHONE.to_string()
    } else {
        phones_way_in(&stands)
    })
}

/// How the way in for phones stands, while it is wanted.
fn phones_way_in(stands: &PhoneConnection) -> String {
    if let PhoneConnection::Relay { relay } = stands {
        return format!("Phones reach this Mac from any network, by the relay {relay}");
    }
    no_way_in(stands).unwrap_or_else(|| PHONES_SOON.to_string())
}

/// Whether terminals and the tasks' browsers are served too, and how to change that.
const fn shells(served: bool) -> &'static str {
    if served { SHELL_SERVED } else { SHELL_KEPT }
}

/// Where remote access is served, and how to pair a browser.
fn served_at(status: &RemoteStatus) -> String {
    let views = status
        .views_port
        .map_or_else(String::new, |port| format!(" (views on port {port})"));
    format!(
        "Serving remote access on {}{views}. Pair a browser with swarmed device pair. Ctrl-C \
         ends it.",
        status.addresses.join(", ")
    )
}

/// Done at Ctrl-C, or on Unix at SIGTERM, as launchd and systemd stop a service, or SIGHUP, as
/// a terminal or ssh session that closes sends.
pub(crate) async fn ended() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let terminated = signal(SignalKind::terminate());
        if let (Ok(mut terminated), Ok(mut hung_up)) = (terminated, signal(SignalKind::hangup())) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = terminated.recv() => {}
                _ = hung_up.recv() => {}
            }
            return;
        }
    }
    tokio::signal::ctrl_c().await.ok();
}

/// The window's files built into the command.
struct EmbeddedUi;

impl Assets for EmbeddedUi {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        let at = FILES.binary_search_by(|(name, _)| (*name).cmp(path)).ok()?;
        let (_, bytes) = FILES.get(at)?;
        Some((bytes.to_vec(), mime_of(path).to_string()))
    }
}

/// The MIME type a file of the UI is served as, by its extension. Any other is
/// `application/octet-stream`, which the server sends with `nosniff`.
fn mime_of(path: &str) -> &'static str {
    let extension = path
        .rsplit_once('.')
        .map_or_else(String::new, |(_, extension)| extension.to_ascii_lowercase());
    match extension.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests;
