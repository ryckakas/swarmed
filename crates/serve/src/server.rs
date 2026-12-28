//! The server for browsers: listening, and answering each request by the protocol in `lib.rs`.
//!
//! - **What it answers is not its own,** but that of the piece it shares with the phone app's way
//!   in (`desk.rs`), which also outlives it: it is made anew whenever where it listens changes.
//!   Its own is what is HTTP's: names, ports, the room for connections, tokens and headers.
//! - **Two ports, both or none.** The UI's, and the next for agents' views and MCP apps
//!   (`views.rs`), each on every address asked for. One that cannot be had, or a UI port with
//!   no next, is why the server does not listen at all. Both share the connections' room, the
//!   limits and the timeouts below; what each answers is its own.
//! - **One connection, one task**, owned by the one task that accepts on every address and
//!   both ports: stopping the server aborts it, and with it every connection and event stream,
//!   so turning remote access off ends whatever a device had open. A command already running
//!   is not cut short: it goes on in a task or thread of its own (`table.rs`).
//! - **Limits before reading:** at most [`MAX_CONNECTIONS`] open at once, at most
//!   [`MAX_HEADERS`] headers of [`MAX_HEADER_BYTES`] in all, sent within [`HEADER_TIMEOUT`],
//!   and a body of at most [`MAX_BODY_BYTES`], read only once the device is known. Before
//!   that, pairing takes at most [`MAX_PAIR_BYTES`] within [`BODY_TIMEOUT`], and a body
//!   nothing reads is dropped as it comes, never kept. HTTP/1.1 alone: a browser on the
//!   tailnet needs no more.
//! - **Every answer** says `X-Content-Type-Options: nosniff` and `Referrer-Policy: no-referrer`;
//!   the API's and the views port's say `Cache-Control: no-store`, so no answer of them
//!   outlives the page, and the UI's HTML says `no-cache`, so that after an update no page
//!   kept from before asks for assets that are gone; the UI's files come under [`ui_policy`],
//!   whose frames are only the views port's at the name the page was reached by. No CORS
//!   header is ever sent: only the page this server served may call it.
//! - **A browser is told to look up no name of a link that nobody touched:** agents write the
//!   links in the UI's page and in the views port's documents, so both say
//!   `X-DNS-Prefetch-Control: off`.
//! - **Compressed when the request takes it** ([`compressed`], #845): the UI's files and the
//!   answers to calls, refusals among them, go in gzip to a request whose `Accept-Encoding`
//!   takes it, and as they are to any other. `compress.rs` says which are worth it; those say
//!   `Vary: Accept-Encoding` either way, and every other header stays the same. Never
//!   compressed: `GET /api/events`, whose lines have to leave at once, which a compressor would
//!   hold back; `GET /api`, a few KB asked for once a link; `POST /api/pair`, whose answer
//!   holds the token; and the views port. What stays on the Mac was blanked before that
//!   (`kept.rs`, within `table::run`).
//! - **A call may name the press it is** (`presses.rs`), in the headers `Swarmed-Press` and
//!   `Swarmed-Run`, read once the device is known. Its command then runs in a task of its own,
//!   which neither the browser going nor the server stopping ends; without them it is as ever.
//! - **Whether shells are served** (`remote_shell`) is one value the look in `lib.rs` sets on
//!   the server listening ([`Listening::shells_served`]), at its start and at every look after,
//!   through a `watch`: `GET /api` lists `table.rs`'s `SHELL` only while it is on, a call of one
//!   while it is off is `404` in words that name the setting, and a change ends every event
//!   stream open (`events.rs`), so that each browser reads what is served again. A change to
//!   off hides every task's browser and emulator a device showed, and so does the server
//!   stopping (`watched.rs`).
//! - **What each device shows** (`watched.rs`): a `browser_show` or `device_show` is noted for
//!   the device that called it as it is asked, so that the first pictures reach it, and kept
//!   once it succeeded; its `browser_hide` or `device_hide` forgets it. Its event streams carry
//!   those pictures alone.
//! - **Nothing of a request is logged**, nor of its answer.

use std::convert::Infallible;
use std::fmt;
use std::net::SocketAddr;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Body as _, Bytes, Incoming};
use hyper::header::{
    ACCEPT_ENCODING, ALLOW, AUTHORIZATION, CACHE_CONTROL, CONTENT_ENCODING,
    CONTENT_SECURITY_POLICY, CONTENT_TYPE, HeaderMap, HeaderValue, REFERRER_POLICY, VARY,
    X_CONTENT_TYPE_OPTIONS, X_DNS_PREFETCH_CONTROL,
};
use hyper::http::request::Parts;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde::Serialize;
use serde_json::{Value, json};
use swarmed_core::Core;
use swarmed_protocol::{PRESS_HEADER, PRESS_PATH, Press, RUN_HEADER};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, broadcast, watch};
use tokio::task::{JoinHandle, JoinSet};

