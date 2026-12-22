//! The server itself: listening, and answering each request by the protocol in `lib.rs`.
//!
//! - **One connection, one task**, owned by the task that accepts on its address: stopping
//!   the server aborts those, and with them every connection and event stream, so turning
//!   remote access off ends whatever a device had open. A command already running is not cut
//!   short: it goes on in a task or thread of its own (`table.rs`).
//! - **Limits before reading:** at most [`MAX_HEADERS`] headers of [`MAX_HEADER_BYTES`] in
//!   all, sent within [`HEADER_TIMEOUT`], and a body of at most [`MAX_BODY_BYTES`]. HTTP/1.1
//!   alone: a browser on the tailnet needs no more.
//! - **Every answer** says `X-Content-Type-Options: nosniff` and `Referrer-Policy: no-referrer`;
//!   the API's say `Cache-Control: no-store`, so no answer of it outlives the page; the UI's
//!   files come under [`UI_POLICY`]. No CORS header is ever sent: only the page this server
//!   served may call it.
//! - **A path of the UI** is only letters, digits and `.`, `_`, `-` between slashes, never a
//!   `..`: the app's assets are read from the disk in a development build.
//! - **Nothing of a request is logged**, nor of its answer.

use std::convert::Infallible;
use std::fmt;
use std::net::SocketAddr;
use std::sync::{Arc, Weak};
use std::time::Duration;

use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Body as _, Bytes, Incoming};
use hyper::header::{
    ALLOW, AUTHORIZATION, CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, HeaderValue,
    REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS,
};
use hyper::http::request::Parts;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde::Serialize;
use serde_json::{Value, json};
use swarmed_core::Core;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use tokio::task::{JoinHandle, JoinSet};

use crate::Assets;
use crate::events::{self, HookLine};
use crate::guard;
use crate::ordered::Ordered;
use crate::pair;
use crate::table;

/// The policy the UI's files are served under: its own scripts and styles, inline styles as
/// React writes them, pictures as `data:` addresses, requests only to this server, and no
/// frame, form or base address. Agents' HTML is not served here (#714's next step).
pub(crate) const UI_POLICY: &str = "default-src 'self'; style-src 'self' 'unsafe-inline'; \
                             img-src 'self' data:; connect-src 'self'; frame-src 'none'; \
                             frame-ancestors 'none'; form-action 'none'; base-uri 'none'";

/// The most headers a request may have.
pub(crate) const MAX_HEADERS: usize = 64;

/// The most bytes a request's line and headers may take together.
pub(crate) const MAX_HEADER_BYTES: usize = 16 * 1024;

/// How long a client has to send a request's headers.
pub(crate) const HEADER_TIMEOUT: Duration = Duration::from_secs(10);

/// The largest body a request may have: room for a screenshot pasted into a new task's prompt,
/// in base64.
pub(crate) const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;

/// How many hook lines wait for a slow event stream before the oldest are dropped.
const HOOK_LINES_KEPT: usize = 256;

/// The body of every answer: whole, or streamed for the events.
pub(crate) type Body = BoxBody<Bytes, Infallible>;

/// Where hook lines go: to every event stream open (`events.rs`).
pub(crate) type Hooks = broadcast::Sender<HookLine>;

/// What every connection of one server shares.
pub(crate) struct Server {
    core: Weak<Core>,
    assets: Arc<dyn Assets>,
    /// The `Host` values a request may carry (`guard.rs`).
    hosts: Vec<String>,
    ordered: Ordered,
    hooks: Hooks,
}

/// A server listening, until it is stopped.
pub(crate) struct Listening {
    /// The addresses it was asked to listen on.
    asked: Vec<SocketAddr>,
    /// The addresses it listens on: the same, with the port the system chose for port 0.
    bound: Vec<SocketAddr>,
    accepting: Vec<JoinHandle<()>>,
}

impl fmt::Debug for Listening {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Listening")
            .field("bound", &self.bound)
            .finish_non_exhaustive()
    }
}

impl Listening {
    /// Listens on every address of `addresses`, or on none, saying for the user why not. Must
    /// be called on a Tokio runtime.
    pub(crate) fn start(
        core: &Weak<Core>,
        addresses: &[SocketAddr],
        assets: Arc<dyn Assets>,
    ) -> Result<Self, String> {
        let listeners = addresses
            .iter()
            .map(|address| listen(*address))
            .collect::<Result<Vec<_>, _>>()?;
        let bound = listeners
            .iter()
            .map(TcpListener::local_addr)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Remote access could not listen: {error}"))?;
        let ordered =
            Ordered::start().map_err(|error| format!("Remote access could not start: {error}"))?;
        let server = Arc::new(Server {
            core: Weak::clone(core),
            assets,
            hosts: guard::hosts(&bound),
            ordered,
            hooks: broadcast::channel(HOOK_LINES_KEPT).0,
        });
        let accepting = listeners
            .into_iter()
            .map(|listener| tokio::spawn(accept(listener, Arc::clone(&server))))
            .collect();
        Ok(Self {
            asked: addresses.to_vec(),
            bound,
            accepting,
        })
    }

