//! `GET /api/events`: the core's events, as the app passes them to its windows, streamed to a
//! browser elsewhere as lines of JSON (`application/x-ndjson`), one object a line:
//!
//! - `{"session": SessionEvent}` for every event the core publishes (`Core::subscribe`);
//! - `{"lagged": true}` when the browser fell so far behind that events were dropped, so that it
//!   reads everything again, as the app's window does on `session-events-lagged`;
//! - `{"hook": {project, task, line}}` for each line a task's hook printed as it was made
//!   (`table.rs`);
//! - `{"ping": <ms since 1970>}` at once and every [`PING_EVERY`], so that a link gone dead is
//!   noticed on both ends.
//!
//! And only while the user has `remote_shell` on, as the app emits them to its windows:
//!
//! - `{"terminal": TerminalOutput}` for what a session's terminal prints
//!   (`Core::subscribe_terminals`);
//! - `{"claude_terminal": TerminalOutput}` for what Claude Code opened in a terminal, or an
//!   interactive helper, prints (`Core::subscribe_claude_terminals`);
//! - `{"browser": BrowserEvent}` for what the tasks' browsers show (`Core::subscribe_browsers`);
//! - `{"device": DeviceEvent}` for what the Device panes say (`Core::subscribe_devices`).
//!
//! **A picture goes only to the device that shows it** ([`wanted`]): a browser's or a device's
//! `frame` only for a task whose pane this stream's device showed (`watched.rs`), so a phone
//! that only reads a conversation is sent none; every other line of theirs goes to every
//! stream. The stream is counted for its device while it is open, and its device's panes are
//! hidden once its last has ended.
//!
//! **A picture waits for nothing.** A `frame` is sent only when no line waits for the browser
//! before it, and is otherwise dropped ([`sent`]): a newer picture follows, and a slow link
//! must never hold the conversation's events behind pictures. Every other line is waited for.
//! What a lag on those buses loses is only output or pictures missed, as in the app's
//! `forward_terminals`: no `lagged` line for it, since the terminal redraws from what the core
//! kept when it opens again, and the next picture draws anew.
//!
//! A streamed answer rather than a WebSocket: the token goes in the `Authorization` header as
//! for every request, and no other crate is needed. **The token is checked again** as soon as
//! the paired devices change here (`ConfigChanged` of kind [`DEVICES_CHANGED`]), so a device
//! revoked in Settings is cut off at once, and at each ping, for one revoked by another
//! Swarmed on the data: within [`PING_EVERY`]. The stream ends too when the core goes, or the
//! server stops, or **`remote_shell` changes**: the browser then makes a new link, and reads
//! again what `GET /api` lists; that change is looked at first, so no line goes once it has
//! come. Claude Code's screens are blanked on their way out while `remote_shell` is off
//! (`kept.rs`).

use std::sync::{Arc, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use http_body_util::BodyExt;
use http_body_util::channel::{Channel, Sender};
use hyper::body::{Bytes, Frame, SizeHint};
use hyper::header::{CONTENT_TYPE, HeaderValue};
use hyper::{Response, StatusCode};
use serde::Serialize;
use swarmed_core::agent::AgentEvent;
use swarmed_core::{
    BrowserEvent, Core, DEVICES_CHANGED, DeviceEvent, SessionEvent, TerminalOutput,
};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::{Interval, MissedTickBehavior};

use crate::kept;
use crate::server::Body;
use crate::watched::{Open, Pane};

/// How often a ping is sent, and the token checked again.
pub(crate) const PING_EVERY: Duration = Duration::from_secs(15);

/// How many lines wait for a slow browser before the stream waits for it, and the core's
/// events for the stream: then they lag, and the browser is told so.
const LINES_KEPT: usize = 64;

/// One line a task's hook printed, with the task it belongs to, as the app's `HookOutput`.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct HookLine {
    pub(crate) project: String,
    pub(crate) task: String,
    pub(crate) line: String,
}

