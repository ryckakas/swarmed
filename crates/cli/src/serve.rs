//! `swarmed serve`: remote access with no app open, for a machine with no window (#714).
//!
//! It serves what the app serves to a paired browser (`swarmed-serve`), and runs the house's
//! followers the app runs, in the foreground until Ctrl-C or, on Unix, SIGTERM. In order:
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
//! - **A front end that stays, without a window** (`Core::arrive_without_window`): first on the
//!   data, it keeps house; beside an app that keeps house, it waits, serves nothing and takes
//!   the house once the app quits. It shows no notices, so an app that keeps house beside it
//!   shows those of its agents.
//! - **What the app spawns, minus the window's own**: the session tools, `follow_others`, the
//!   house's followers (continuations, schedules, watches, pull requests, putting away, the
//!   tasks' browsers and devices), the server, and Remote Control resumed. No inbox, Dock,
//!   updates, notifications, menus, or terminal and browser forwarding.
//! - **It says how it stands** each time that changes, looking every [`LOOK_EVERY`]: serving
//!   and where, another Swarmed keeping house, or the setting off, then any problem as the
//!   status says it. The first look waits one [`LOOK_EVERY`], so that the server has tried to
//!   listen. Nothing of what passes through the server is printed, as it logs nothing.
//! - **Ending** leaves as the app does (`Core::leave`): every stack, browser and device if this
//!   process kept house, otherwise only what it started.

use std::io::IsTerminal;
use std::sync::Arc;

use anyhow::{Result, bail};
use swarmed_core::agent::Auth;
use swarmed_core::{
    Core, RemoteStatus, Settings, follow_browsers, follow_devices, follow_others, follow_pulls,
    follow_put_away, follow_resets, follow_schedules, follow_watches,
};
use swarmed_serve::{Assets, LOOK_EVERY, follow_remote};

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

/// Serves remote access until Ctrl-C or SIGTERM, keeping house when this process is first.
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
    serve_until(core, Arc::new(EmbeddedUi), ended(), say).await
}

/// Whether the window's files were built into this command.
fn has_ui() -> bool {
    FILES.iter().any(|(path, _)| *path == INDEX)
}

/// Serves until `stop` is done, telling how it stands with `tell`, then leaves.
async fn serve_until(
    core: Arc<Core>,
    assets: Arc<dyn Assets>,
    stop: impl Future<Output = ()>,
    tell: impl Fn(&str),
) -> Result<()> {
    switched_on(&core, &tell)?;
    core.arrive_without_window()?;
    // Bound before any session starts and is given its helper environment.
    if let Err(error) = core.serve_session_tools() {
        aside(&format!("Could not start session tools: {error}"));
    }
    spawn_followers(&core, assets);
    told_until(&core, stop, &tell).await;
    core.leave().await;
    Ok(())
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
    let mut last = Vec::new();
    loop {
        tokio::select! {
            () = &mut stop => return,
            _ = looks.tick() => {}
        }
        // Blocks while Tailscale is asked.
        let reading = Arc::clone(core);
        let Ok(status) = tokio::task::spawn_blocking(move || reading.remote_status()).await else {
            continue;
        };
        let said = standing(&status);
        if said == last {
            continue;
        }
        for line in &said {
            tell(line);
        }
        last = said;
    }
}

/// How remote access stands, in lines for the user: serving, another Swarmed serving, or off;
/// then the problem, if there is one.
fn standing(status: &RemoteStatus) -> Vec<String> {
    let state = if !status.on {
        OFF.to_string()
    } else if status.elsewhere {
        ELSEWHERE.to_string()
    } else {
        let views = status
            .views_port
            .map_or_else(String::new, |port| format!(" (views on port {port})"));
        format!(
            "Serving remote access on {}{views}. Pair a browser with swarmed device pair. \
             Ctrl-C ends it.",
            status.addresses.join(", ")
        )
    };
    std::iter::once(state)
        .chain(status.problem.clone())
        .collect()
}

/// Done at Ctrl-C, or on Unix at SIGTERM, as launchd and systemd stop a service.
async fn ended() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminated) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = terminated.recv() => {}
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