    /// The addresses it was asked to listen on.
    pub(crate) fn addresses(&self) -> &[SocketAddr] {
        &self.asked
    }

    /// The addresses it listens on.
    #[cfg(test)]
    pub(crate) fn bound(&self) -> &[SocketAddr] {
        &self.bound
    }

    /// Stops listening and ends every connection, returning once the addresses are free.
    pub(crate) async fn stop(self) {
        for accepting in &self.accepting {
            accepting.abort();
        }
        for accepting in self.accepting {
            // Aborted, as asked: what matters is that it has gone.
            accepting.await.ok();
        }
    }
}

/// A listener on `address`, or why there is none, for the user.
fn listen(address: SocketAddr) -> Result<TcpListener, String> {
    let said =
        |error: std::io::Error| format!("Remote access could not listen on {address}: {error}");
    let listener = std::net::TcpListener::bind(address).map_err(said)?;
    listener.set_nonblocking(true).map_err(said)?;
    TcpListener::from_std(listener).map_err(said)
}

/// Accepts connections on `listener` and serves each, until aborted, which ends them all.
async fn accept(listener: TcpListener, server: Arc<Server>) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                if let Ok((stream, _)) = accepted {
                    connections.spawn(connection(stream, Arc::clone(&server)));
                }
            }
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
        }
    }
}