/// One line of the stream.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Line {
    Session(Box<SessionEvent>),
    Lagged(bool),
    Hook(HookLine),
    Terminal(TerminalOutput),
    ClaudeTerminal(TerminalOutput),
    Browser(BrowserEvent),
    Device(DeviceEvent),
    Ping(u64),
}

impl Line {
    /// Whether it is a picture of a task's browser or emulator, which a newer one makes old.
    const fn picture(&self) -> bool {
        matches!(
            self,
            Self::Browser(BrowserEvent::Frame { .. }) | Self::Device(DeviceEvent::Frame { .. })
        )
    }
}

/// The stream of events for the device with `token`, with the hook lines `hooks` hears, and
/// what terminals print and the tasks' browsers and emulators show while `shell` says they are
/// served (`remote_shell`), their pictures only of what the device shows (`open`). It ends once
/// that changes.
pub(crate) fn stream(
    core: &Arc<Core>,
    token: String,
    hooks: Receiver<HookLine>,
    mut shell: watch::Receiver<bool>,
    open: Open,
) -> Response<Body> {
    let (lines, body) = Channel::<Bytes>::new(LINES_KEPT);
    let served = *shell.borrow_and_update();
    let following = Following {
        core: Arc::downgrade(core),
        token,
        events: core.subscribe(),
        hooks,
        served,
        shells: Shells::of(core, served),
        shell,
        open,
    };
    let sending = tokio::spawn(send(following, lines));
    let mut response = Response::new(Streamed { body, sending }.boxed());
    *response.status_mut() = StatusCode::OK;
    let ndjson = HeaderValue::from_static("application/x-ndjson");
    response.headers_mut().insert(CONTENT_TYPE, ndjson);
    response
}

/// What one stream follows.
struct Following {
    core: Weak<Core>,
    token: String,
    events: Receiver<SessionEvent>,
    hooks: Receiver<HookLine>,
    /// Whether terminals, Claude Code's screens and the tasks' browsers and emulators are
    /// served (`remote_shell`), as when the stream began.
    served: bool,
    /// Their buses, followed only while they are served.
    shells: Shells,
    /// What says whether they are served: a change ends the stream.
    shell: watch::Receiver<bool>,
    /// The stream, counted for its device while it is open, which says what that device shows.
    open: Open,
}

/// Sends every line `following` has to `lines` until the browser goes, the token is revoked,
/// the core goes, the server stops or `remote_shell` changes.
async fn send(mut following: Following, mut lines: Sender<Bytes>) {
    let mut pings = tokio::time::interval(PING_EVERY);
    pings.set_missed_tick_behavior(MissedTickBehavior::Delay);
    while let Some(line) = following.next(&mut pings).await {
        if !wanted(&line, &following.open) || !sent(&line, &mut lines) {
            continue;
        }
        if lines.send_data(encoded(&line)).await.is_err() {
            return;
        }
    }
}

/// Whether the device of stream `open` is to have `line`: a picture of a task's browser or
/// emulator only if it shows that pane, every other line.
pub(crate) fn wanted(line: &Line, open: &Open) -> bool {
    match line {
        Line::Browser(BrowserEvent::Frame { task_id, .. }) => open.shows(Pane::Browser, *task_id),
        Line::Device(DeviceEvent::Frame { task_id, .. }) => open.shows(Pane::Device, *task_id),
        _ => true,
    }
}

/// Whether `line` is sent to the browser `lines` goes to, rather than dropped: every line,
/// waited for if need be, but a picture, which goes only when no line waits before it.
pub(crate) fn sent(line: &Line, lines: &mut Sender<Bytes>) -> bool {
    !line.picture() || lines.capacity() == lines.max_capacity()
}

/// `line` as it is sent: its JSON and a line feed.
fn encoded(line: &Line) -> Bytes {
    // A line of strings and numbers is always written; were it not, an empty line is sent.
    let mut bytes = serde_json::to_vec(line).unwrap_or_default();
    bytes.push(b'\n');
    Bytes::from(bytes)
}

