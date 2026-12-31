//! Swarmed's server for a browser on another device, on the same tailnet (#714): the window's
//! UI, its commands by the names `ui/src/api/tauri.ts` sends, the core's events, and agents'
//! views and MCP apps, over HTTP/1.1 from one core.
//!
//! - **Its own crate**, so the core still links no server. Two front ends run it
//!   ([`follow_remote`]): the app, with the UI's files as its webview has them, and the command
//!   line's `swarmed serve`, for a machine with no window, with a copy built into the command
//!   (`crates/cli/build.rs`). Either serves only while it keeps house, so beside the app,
//!   `serve` waits and takes over once the app quits. The crate is published beside the core,
//!   since the command on crates.io depends on it.
//! - **Off by default, the house's alone.** It serves only while the user turned
//!   `remote_access` on and this process keeps house (`presence.rs`): one server per data
//!   directory, and an agent started from a paired browser is never "elsewhere" for the window
//!   (`claim_run`). It listens on what `Core::remote_addresses` gives, loopback and the Mac's
//!   Tailscale address, never every interface. It looks again every [`LOOK_EVERY`] and at a
//!   configuration event: saving the settings publishes none, and the Tailscale address and
//!   the house change by themselves. Whether it listens goes to `remote_listening_set`, and
//!   why it could not to `remote_problem_set`, which the status shows.
//! - **Shells behind a setting of their own** (`remote_shell`), off by default and the user's
//!   alone: the session's terminal, Claude Code opened in one and its screens, interactive
//!   helpers' terminals, the task's browser and its Android emulator are served only while it
//!   is on too (`table.rs`'s `SHELL`). Each look reads it with `remote_access`, from the same
//!   settings, and hands it to the server listening, even when where it listens stays the
//!   same: the server lists, runs and streams them by it, and a change ends every event stream
//!   open, so that each browser reads what is served again (`server.rs`).
//! - **Pictures to the device that shows them, and nothing cast for nobody** (`watched.rs`):
//!   a browser's or an emulator's picture goes only to a device that showed that task's pane,
//!   and what a device showed is hidden once its last event stream ends, once shells are no
//!   longer served, or once the server stops.
//! - **The protocol** (`server.rs`): `GET /` and every other path is a file of the UI, from
//!   [`Assets`]; `POST /api/pair` redeems a pairing code for a device token (`pair.rs`);
//!   `GET /api` lists what is served, the views port as `views`, the largest body a call may
//!   have as `max_body_bytes`, the one place that limit is told, the fingerprint of the UI's
//!   files as `ui`, and the name of this run as `run`; `POST /api/call/<command>` runs one
//!   (`table.rs`); `POST /api/press` says what came of a press; and `GET /api/events` streams
//!   the events as lines of JSON (`events.rs`).
//! - **A press is done only once** (`presses.rs`, #855): a call that names itself, with
//!   `Swarmed-Press` and the `run`, starts nothing when it comes again, and can be asked after
//!   once a link was lost.
//! - **Smaller over a slow network** (`compress.rs`, #845): the UI's files and the answers to
//!   calls go in gzip to a request that takes it; the events never do, as each line has to
//!   leave at once.
//! - **An open page knows when its host has a newer UI** (#846): a page stays open for days
//!   while Swarmed updates, so it compares the `ui` it was first told with the one it is told
//!   at each new link to the events. [`Assets::fingerprint`] says where the value comes from.
//! - **Agents' HTML on a port of its own** (`views.rs`): the next after the UI's
//!   (`remote_views_port`), on the same addresses, both listened on or neither. `GET /<id>`
//!   there is a view or an MCP app that `view_put` or `app_put` handed out under that random
//!   id, sandboxed into an opaque origin of its own by its policy header, for the UI's page
//!   alone to frame; nothing else is served there.
//! - **Refused before anything else** (`guard.rs`): a `Host` the server does not listen on
//!   (DNS rebinding), anywhere; on the API, a foreign `Origin` and a cross-site fetch too; on
//!   the views port, a fetch that is not for a frame of the UI's page. The UI's files are
//!   anyone's who reaches the server, so that a pairing link opens from a mail.
//! - **The token is the only credential**, in the `Authorization` header of every request but
//!   pairing, never a cookie: a cookie would be sent to every port of the host, the views port
//!   among them. It is checked at each request with
//!   `Core::paired_device`, so a device revoked anywhere is refused from its next request on,
//!   and the views handed out to it are no longer served. An event stream ends at once when it
//!   is revoked here, and at its next ping when it is revoked by another Swarmed on the data.
//! - **What stays on the Mac** (`kept.rs`): Claude Code's screens, while `remote_shell` is
//!   off, and an environment's variable values, always, are blanked before they leave.
//! - **The phone app has a way in of its own beside this one** (`phone/`, #857): over iroh, from
//!   any network, with a setting, a pairing and tests of its own. [`follow_remote`] runs both, and
//!   makes what they share once for both (`desk.rs`).
//! - **A Mac is kept awake from here,** for the phone app (#862), for as long as Swarmed runs, or
//!   while there is work and for an hour after, since this looks at the settings, the house and the
//!   paired devices anyway: a third loop, with the same looks. What it does, and whether, is the
//!   core's to say (`Core::keep_awake_look`). It is a task of its own, which goes on for as long as
//!   the core is there, however the ways in end.
//! - **What waits is told to a phone whose app is closed or locked** (`push/`, #874), through
//!   Google's push service: a fourth loop, for as long as the ways in are looked at. The core
//!   decides whether anything is sent, and by default nothing is.
//! - **What passes is the user's alone.** A paired device is the user's eyes; the server is
//!   not: it logs nothing of what passes through it, no request or answer body and no token.