use crate::caller::Caller;
use crate::compress;
use crate::desk::{self, Desk};
use crate::events::{self, Following, HookLine};
use crate::guard;
use crate::pair;
use crate::presses::{self, Outcome};
use crate::table::{Answer, Command, Refusal};
use crate::views::{ViewsPort, views_addresses};
use crate::watched::{self, Called, Panes, Watched};

/// The policy the UI's files are served under: its own scripts and styles, inline styles as
/// React writes them, pictures as `data:` addresses, requests only to this server, frames only
/// from `views`, the views port's origin (`views.rs`), and no form or base address.
pub(crate) fn ui_policy(views: &str) -> String {
    format!(
        "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
         connect-src 'self'; frame-src {views}; frame-ancestors 'none'; form-action 'none'; \
         base-uri 'none'"
    )
}

/// The most headers a request may have.
pub(crate) const MAX_HEADERS: usize = 64;

/// The most bytes a request's line and headers may take together.
pub(crate) const MAX_HEADER_BYTES: usize = 16 * 1024;

/// How long a client has to send a request's headers.
pub(crate) const HEADER_TIMEOUT: Duration = Duration::from_secs(10);

/// The largest body a request may have: room for a screenshot pasted into a new task's prompt,
/// in base64.
pub(crate) const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;

/// The largest body pairing takes, from a browser not yet paired: a code and a device's name.
pub(crate) const MAX_PAIR_BYTES: usize = 4 * 1024;

/// How long a browser not yet paired has to send the body of its pairing, and any request to
/// send what is left of a body nothing reads.
pub(crate) const BODY_TIMEOUT: Duration = Duration::from_secs(10);

/// The most connections open at once, across the server's addresses and both its ports. A
/// browser holds an event stream, a call or two and the views it shows: room for many devices
/// and tabs. One more waits to be accepted until another has closed.
pub(crate) const MAX_CONNECTIONS: usize = 32;

/// How long the server waits after an accept that failed before it tries the next.
pub(crate) const ACCEPT_PAUSE: Duration = Duration::from_millis(100);

/// The body of every answer: whole, or streamed for the events.
pub(crate) type Body = BoxBody<Bytes, Infallible>;

/// Where hook lines go: to every event stream open (`events.rs`), of either way in.
pub(crate) type Hooks = broadcast::Sender<HookLine>;

/// What every connection of one server shares, on both its ports.
pub(crate) struct Server {
    desk: Arc<Desk>,
    /// The `Host` values a request to the UI's port may carry (`guard.rs`).
    hosts: Vec<String>,
    /// The views port's side.
    views: ViewsPort,
    /// Whether terminals, Claude Code's screens and the tasks' browsers and emulators are
    /// served too (`remote_shell`), as [`Listening::shells_served`] last said.
    shell: watch::Receiver<bool>,
    /// What each paired device shows of the tasks' browsers and emulators.
    watched: Arc<Watched>,
    /// A place for each connection open, at most [`MAX_CONNECTIONS`].
    room: Arc<Semaphore>,
}

/// A server listening, until it is stopped.
pub(crate) struct Listening {
    /// The addresses it was asked to listen on.
    asked: Vec<SocketAddr>,
    /// The addresses it listens on: the same, with the port the system chose for port 0.
    bound: Vec<SocketAddr>,
    /// The addresses agents' views are served at, at the next port.
    views_bound: Vec<SocketAddr>,
    /// The one task that accepts on every address, and serves each connection.
    accepting: JoinHandle<()>,
    /// Says whether shells are served (`remote_shell`) to the server's connections.
    shell: watch::Sender<bool>,
    /// What each paired device shows, hidden in the core once shells are no longer served.
    watched: Arc<Watched>,
    desk: Arc<Desk>,
}

/// Which of a server's two ports a connection came to.
#[derive(Debug, Clone, Copy)]
enum Port {
    /// The UI's files and its API.
    Ui,
    /// Agents' views and MCP apps (`views.rs`).
    Views,
}

impl fmt::Debug for Listening {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Listening")
            .field("bound", &self.bound)
            .field("views_bound", &self.views_bound)
            .finish_non_exhaustive()
    }
}