impl Following {
    /// The next line, or none once the stream is to end.
    async fn next(&mut self, pings: &mut Interval) -> Option<Line> {
        tokio::select! {
            // In this order: a change first, so that no line goes once shells are no longer
            // served, and pings before what could come without end, such as a terminal's output.
            biased;
            // Served or no longer: the browser reads again what is served with its next link.
            _ = self.shell.changed() => None,
            _ = pings.tick() => self.ping().await,
            event = self.events.recv() => match event {
                Ok(event) => self.passed(event).await,
                Err(RecvError::Lagged(_)) => Some(Line::Lagged(true)),
                Err(RecvError::Closed) => None,
            },
            // A hook line missed is only a line less shown: the others are waited on.
            Ok(hook) = self.hooks.recv() => Some(Line::Hook(hook)),
            line = self.shells.next() => Some(line),
        }
    }

    /// The line of `event`, as a browser elsewhere is given it; none once it says the paired
    /// devices changed and this one is no longer among them.
    async fn passed(&self, mut event: SessionEvent) -> Option<Line> {
        let devices = &event.event;
        let changed =
            matches!(devices, AgentEvent::ConfigChanged { kind } if kind == DEVICES_CHANGED);
        if changed && !self.still_paired().await {
            return None;
        }
        event.event = kept::passed(event.event, self.served);
        Some(Line::Session(Box::new(event)))
    }

    /// A ping, if the token is still a paired device's.
    async fn ping(&self) -> Option<Line> {
        self.still_paired().await.then(|| Line::Ping(now_ms()))
    }

    /// Whether the token is still a paired device's: asked off the runtime, since it reads
    /// the store. No when the core has gone.
    async fn still_paired(&self) -> bool {
        let Some(core) = self.core.upgrade() else {
            return false;
        };
        let token = self.token.clone();
        let paired = tokio::task::spawn_blocking(move || core.paired_device(&token).is_some());
        paired.await.unwrap_or(false)
    }
}

/// What a stream follows of terminals, Claude Code opened in one, the tasks' browsers and their
/// emulators: each bus while they are served (`remote_shell`) and until it closes, none else.
#[derive(Default)]
struct Shells {
    terminals: Option<Receiver<TerminalOutput>>,
    claude_terminals: Option<Receiver<TerminalOutput>>,
    browsers: Option<Receiver<BrowserEvent>>,
    devices: Option<Receiver<DeviceEvent>>,
}

impl Shells {
    /// Every bus of `core`'s, while they are `served`; none else.
    fn of(core: &Core, served: bool) -> Self {
        if !served {
            return Self::default();
        }
        Self {
            terminals: Some(core.subscribe_terminals()),
            claude_terminals: Some(core.subscribe_claude_terminals()),
            browsers: Some(core.subscribe_browsers()),
            devices: Some(core.subscribe_devices()),
        }
    }

    /// The next line of what they carry; never while none is followed.
    async fn next(&mut self) -> Line {
        tokio::select! {
            output = heard(&mut self.terminals) => Line::Terminal(output),
            output = heard(&mut self.claude_terminals) => Line::ClaudeTerminal(output),
            event = heard(&mut self.browsers) => Line::Browser(event),
            event = heard(&mut self.devices) => Line::Device(event),
        }
    }
}

/// The next thing `bus` carries; never while there is none, or once it has closed. What a lag
/// lost is skipped: only output or pictures missed.
async fn heard<T: Clone>(bus: &mut Option<Receiver<T>>) -> T {
    loop {
        let Some(receiver) = bus else {
            return std::future::pending().await;
        };
        match receiver.recv().await {
            Ok(heard) => return heard,
            Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => *bus = None,
        }
    }
}

/// Milliseconds since 1970.
fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| {
        u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
    })
}

/// The streamed body, which stops what fills it when it goes: once the connection ends, or
/// the server stops, nothing more is read for a browser that is not there.
struct Streamed {
    body: Channel<Bytes>,
    sending: JoinHandle<()>,
}

impl Drop for Streamed {
    fn drop(&mut self) {
        self.sending.abort();
    }
}

impl hyper::body::Body for Streamed {
    type Data = Bytes;
    type Error = std::convert::Infallible;

    fn poll_frame(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        std::pin::Pin::new(&mut self.body).poll_frame(cx)
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}