mod caller;
mod compress;
mod desk;
mod events;
mod files;
mod guard;
mod kept;
mod ordered;
mod pair;
mod phone;
mod presses;
mod push;
mod server;
mod table;
#[cfg(test)]
mod tests;
mod views;
mod watched;

use std::net::SocketAddr;
use std::sync::{Arc, Weak};
use std::time::Duration;

use swarmed_core::agent::AgentEvent;
use swarmed_core::{Core, SessionEvent};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::{Interval, MissedTickBehavior};

use crate::desk::Desk;
use crate::phone::Ways;
use crate::server::Listening;

/// How often the server looks at whether it should serve, and where.
pub const LOOK_EVERY: Duration = Duration::from_secs(2);

/// The file of the UI that holds its fingerprint, written by `vite.config.ts`.
const FINGERPRINT: &str = "fingerprint.txt";

/// The UI's files, served to the browser: the app's own, as its webview is, or the copy
/// `swarmed serve` carries, built into the command from `ui/dist`.
pub trait Assets: Send + Sync {
    /// The file at `path`, without its leading `/` (`index.html` for the root), with its MIME
    /// type; none for a path that has no file. The app answers such a path with its root page.
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)>;

    /// The fingerprint of these files, or none when they came without one.
    ///
    /// A SHA-256 over every file's name and content, as 64 lowercase hex characters: the same
    /// for the same `ui/dist` in the app and in `swarmed serve`, and another once any file of it
    /// changed. The build works it out (`ui/src/fingerprint.ts`) and leaves it beside the files,
    /// since the files as [`Assets::get`] returns them cannot tell: Tauri rewrites the root page
    /// as it embeds it, so the app would never agree with `swarmed serve`.
    ///
    /// Anything else in that file's place is none: a build without the UI has no such file, and
    /// the app then answers with its root page.
    fn fingerprint(&self) -> Option<String> {
        let (bytes, _) = self.get(FINGERPRINT)?;
        let said = String::from_utf8(bytes).ok()?;
        let hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        (said.len() == 64 && said.bytes().all(hex)).then_some(said)
    }
}

/// What the server should serve, as last looked at, while it should.
#[derive(Debug)]
struct Wanted {
    /// The addresses to listen on.
    addresses: Vec<SocketAddr>,
    /// Whether terminals, Claude Code's screens and the tasks' browsers and emulators are
    /// served too (`remote_shell`).
    shell: bool,
}

/// What the server should be doing, as last looked at.
#[derive(Debug)]
enum Serving {
    /// Remote access is off, or another process keeps house.
    Off,
    /// Listening. Wanted but not listening, as when another program holds a port, counts as
    /// off: listening is tried again at the next look.
    On(Listening),
}

/// Serves remote access while the user has it on and this process keeps house.
///
/// It follows for as long as the core is there: starts, stops, and listens elsewhere as the
/// settings, the house and the Tailscale address change. Beside the server for browsers it keeps
/// the way in for the phone app, while the user has that on too (`phone/`), and the Mac awake where
/// they asked for that. And it sends phones whose app is closed or locked their notices (`push/`).
pub async fn follow_remote(core: Weak<Core>, assets: Arc<dyn Assets>) {
    follow_both(core, assets, Ways::default()).await;
}