impl Listening {
    /// Serves what `desk` answers on every address of `addresses`, and at the next port of each
    /// agents' views, or on none, saying for the user why not; terminals, Claude Code's screens
    /// and the tasks' browsers and emulators too while `shell` says so (`remote_shell`). Must
    /// be called on a Tokio runtime.
    pub(crate) fn start(
        desk: &Arc<Desk>,
        addresses: &[SocketAddr],
        shell: bool,
    ) -> Result<Self, String> {
        let (listeners, bound) = listened(addresses, "")?;
        let views_asked = views_addresses(addresses)?;
        // Should these fail, the UI's listeners go with this call, and their port with them.
        let (views_listeners, views_bound) = listened(&views_asked, " for agents' views")?;
        // Found out now rather than at the first command that needs it.
        desk.ordered()
            .map_err(|error| format!("Remote access could not start: {error}"))?;
        let ui_port = bound.first().map_or(0, SocketAddr::port);
        let (shell, shell_heard) = watch::channel(shell);
        let watched = Arc::new(Watched::default());
        let server = Arc::new(Server {
            desk: Arc::clone(desk),
            hosts: guard::hosts(&bound),
            views: ViewsPort::new(&views_bound, ui_port),
            shell: shell_heard,
            watched: Arc::clone(&watched),
            room: Arc::new(Semaphore::new(MAX_CONNECTIONS)),
        });
        let ui = listeners.into_iter().map(|listener| (listener, Port::Ui));
        let views = views_listeners
            .into_iter()
            .map(|listener| (listener, Port::Views));
        let accepting = tokio::spawn(accept(ui.chain(views).collect(), server));
        Ok(Self {
            asked: addresses.to_vec(),
            bound,
            views_bound,
            accepting,
            shell,
            watched,
            desk: Arc::clone(desk),
        })
    }

    /// The addresses it was asked to listen on.
    pub(crate) fn addresses(&self) -> &[SocketAddr] {
        &self.asked
    }

    /// Serves terminals, Claude Code's screens and the tasks' browsers and emulators too, or no
    /// longer, as `shell` says (`remote_shell`). A change ends every event stream open, so that
    /// each browser reads what is served again with the link it makes next, and a change to
    /// off hides every task's browser and emulator a device showed, which nothing else would;
    /// the same value again changes nothing.
    pub(crate) fn shells_served(&self, shell: bool) {
        let changed = self
            .shell
            .send_if_modified(|served| std::mem::replace(served, shell) != shell);
        // Taken once the value says off, under the lock a show is noted under (`watched.rs`).
        if changed && !shell {
            self.hidden_all();
        }
    }

    /// Hides every task's browser and emulator a device showed, and forgets them.
    fn hidden_all(&self) {
        let panes = self.watched.taken();
        watched::hide_later(self.desk.core(), move || panes);
    }

    /// Whether it serves them, as last said.
    #[cfg(test)]
    pub(crate) fn shells(&self) -> bool {
        *self.shell.borrow()
    }

    /// What each paired device shows.
    #[cfg(test)]
    pub(crate) fn watched(&self) -> &Watched {
        &self.watched
    }

    /// The addresses it listens on.
    #[cfg(test)]
    pub(crate) fn bound(&self) -> &[SocketAddr] {
        &self.bound
    }

    /// The addresses it serves agents' views at.
    #[cfg(test)]
    pub(crate) fn views_bound(&self) -> &[SocketAddr] {
        &self.views_bound
    }

    /// Stops listening and ends every connection, returning once the addresses are free. What
    /// the devices showed is hidden, as no device is served any more: nor is what a press still
    /// running shows once it has, since shells are no longer served by then.
    pub(crate) async fn stop(self) {
        self.shells_served(false);
        self.accepting.abort();
        // Aborted, as asked: what matters is that it has gone.
        self.accepting.await.ok();
    }
}

/// Listeners on every address of `addresses`, with the addresses they are bound to, or why
/// there are none, for the user: `what` says what they are for. All at one port: an address at
/// port 0 after the first, which only the tests ask for, takes the port the system chose for
/// the first.
fn listened(
    addresses: &[SocketAddr],
    what: &str,
) -> Result<(Vec<TcpListener>, Vec<SocketAddr>), String> {
    let mut listeners = Vec::new();
    let mut bound: Vec<SocketAddr> = Vec::new();
    for asked in addresses {
        let mut address = *asked;
        if let Some(first) = bound.first().filter(|_| address.port() == 0) {
            address.set_port(first.port());
        }
        let said = |error: std::io::Error| {
            format!("Remote access could not listen on {address}{what}: {error}")
        };
        let listener = listen(address).map_err(said)?;
        bound.push(listener.local_addr().map_err(said)?);
        listeners.push(listener);
    }
    Ok((listeners, bound))
}