/// Serves one connection until it closes.
async fn connection(stream: TcpStream, server: Arc<Server>) {
    let service = service_fn(move |request| {
        let server = Arc::clone(&server);
        async move { Ok::<_, Infallible>(server.answer(request).await) }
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
}

/// A request's body, until a part of the server takes it.
type Unread = Option<Incoming>;

impl Server {
    /// The answer to `request`, with the headers every answer has.
    pub(crate) async fn answer(&self, request: Request<Incoming>) -> Response<Body> {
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

    async fn routed(&self, asked: &Parts, unread: &mut Unread) -> Response<Body> {
        let path = asked.uri.path();
        if path != "/api" && !path.starts_with("/api/") {
            return self.file(asked);
        }
        let mut response = match self.core.upgrade() {
            Some(core) => self.api(core, asked, unread).await,
            None => refusal(StatusCode::SERVICE_UNAVAILABLE, "Swarmed is quitting."),
        };
        let no_store = HeaderValue::from_static("no-store");
        response.headers_mut().insert(CACHE_CONTROL, no_store);
        response
    }

    /// One of the UI's files.
    fn file(&self, asked: &Parts) -> Response<Body> {
        if asked.method != Method::GET {
            return only_allowed(&Method::GET);
        }
        let path = asked.uri.path().trim_start_matches('/');
        let path = if path.is_empty() { "index.html" } else { path };
        let found = asset_path(path).then(|| self.assets.get(path)).flatten();
        let Some((bytes, mime)) = found else {
            return refusal(StatusCode::NOT_FOUND, "Nothing is here.");
        };
        let mut response = Response::new(whole(bytes));
        let headers = response.headers_mut();
        if let Ok(mime) = HeaderValue::from_str(&mime) {
            headers.insert(CONTENT_TYPE, mime);
        }
        let policy = HeaderValue::from_static(UI_POLICY);
        headers.insert(CONTENT_SECURITY_POLICY, policy);
        response
    }

    /// What `/api` and the paths under it answer.
    async fn api(&self, core: Arc<Core>, asked: &Parts, unread: &mut Unread) -> Response<Body> {
        let path = asked.uri.path();
        if path == "/api/pair" {
            return pairing(core, &asked.method, unread).await;
        }
        let Some(token) = paired(&core, asked).await else {
            let said = "This browser is not paired with Swarmed, or no longer is: pair it again.";
            return refusal(StatusCode::UNAUTHORIZED, said);
        };
        match (&asked.method, path) {
            (&Method::GET, "/api") => json_answer(StatusCode::OK, &listing()),
            (&Method::GET, "/api/events") => events::stream(&core, token, self.hooks.subscribe()),
            (&Method::POST, called) => match called.strip_prefix("/api/call/") {
                Some(command) => self.call(core, command, unread).await,
                None => refusal(StatusCode::NOT_FOUND, "Nothing is here."),
            },
            _ => refusal(StatusCode::NOT_FOUND, "Nothing is here."),
        }
    }

    /// Runs `command` with the request's arguments.
    async fn call(&self, core: Arc<Core>, command: &str, unread: &mut Unread) -> Response<Body> {
        let Some(served) = table::served(command) else {
            return unserved(command);
        };
        let Ok(bytes) = read(unread).await else {
            return too_large();
        };
        let arguments = match arguments(&bytes) {
            Ok(arguments) => arguments,
            Err(error) => {
                let said = format!("The arguments are not JSON: {error}");
                return refusal(StatusCode::BAD_REQUEST, &said);
            }
        };
        match table::run(served, core, &self.ordered, &self.hooks, arguments).await {
            Ok(result) => json_answer(StatusCode::OK, &result),
            Err(refused) => refusal(refused.status, &refused.message),
        }
    }
}

/// `POST /api/pair`: a code redeemed for a token.
async fn pairing(core: Arc<Core>, method: &Method, unread: &mut Unread) -> Response<Body> {
    if method != Method::POST {
        return only_allowed(&Method::POST);
    }
    match read(unread).await {
        Ok(pairing) => pair::redeem(core, pairing).await,
        Err(TooLarge) => too_large(),
    }
}

/// `404` for `command`, which the server does not run: said apart from a name it never heard.
fn unserved(command: &str) -> Response<Body> {
    let said = if table::NOT_SERVED.contains(&command) {
        format!("`{command}` is not served to a browser elsewhere: open Swarmed on the Mac for it.")
    } else {
        format!("There is no command `{command}`.")
    };
    refusal(StatusCode::NOT_FOUND, &said)
}

/// The token of the device `asked` comes from, if it is one paired: asked off this thread,
/// since it reads the store.
async fn paired(core: &Arc<Core>, asked: &Parts) -> Option<String> {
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
    device.ok().flatten().map(|_| token)
}

/// What `GET /api` says: the version, and each command served with whether it runs in order.
fn listing() -> Value {
    let commands: Vec<Value> = table::SERVED
        .iter()
        .map(|command| json!({ "name": command.name, "ordered": command.ordered() }))
        .collect();
    json!({ "version": env!("CARGO_PKG_VERSION"), "commands": commands })
}

/// Whether a body that says it is `length` bytes long is longer than [`MAX_BODY_BYTES`].
fn too_long(length: u64) -> bool {
    usize::try_from(length).map_or(true, |length| length > MAX_BODY_BYTES)
}

/// A body longer than [`MAX_BODY_BYTES`], or one that could not be read whole.
struct TooLarge;

/// The request's body, taken; refused when it is longer than [`MAX_BODY_BYTES`]: at once when
/// it says so, else once that much was read.
async fn read(unread: &mut Unread) -> Result<Bytes, TooLarge> {
    let body = unread.take().ok_or(TooLarge)?;
    if too_long(body.size_hint().lower()) {
        return Err(TooLarge);
    }
    let read = Limited::new(body, MAX_BODY_BYTES).collect().await;
    read.map(http_body_util::Collected::to_bytes)
        .map_err(|_| TooLarge)
}

/// `413`: the body is more than [`MAX_BODY_BYTES`].
fn too_large() -> Response<Body> {
    let mb = MAX_BODY_BYTES / (1024 * 1024);
    let said = format!("That is more than this server takes at once: {mb} MB.");
    refusal(StatusCode::PAYLOAD_TOO_LARGE, &said)
}

/// Reads what is left of a body nothing took, and drops it, unless it says it is longer than
/// [`MAX_BODY_BYTES`] or takes longer than [`HEADER_TIMEOUT`] to come: a connection closed
/// with bytes of the request still unread is reset, and the browser could lose the answer,
/// such as the `401` that has it pair again.
async fn drained(body: Incoming) {
    if too_long(body.size_hint().lower()) {
        return;
    }
    let reading = Limited::new(body, MAX_BODY_BYTES).collect();
    tokio::time::timeout(HEADER_TIMEOUT, reading).await.ok();
}

/// A command's arguments: a JSON object, `{}` when there is no body.
fn arguments(bytes: &Bytes) -> serde_json::Result<Value> {
    if bytes.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(bytes)
}

/// Whether `path` can name one of the UI's files: only letters, digits, `.`, `_` and `-`
/// between single slashes, and no `.` or `..` alone.
fn asset_path(path: &str) -> bool {
    path.split('/').all(|part| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    })
}

/// A body of these bytes, whole.
pub(crate) fn whole(bytes: impl Into<Bytes>) -> Body {
    Full::new(bytes.into()).boxed()
}

/// An answer of `value` as JSON.
pub(crate) fn json_answer(status: StatusCode, value: &impl Serialize) -> Response<Body> {
    let bytes = serde_json::to_vec(value).unwrap_or_else(|_| b"null".to_vec());
    let mut response = Response::new(whole(bytes));
    *response.status_mut() = status;
    let json = HeaderValue::from_static("application/json");
    response.headers_mut().insert(CONTENT_TYPE, json);
    response
}

/// A refusal: `status`, with `{error}` saying why.
pub(crate) fn refusal(status: StatusCode, why: &str) -> Response<Body> {
    json_answer(status, &json!({ "error": why }))
}

/// `405`: only `method` is answered here.
fn only_allowed(method: &Method) -> Response<Body> {
    let said = format!("Only {method} is answered here.");
    let mut response = refusal(StatusCode::METHOD_NOT_ALLOWED, &said);
    if let Ok(allowed) = HeaderValue::from_str(method.as_str()) {
        response.headers_mut().insert(ALLOW, allowed);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_of_the_ui_never_leaves_its_folder() {
        for allowed in ["index.html", "assets/index-Bc1_x.js", "fonts/a.woff2"] {
            assert!(asset_path(allowed), "{allowed}");
        }
        for refused in [
            "../secret",
            "assets/../../x",
            "./index.html",
            "a//b",
            "a/",
            "%2e%2e/x",
            "a\\b",
            "a b",
        ] {
            assert!(!asset_path(refused), "{refused}");
        }
    }
}