/// The two ways in, side by side: neither waits for the other or ends it. What they share is made
/// here, once, and what it remembers is looked after for as long. So are the pushes to phones that are
/// in by neither.
///
/// What keeps the Mac awake is started here too, and does not end with them.
async fn follow_both(core: Weak<Core>, assets: Arc<dyn Assets>, ways: Ways) {
    // A task of its own, let go of. Among those below, a panic in any of them would end it while
    // the core lives on, and then no setting turned off and no phone revoked would let the Mac
    // sleep again. Nor is it ended with them on purpose: a look under way could start what keeps
    // the Mac awake after that, with nobody left to end it. It ends by itself once the core has
    // gone.
    drop(tokio::spawn(keep_awake(Weak::clone(&core))));
    let pushes = push::follow(Weak::clone(&core), ways.pushes.clone());
    let desk = Arc::new(Desk::new(core, assets));
    // On the heap: opening the endpoint makes it larger than all the others together.
    let phones = Box::pin(phone::follow(Arc::clone(&desk), ways));
    tokio::join!(
        follow_browsers(Arc::clone(&desk)),
        phones,
        pushes,
        desk::forget(&desk)
    );
}

/// Has the core look, as often as the ways in are looked at, at whether the Mac is to be kept
/// awake, for as long as the core is there.
async fn keep_awake(core: Weak<Core>) {
    let Some(mut heard) = core.upgrade().map(|core| core.subscribe()) else {
        return;
    };
    let mut looks = tokio::time::interval(LOOK_EVERY);
    looks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    while next_look(&mut looks, &mut heard, may_change_serving).await {
        let Some(core) = core.upgrade() else {
            break;
        };
        // One that failed is made up for by the next.
        let looked = tokio::task::spawn_blocking(move || core.keep_awake_look());
        looked.await.ok();
    }
}

/// The server for browsers, while it is wanted.
async fn follow_browsers(desk: Arc<Desk>) {
    let Some(mut heard) = desk.core().upgrade().map(|core| core.subscribe()) else {
        return;
    };
    let mut looks = tokio::time::interval(LOOK_EVERY);
    looks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut serving = Serving::Off;
    while next_look(&mut looks, &mut heard, may_change_serving).await {
        let Some(strong) = desk.core().upgrade() else {
            break;
        };
        let wanted = tokio::task::spawn_blocking(move || wanted(&strong))
            .await
            .unwrap_or_default();
        serving = moved(serving, wanted, &desk).await;
    }
    if let Serving::On(listening) = serving {
        listening.stop().await;
    }
}

/// Waits for the next look: the next tick, or an event that `matters`. Says `false` once the core
/// has gone.
async fn next_look(
    looks: &mut Interval,
    heard: &mut Receiver<SessionEvent>,
    matters: fn(&SessionEvent) -> bool,
) -> bool {
    loop {
        let event = tokio::select! {
            _ = looks.tick() => return true,
            event = heard.recv() => event,
        };
        match event {
            Ok(event) if !matters(&event) => {}
            Err(RecvError::Closed) => return false,
            Ok(_) | Err(RecvError::Lagged(_)) => return true,
        }
    }
}

/// Whether `event` could change whether or where the server listens: a configuration changed,
/// here or in another process, or the tree, which a process taking the house says.
fn may_change_serving(event: &SessionEvent) -> bool {
    matches!(
        event.event,
        AgentEvent::ConfigChanged { .. } | AgentEvent::TreeChanged
    )
}

/// What to serve now, or nothing: the addresses, and whether shells are served too, from the
/// same settings. Blocks while Tailscale is asked, at most once a minute (`remote_access.rs`).
fn wanted(core: &Core) -> Option<Wanted> {
    let settings = core.settings().ok()?;
    (settings.remote_access && core.house_here()).then(|| Wanted {
        addresses: core.remote_addresses(settings.remote_port),
        shell: settings.remote_shell,
    })
}

/// Goes from `serving` to what is `wanted`, saying through the core why it could not. Still
/// listening where it did, it is told whether shells are served all the same.
async fn moved(serving: Serving, wanted: Option<Wanted>, desk: &Arc<Desk>) -> Serving {
    let core = desk.core();
    let Some(wanted) = wanted else {
        stopped(serving).await;
        said(core, false, None);
        return Serving::Off;
    };
    if let Serving::On(listening) = &serving
        && listening.addresses() == wanted.addresses.as_slice()
    {
        listening.shells_served(wanted.shell);
        return serving;
    }
    // Its addresses are let go of before they are listened on again.
    stopped(serving).await;
    match Listening::start(desk, &wanted.addresses, wanted.shell) {
        Ok(listening) => {
            said(core, true, None);
            Serving::On(listening)
        }
        Err(problem) => {
            said(core, false, Some(problem));
            Serving::Off
        }
    }
}

/// Stops listening, if it was.
async fn stopped(serving: Serving) {
    if let Serving::On(listening) = serving {
        listening.stop().await;
    }
}

/// Tells the core whether the server listens, and why it could not.
fn said(core: &Weak<Core>, listening: bool, problem: Option<String>) {
    if let Some(core) = core.upgrade() {
        core.remote_listening_set(listening);
        core.remote_problem_set(problem);
    }
}