/// A listener on `address`.
fn listen(address: SocketAddr) -> std::io::Result<TcpListener> {
    let listener = std::net::TcpListener::bind(address)?;
    listener.set_nonblocking(true)?;
    TcpListener::from_std(listener)
}

/// Accepts connections on every one of `listeners`, each to its port, and serves each, until
/// aborted, which ends them all. One task for every address and both ports, so that a place
/// in the room is only ever held by a connection, or by the one next accepted wherever it
/// comes.
async fn accept(listeners: Vec<(TcpListener, Port)>, server: Arc<Server>) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            accepted = admitted(&listeners, &server.room) => {
                if let Some((stream, port, place)) = accepted {
                    connections.spawn(connection(stream, port, Arc::clone(&server), place));
                }
            }
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
        }
    }
}

/// The next connection on any of `listeners`, once `room` has a place for it, with its port
/// and its place. Given up before it is accepted, the place is given back and the connection
/// waits for the next.
async fn admitted(
    listeners: &[(TcpListener, Port)],
    room: &Arc<Semaphore>,
) -> Option<(TcpStream, Port, OwnedSemaphorePermit)> {
    let place = Arc::clone(room).acquire_owned().await.ok()?;
    let accepted = std::future::poll_fn(|context| first_accepted(listeners, context)).await;
    let (stream, port) = accepted_or_paused(accepted).await?;
    Some((stream, port, place))
}

/// What `accepted` holds, or none once [`ACCEPT_PAUSE`] has passed: an accept that failed, such
/// as for want of file descriptors, most often fails again at once, and trying it again
/// straight away would spin a core until it stops failing.
async fn accepted_or_paused<T>(accepted: std::io::Result<T>) -> Option<T> {
    let Ok(accepted) = accepted else {
        tokio::time::sleep(ACCEPT_PAUSE).await;
        return None;
    };
    Some(accepted)
}

/// The first connection waiting on any of `listeners`, with its port; else each is woken for.
fn first_accepted(
    listeners: &[(TcpListener, Port)],
    context: &mut Context<'_>,
) -> Poll<std::io::Result<(TcpStream, Port)>> {
    for (listener, port) in listeners {
        if let Poll::Ready(accepted) = listener.poll_accept(context) {
            return Poll::Ready(accepted.map(|(stream, _)| (stream, *port)));
        }
    }
    Poll::Pending
}

/// Serves one connection to `port` until it closes, and then gives its `place` back.
async fn connection(
    stream: TcpStream,
    port: Port,
    server: Arc<Server>,
    place: OwnedSemaphorePermit,
) {
    let service = service_fn(move |request| {
        let server = Arc::clone(&server);
        async move {
            let answer = match port {
                Port::Ui => server.answer(request).await,
                Port::Views => server.views.answer(&server.desk, request).await,
            };
            Ok::<_, Infallible>(answer)
        }
    });
    // A connection that fails or is dropped is the client's business: nothing to say.
    http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(HEADER_TIMEOUT)
        .max_headers(MAX_HEADERS)
        .max_header_size(MAX_HEADER_BYTES)
        .serve_connection(TokioIo::new(stream), service)
        .await
        .ok();
    drop(place);
}

/// A request's body, until a part of the server takes it.
type Unread = Option<Incoming>;

impl Server {
    /// The answer to `request`, with the headers every answer has.
    pub(crate) async fn answer(self: &Arc<Self>, request: Request<Incoming>) -> Response<Body> {
        let (asked, body) = request.into_parts();
        let mut unread = Some(body);
        let mut response = match guard::refused(&asked.uri, &asked.headers, &self.hosts) {
            Some(why) => refusal(StatusCode::FORBIDDEN, why),
            None => self.routed(&asked, &mut unread).await,
        };
        if let Some(body) = unread {
            drained(body).await;
        }
        let headers = response.headers_mut();
        headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
        headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
        response
    }

    async fn routed(self: &Arc<Self>, asked: &Parts, unread: &mut Unread) -> Response<Body> {
        if !of_api(asked.uri.path()) {
            return self.file(asked).await;
        }
        let mut response = match self.desk.core().upgrade() {
            Some(core) => self.api(core, asked, unread).await,
            None => refusal(StatusCode::SERVICE_UNAVAILABLE, "Swarmed is quitting."),
        };
        let no_store = HeaderValue::from_static("no-store");
        response.headers_mut().insert(CACHE_CONTROL, no_store);
        response
    }

    /// One of the UI's files.
    async fn file(&self, asked: &Parts) -> Response<Body> {
        if asked.method != Method::GET {
            return only_allowed(&Method::GET);
        }
        let Some(file) = self.desk.files().file(asked.uri.path()) else {
            return refusal(StatusCode::NOT_FOUND, "Nothing is here.");
        };
        // The guard let the request through: its `Host` is one of the server's own names.
        let host = guard::host(&asked.headers).unwrap_or_default();
        let views = guard::origin_at(&host, self.views.port());
        let Ok(policy) = HeaderValue::from_str(&ui_policy(&views)) else {
            return refusal(StatusCode::NOT_FOUND, "Nothing is here.");
        };
        let mut response = Response::new(whole(file.bytes));
        let headers = response.headers_mut();
        if let Ok(value) = HeaderValue::from_str(&file.mime) {
            headers.insert(CONTENT_TYPE, value);
        }
        headers.insert(CONTENT_SECURITY_POLICY, policy);
        if file.mime.starts_with("text/html") {
            headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            headers.insert(X_DNS_PREFETCH_CONTROL, HeaderValue::from_static("off"));
        }
        let pack = |bytes| self.desk.files().packed(&file.path, bytes);
        compressed(response, &asked.headers, pack).await
    }

    /// What `/api` and the paths under it answer.
    async fn api(
        self: &Arc<Self>,
        core: Arc<Core>,
        asked: &Parts,
        unread: &mut Unread,
    ) -> Response<Body> {
        let path = asked.uri.path();
        if path == "/api/pair" {
            return pairing(core, &asked.method, unread).await;
        }
        let Some(paired) = paired(&core, asked).await else {
            let said = "This browser is not paired with Swarmed, or no longer is: pair it again.";
            return refusal(StatusCode::UNAUTHORIZED, said);
        };
        let device = paired.device;
        let caller = Caller::Browser {
            device,
            shell: self.shells(),
        };
        match (&asked.method, path) {
            (&Method::GET, "/api") => {
                let mut listing = self.desk.listing(caller);
                listing["views"] = json!(self.views.port());
                json_answer(StatusCode::OK, &listing)
            }
            (&Method::GET, "/api/events") => {
                let open = self.watched.opened(self.desk.core(), device);
                events::stream(self.followed(&core, paired), open)
            }
            (&Method::POST, PRESS_PATH) => {
                let answer = self.came_of(caller, &asked.headers).await;
                compressed(answer, &asked.headers, compress::gzipped).await
            }
            (&Method::POST, path) => match path.strip_prefix("/api/call/") {
                Some(command) => {
                    let call = self.call(core, command, caller, &asked.headers, unread);
                    let answer = answered(call.await.unwrap_or_else(Outcome::from));
                    compressed(answer, &asked.headers, compress::gzipped).await
                }
                None => refusal(StatusCode::NOT_FOUND, "Nothing is here."),
            },
            _ => refusal(StatusCode::NOT_FOUND, "Nothing is here."),
        }
    }

    /// Whether terminals, Claude Code's screens and the tasks' browsers and emulators are
    /// served now (`remote_shell`).
    fn shells(&self) -> bool {
        *self.shell.borrow()
    }

    /// What an event stream of the browser `paired` follows. It ends once the token is no longer a
    /// paired device's, or shells are no longer served as they are now.
    fn followed(&self, core: &Arc<Core>, paired: Paired) -> Following {
        let mut shell = self.shell.clone();
        let caller = Caller::Browser {
            device: paired.device,
            shell: *shell.borrow_and_update(),
        };
        let still_paired = move |core: &Core| core.paired_device(&paired.token).is_some();
        let hooks = self.desk.hook_lines();
        Following::new(core, hooks, caller, still_paired, Some(shell))
    }

    /// Before `device`'s call on a pane runs: a hide forgets the pane, so that the device's
    /// pictures of it stop whatever the core answers, and a show notes it already, so that the
    /// first pictures, which the core may publish before the show answers, reach the device.
    /// Says whether the device showed the pane before.
    fn pane_asked(&self, device: i64, called: Called) -> bool {
        let before = self.watched.shows(device, called.pane, called.task);
        if called.shows {
            self.watched
                .noted(device, called.pane, called.task, || self.shells());
        } else {
            self.watched.forgot(device, called.pane, called.task);
        }
        before
    }

    /// Once `device`'s show of a pane answered, `ok` or not: one refused leaves noted only
    /// what was shown `before`; one that succeeded is noted again, and hidden again if shells
    /// stopped being served while it ran, which took the note (`watched.rs`).
    fn shown(&self, device: i64, shown: Called, before: bool, ok: bool) {
        let (pane, task) = (shown.pane, shown.task);
        if !ok && !before {
            self.watched.forgot(device, pane, task);
        }
        if !ok {
            return;
        }
        if !self.watched.noted(device, pane, task, || self.shells()) {
            let panes = Panes::one(pane, task);
            watched::hide_later(self.desk.core(), move || panes);
        }
    }

    /// Runs `command` with the request's arguments, for `caller`; only once if `headers` name the
    /// press it is. An error is why it was not to be run at all, which uses up no press.
    async fn call(
        self: &Arc<Self>,
        core: Arc<Core>,
        command: &str,
        caller: Caller,
        headers: &HeaderMap,
        unread: &mut Unread,
    ) -> Result<Outcome, Refusal> {
        let command = desk::served(command, caller)?;
        let press = press_named(headers)?;
        let body = read(unread, MAX_BODY_BYTES).await;
        let body = body.map_err(|TooLarge| too_large(MAX_BODY_BYTES))?;
        let arguments = desk::arguments(&body)?;
        let work = Arc::clone(self).run(core, command, caller, arguments);
        let Some(press) = press else {
            return Ok(work.await.into());
        };
        let presses = self.desk.presses();
        Ok(presses
            .once(caller, &press, (command.name, &body), work)
            .await)
    }

    /// Runs `command` for `caller`, keeping count of the panes it shows or hides.
    async fn run(
        self: Arc<Self>,
        core: Arc<Core>,
        command: &'static Command,
        caller: Caller,
        arguments: Value,
    ) -> Answer {
        let device = caller.device();
        let pane = watched::called(command.name, &arguments);
        let before = pane.is_some_and(|called| self.pane_asked(device, called));
        let answer = self.desk.run(core, command, caller, arguments).await;
        if let Some(shown) = pane.filter(|called| called.shows) {
            self.shown(device, shown, before, answer.is_ok());
        }
        answer
    }

    /// What came of the press `headers` name, of `caller`'s.
    async fn came_of(&self, caller: Caller, headers: &HeaderMap) -> Response<Body> {
        let named = press_named(headers).and_then(|press| press.ok_or_else(presses::unreadable));
        match named {
            Ok(press) => {
                let came = self.desk.presses().came_of(caller, &press).await;
                json_answer(StatusCode::OK, &came)
            }
            Err(refused) => answered(refused.into()),
        }
    }
}

/// The press `headers` name, or none if they name none. One named wrongly is refused rather than
/// taken for none: whoever sent it counts on being able to ask after it.
fn press_named(headers: &HeaderMap) -> Result<Option<Press>, Refusal> {
    if !headers.contains_key(PRESS_HEADER) && !headers.contains_key(RUN_HEADER) {
        return Ok(None);
    }
    let said = |name: &str| guard::only(headers, name).map(str::to_owned);
    let press = said(PRESS_HEADER).zip(said(RUN_HEADER));
    let press = press.map(|(key, run)| Press { key, run });
    let press = press.filter(Press::key_fits);
    press.map(Some).ok_or_else(presses::unreadable)
}

/// Whether `path` is the API's, `/api` or under it, rather than one of the UI's files.
pub(crate) fn of_api(path: &str) -> bool {
    path == "/api" || path.starts_with("/api/")
}

/// `POST /api/pair`: a code redeemed for a token. Before any device is known: a small body,
/// sent in time.
async fn pairing(core: Arc<Core>, method: &Method, unread: &mut Unread) -> Response<Body> {
    if method != Method::POST {
        return only_allowed(&Method::POST);
    }
    match tokio::time::timeout(BODY_TIMEOUT, read(unread, MAX_PAIR_BYTES)).await {
        Ok(Ok(pairing)) => pair::redeem(core, pairing).await,
        Ok(Err(TooLarge)) => answered(too_large(MAX_PAIR_BYTES).into()),
        Err(_) => refusal(
            StatusCode::REQUEST_TIMEOUT,
            "The pairing took too long to come.",
        ),
    }
}

/// A device paired, as a request of it was found to come from.
struct Paired {
    /// The token it sent.
    token: String,
    /// Its id, which what is handed out to it is kept with (`desk.rs`).
    device: i64,
}

/// The device `asked` comes from, if it is one paired: asked off this thread, since it reads
/// the store.
async fn paired(core: &Arc<Core>, asked: &Parts) -> Option<Paired> {
    let token = asked
        .headers
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")?
        .trim()
        .to_owned();
    let core = Arc::clone(core);
    let checked = token.clone();
    let device = tokio::task::spawn_blocking(move || core.paired_device(&checked)).await;
    let device = device.ok().flatten()?.id;
    Some(Paired { token, device })
}

/// Whether a body that says it is `length` bytes long is longer than `limit`.
fn too_long(length: u64, limit: usize) -> bool {
    usize::try_from(length).map_or(true, |length| length > limit)
}

/// A body longer than its limit, or one that could not be read whole.
struct TooLarge;

/// The request's body, taken; refused when it is longer than `limit`: at once when it says
/// so, else once that much was read. A body refused is left in `unread`, for what is left of
/// it to be drained before the refusal is sent.
async fn read(unread: &mut Unread, limit: usize) -> Result<Bytes, TooLarge> {
    let mut body = unread.take().ok_or(TooLarge)?;
    let read = if too_long(body.size_hint().lower(), limit) {
        None
    } else {
        Limited::new(&mut body, limit).collect().await.ok()
    };
    let Some(read) = read else {
        *unread = Some(body);
        return Err(TooLarge);
    };
    Ok(read.to_bytes())
}

/// `413`: the body is more than `limit` bytes.
pub(crate) fn too_large(limit: usize) -> Refusal {
    let size = if limit >= 1024 * 1024 {
        format!("{} MB", limit / (1024 * 1024))
    } else {
        format!("{} KB", limit / 1024)
    };
    Refusal {
        status: StatusCode::PAYLOAD_TOO_LARGE,
        message: format!("That is more than this server takes at once: {size}."),
    }
}

/// Reads what is left of a body nothing took, dropping each part as it comes, unless it says
/// it is longer than [`MAX_BODY_BYTES`], or is, or takes longer than [`BODY_TIMEOUT`] to
/// come: a connection closed with bytes of the request still unread is reset, and the browser
/// could lose the answer, such as the `401` that has it pair again.
pub(crate) async fn drained(body: Incoming) {
    if too_long(body.size_hint().lower(), MAX_BODY_BYTES) {
        return;
    }
    tokio::time::timeout(BODY_TIMEOUT, discarded(body))
        .await
        .ok();
}

/// Reads `body` and keeps nothing of it, until it ends or [`MAX_BODY_BYTES`] went by.
async fn discarded(mut body: Incoming) {
    let mut read = 0;
    while read <= MAX_BODY_BYTES
        && let Some(Ok(frame)) = body.frame().await
    {
        read += frame.data_ref().map_or(0, Bytes::len);
    }
}

/// `answer` as a request with the headers `asked` takes it: with its body in gzip, by `pack`,
/// when that is worth it and the request takes it, else as it is. One worth it says that it
/// differs by what is asked even when it goes plain, for whatever keeps answers on the way.
async fn compressed<F>(
    answer: Response<Body>,
    asked: &HeaderMap,
    pack: impl FnOnce(Bytes) -> F,
) -> Response<Body>
where
    F: Future<Output = Option<Bytes>>,
{
    let mime = answer.headers().get(CONTENT_TYPE);
    let mime = mime.and_then(|mime| mime.to_str().ok()).unwrap_or_default();
    // A body that is streamed says no length, and is never waited for here.
    let length = answer.body().size_hint().exact();
    let length = length.and_then(|length| usize::try_from(length).ok());
    if !length.is_some_and(|length| compress::worth(mime, length)) {
        return answer;
    }
    let (mut head, body) = answer.into_parts();
    let by_coding = HeaderValue::from_static("Accept-Encoding");
    head.headers.insert(VARY, by_coding);
    if !takes_gzip(asked) {
        return Response::from_parts(head, body);
    }
    let Ok(plain) = body.collect().await;
    let plain = plain.to_bytes();
    let packed = pack(Bytes::clone(&plain)).await;
    if packed.is_some() {
        let gzip = HeaderValue::from_static("gzip");
        head.headers.insert(CONTENT_ENCODING, gzip);
    }
    Response::from_parts(head, whole(packed.unwrap_or(plain)))
}

/// Whether a request with these headers takes gzip, by its `Accept-Encoding`, however many
/// lines it came in: `gzip`, or `x-gzip`, its other name, decides; `*` does where neither is
/// named. A weight of 0 refuses, and so does one that is no number. No header takes nothing:
/// whoever sends none may not know what to do with it.
fn takes_gzip(headers: &HeaderMap) -> bool {
    let lines = headers.get_all(ACCEPT_ENCODING).iter();
    let codings: Vec<(&str, bool)> = lines
        .filter_map(|line| line.to_str().ok())
        .flat_map(|line| line.split(','))
        .map(coding)
        .collect();
    let taken = |names: &[&str]| {
        let named = |name: &str| names.iter().any(|one| name.eq_ignore_ascii_case(one));
        let said = codings.iter().filter(|(name, _)| named(name));
        said.map(|(_, taken)| *taken)
            .reduce(|one, other| one && other)
    };
    taken(&["gzip", "x-gzip"])
        .or_else(|| taken(&["*"]))
        .unwrap_or(false)
}

/// One coding an `Accept-Encoding` lists, with whether its weight (`;q=`) takes it.
fn coding(listed: &str) -> (&str, bool) {
    let mut parts = listed.split(';');
    let name = parts.next().unwrap_or_default().trim();
    let weight = parts
        .filter_map(|part| part.split_once('='))
        .find(|(parameter, _)| parameter.trim().eq_ignore_ascii_case("q"));
    let taken = weight.is_none_or(|(_, weight)| {
        let weight = weight.trim().parse::<f32>();
        weight.is_ok_and(|weight| weight > 0.0)
    });
    (name, taken)
}

/// A body of these bytes, whole.
pub(crate) fn whole(bytes: impl Into<Bytes>) -> Body {
    Full::new(bytes.into()).boxed()
}

/// An answer of `value` as JSON.
pub(crate) fn json_answer(status: StatusCode, value: &impl Serialize) -> Response<Body> {
    answered(Outcome::of(status, value))
}

/// The answer that brings `outcome`.
fn answered(outcome: Outcome) -> Response<Body> {
    let mut response = Response::new(whole(outcome.body));
    *response.status_mut() = outcome.status;
    let json = HeaderValue::from_static("application/json");
    response.headers_mut().insert(CONTENT_TYPE, json);
    response
}

/// A refusal: `status`, with `{error}` saying why.
pub(crate) fn refusal(status: StatusCode, why: &str) -> Response<Body> {
    json_answer(status, &json!({ "error": why }))
}

/// `405`: only `method` is answered here.
pub(crate) fn only_allowed(method: &Method) -> Response<Body> {
    let said = format!("Only {method} is answered here.");
    let mut response = refusal(StatusCode::METHOD_NOT_ALLOWED, &said);
    if let Ok(allowed) = HeaderValue::from_str(method.as_str()) {
        response.headers_mut().insert(ALLOW, allowed);
    }
    response
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[tokio::test]
    async fn an_accept_that_failed_is_tried_again_only_after_a_pause() {
        let started = Instant::now();
        let failed = std::io::Error::other("Too many open files");
        assert_eq!(accepted_or_paused::<u8>(Err(failed)).await, None);
        assert!(started.elapsed() >= ACCEPT_PAUSE, "{:?}", started.elapsed());
        let started = Instant::now();
        assert_eq!(accepted_or_paused(Ok(7)).await, Some(7));
        assert!(started.elapsed() < ACCEPT_PAUSE, "{:?}", started.elapsed());
    }

    #[test]
    fn gzip_goes_only_to_a_request_that_takes_it() {
        let gzip_goes = |lines: &[&'static str]| {
            let lines = lines
                .iter()
                .map(|line| (ACCEPT_ENCODING, HeaderValue::from_static(line)));
            takes_gzip(&lines.collect())
        };
        let taken: [&[&str]; 13] = [
            &["gzip"],
            &["gzip, deflate, br, zstd"],
            &["br,gzip"],
            &["GZip"],
            &["x-gzip"],
            &["X-GZIP"],
            &["*"],
            &["br;q=1, *;q=0.1"],
            &["gzip;q=0.001"],
            &["gzip ; Q=0.5"],
            &["*;q=0, gzip"],
            &["br", "gzip"],
            &["gzip;q=1.0", "*;q=0"],
        ];
        for lines in taken {
            assert!(gzip_goes(lines), "{lines:?}");
        }
        let refused: [&[&str]; 14] = [
            &[],
            &[""],
            &["br"],
            &["identity"],
            &["gzipped"],
            &["gzip;q=0"],
            &["gzip;q=0.0"],
            &["gzip; q=0.000"],
            &["gzip;Q=0"],
            &["gzip;q=0, *"],
            &["*", "x-gzip;q=0"],
            &["*;q=0"],
            &["deflate, *;q=0"],
            &["gzip;q=much"],
        ];
        for lines in refused {
            assert!(!gzip_goes(lines), "{lines:?}");
        }
    }
}
