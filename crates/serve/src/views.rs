//! Agents' HTML for a paired browser (#714): views (`html-view` blocks, `show_html`) and MCP
//! apps, served under the rules they have in the app's `swarmed-view://` (`view_response` in
//! the app crate): never as the UI, from an origin of their own, under their own policy, and
//! never with the token.
//!
//! - **A port of its own.** The server listens on the next port after the UI's
//!   (`remote_views_port`), on the same addresses, and serves nothing there but these documents,
//!   by id: no UI file, no `/api`, and no token is read or needed. A document there is another
//!   origin than the UI's page, so it reaches neither the UI's `localStorage`, where the token
//!   is kept, nor its commands; and the token is never a cookie, which every port of the host
//!   would be sent.
//! - **An origin of each document's own.** Every document is sent with `sandbox allow-scripts`
//!   in its `Content-Security-Policy` header, the one place `sandbox` is taken from: without
//!   `allow-same-origin` the document gets an opaque origin, and its requests say
//!   `Origin: null`. So no view or app can read another's page or storage, even opened outside
//!   a frame, and MCP apps need no port each. The rest of the header is the document's policy,
//!   as in the app: `VIEW_POLICY` for a view, and for an app the one its server's declaration
//!   came to (`app_policy`); then `frame-ancestors` of the UI's own origin, at the name the
//!   document was asked for by, so that only the UI's page frames it.
//! - **Kept off the network by a second header.** Every answer here has a `Connection-Allowlist`
//!   too, which a browser that heeds it goes by whatever a document tries: what an app declared, and
//!   nothing for a view, a refusal and everything else (`DocumentPolicy::connections`). Not every
//!   browser heeds it. So a page has that checked before it shows anything ([`Kind::Check`]), by a
//!   document of Swarmed's own, handed out and served as every view is, and the core says which rule
//!   it goes by then (`views/rule.rs` there).
//! - **Random ids, in memory.** `view_put`, `app_put` and `view_rule` make a call of the core, the
//!   first two that of the app's commands of those names (`Run::Shown` in `table.rs`); the server
//!   then hands the browser a random 128-bit id in place of the core's, which for a view is a hash
//!   of its document, the same for anyone who knows it. The map from random ids to the core's is
//!   held in [`Documents`]. It is shared with the phone app's way in (`desk.rs`), and there until
//!   Swarmed quits, so a frame goes on being served when the server listens anew.
//! - **Each device has its own newest [`MAX_SHOWN`],** so that one which draws its views again and
//!   again drops no other's. The documents themselves are the core's, which keeps the same one only
//!   once, and only so many and so much, for the window and every device together. So a device
//!   that puts that many different ones does drop the others': a frame that loads one of them
//!   again gets `404`, until it is drawn again.
//! - **The device's, while it is paired.** Each id is kept with the device that was handed it,
//!   and its document is served only while `paired_devices` lists that device: revoking a
//!   device ends its views too, and what it was handed is forgotten with what it pressed
//!   (`desk.rs`). Whoever serves one also says whose it may be ([`Found::read`]):
//!   here any browser's, since nothing says which one asks, and never a phone's. The core's
//!   document is read again at each request, off the async threads: an app's is read from its
//!   file.
//! - **Refused before anything else** (`guard::view_refused`): a `Host` that is not one of this
//!   port's own names, the UI port's among them, and a fetch the browser says is not for a
//!   frame of the UI's page. Then any method but `GET`, any path but `/` and an id, and an id
//!   this server did not hand out, or whose device is gone, all alike.
//! - **Nothing is logged**, of a request or of a document.

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hyper::body::Incoming;
use hyper::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, HeaderName, HeaderValue, REFERRER_POLICY,
    X_CONTENT_TYPE_OPTIONS, X_DNS_PREFETCH_CONTROL,
};
use hyper::http::request::Parts;
use hyper::{Method, Request, Response, StatusCode};
use serde_json::Value;
use swarmed_core::{
    Core, DeviceKind, DocumentPolicy, NO_CONNECTIONS, PairedDevice, VIEW_CHECK, remote_views_port,
};
use swarmed_protocol::VIEWS_ADDRESS;

use crate::desk::Desk;
use crate::guard;
use crate::server::{self, Body};

/// How many documents are handed out to one device at once, both kinds together.
///
/// 200, the oldest dropped first. Every put hands out a new id, so a view drawn again
/// (as its frame mounts again, or the theme or text size changes) spends one. A frame that
/// loads an id dropped since, as when it reloads, gets `404`; one drawn again puts its
/// document again and gets a new id.
pub(crate) const MAX_SHOWN: usize = 200;

/// The length of an id handed out: 16 random bytes in lowercase hex.
const ID_LENGTH: usize = 32;

/// What every document's policy ends with, after its own: an origin of its own, scripts run.
const SANDBOX: &str = "sandbox allow-scripts";

/// The header that says what anything in a document may connect to.
const CONNECTION_ALLOWLIST: HeaderName = HeaderName::from_static("connection-allowlist");

/// What a command that hands over a document for a frame hands over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// An agent's view (`view_put`): its answer is the core's id.
    View,
    /// An MCP app (`app_put`): its answer is the core's `AppShown`, with the core's id in `id`.
    App,
    /// What finds out whether a browser keeps a view off the network (`view_rule`): its answer is
    /// the core's `ViewAnswer`, with the core's id in `check`, or without one the rule itself.
    Check,
}

/// A document handed out: the core's id of it, by kind. There is but one check.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Document {
    View(String),
    App(String),
    Check,
}

/// The documents handed out, by the random id each was given, with the device it was given to.
#[derive(Debug, Default)]
struct Shown {
    documents: HashMap<String, (i64, Document)>,
    /// The ids each device was given, in the order they came in.
    order: HashMap<i64, VecDeque<String>>,
}

impl Shown {
    fn put(&mut self, id: String, device: i64, document: Document) {
        let order = self.order.entry(device).or_default();
        let new = self.documents.insert(id.clone(), (device, document));
        if new.is_none() {
            order.push_back(id);
        }
        while order.len() > MAX_SHOWN
            && let Some(oldest) = order.pop_front()
        {
            self.documents.remove(&oldest);
        }
    }

    fn forget(&mut self, devices: &HashSet<i64>) {
        self.order.retain(|device, _| !devices.contains(device));
        self.documents
            .retain(|_, (device, _)| !devices.contains(device));
    }
}

/// The documents handed out for a frame, whichever way in they were asked for.
#[derive(Default)]
pub(crate) struct Documents(Mutex<Shown>);

impl Documents {
    /// What `kind`'s command answered for the device `device`, with the core's id in it swapped
    /// for a random one, handed out to that device. None if the answer names no document and
    /// should, or the system gave no random bytes.
    pub(crate) fn handed(&self, device: i64, kind: Kind, mut answer: Value) -> Option<Value> {
        if kind == Kind::Check && answer.get("rule").is_some() {
            return Some(answer);
        }
        let place = match kind {
            Kind::View => Some(&mut answer),
            Kind::App => answer.get_mut("id"),
            Kind::Check => answer.get_mut("check"),
        }?;
        let core_id = place.as_str()?.to_owned();
        let id = random_id()?;
        *place = Value::String(id.clone());
        let document = match kind {
            Kind::View => Document::View(core_id),
            Kind::App => Document::App(core_id),
            Kind::Check => Document::Check,
        };
        self.lock().put(id, device, document);
        Some(answer)
    }

    /// What was handed out under `id`, if it still is there; none for what is no id.
    pub(crate) fn found(&self, id: &str) -> Option<Found> {
        let found = self.lock().documents.get(id).filter(|_| is_id(id)).cloned();
        found.map(|(device, document)| Found { device, document })
    }

    /// The same documents, for `device` to read those that were handed to it.
    pub(crate) const fn of(&self, device: i64, core: Arc<Core>) -> Own<'_> {
        Own {
            documents: self,
            device,
            core,
        }
    }

    /// The devices anything was handed to.
    pub(crate) fn devices(&self) -> HashSet<i64> {
        self.lock().order.keys().copied().collect()
    }

    /// Forgets all that `revoked` devices were handed.
    pub(crate) fn dropped(&self, revoked: &HashSet<i64>) {
        self.lock().forget(revoked);
    }

    /// How many documents are handed out, of all devices.
    #[cfg(test)]
    pub(crate) fn count(&self) -> usize {
        self.lock().documents.len()
    }

    fn lock(&self) -> MutexGuard<'_, Shown> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Where a document is given out and shown, as its policy names both.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place<'a> {
    /// The origin the documents come from.
    pub(crate) documents: &'a str,
    /// The origin of the page that alone frames them.
    pub(crate) page: &'a str,
}

/// The documents that were handed to one device, to be read and for nothing else.
///
/// The phone app's door to them is given this in place of a core (`phone/requests/view.rs`). The core
/// it reads them from is its own alone, so no path at that door can lead to a command.
pub(crate) struct Own<'a> {
    documents: &'a Documents,
    device: i64,
    core: Arc<Core>,
}

impl Own<'_> {
    /// The document handed to the device under `id`, and what it is sent with to be shown in a
    /// frame of the page at `ancestor`. None for one that was handed to another device, as for one
    /// that is gone.
    pub(crate) async fn read(self, id: &str, ancestor: &str) -> Option<(String, DocumentPolicy)> {
        let found = self.documents.found(id)?;
        let device = self.device;
        let own = move |owner: &PairedDevice| owner.id == device;
        let place = Place {
            documents: VIEWS_ADDRESS,
            page: ancestor,
        };
        found.read(self.core, own, place).await
    }
}

/// A document handed out, before it is known whether whoever asks for it is given it.
pub(crate) struct Found {
    device: i64,
    document: Document,
}

impl Found {
    /// The document, and what it is sent with to be shown at `place`.
    ///
    /// None once `core` no longer has it, once its device is no longer paired, and for a device
    /// that `may` says no to.
    pub(crate) async fn read(
        self,
        core: Arc<Core>,
        may: impl Fn(&PairedDevice) -> bool + Send + 'static,
        place: Place<'_>,
    ) -> Option<(String, DocumentPolicy)> {
        let origin = place.documents.to_owned();
        let read = tokio::task::spawn_blocking(move || shown_now(&core, &self, may, &origin));
        let (html, policy) = read.await.ok()??;
        let framed = format!("{SANDBOX}; frame-ancestors {}", place.page);
        Some((html, policy.and(&framed)))
    }
}

/// The views port's side of a server: what its answers need beside the documents.
pub(crate) struct ViewsPort {
    /// The `Host` values a request to the views port may carry (`guard.rs`).
    hosts: Vec<String>,
    port: u16,
    /// The UI's port, whose page alone frames a document.
    ui_port: u16,
}

impl ViewsPort {
    /// The side of a server whose views port is bound at `bound`, beside the UI's at `ui_port`.
    pub(crate) fn new(bound: &[SocketAddr], ui_port: u16) -> Self {
        Self {
            hosts: guard::hosts(bound),
            port: bound.first().map_or(0, SocketAddr::port),
            ui_port,
        }
    }

    /// The views port.
    pub(crate) const fn port(&self) -> u16 {
        self.port
    }

    /// The answer to `request` on the views port, with the headers every answer there has.
    pub(crate) async fn answer(&self, desk: &Desk, request: Request<Incoming>) -> Response<Body> {
        let (asked, body) = request.into_parts();
        let mut response = self.routed(desk, &asked).await;
        server::drained(body).await;
        let headers = response.headers_mut();
        headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
        headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        headers.insert(X_DNS_PREFETCH_CONTROL, HeaderValue::from_static("off"));
        let none = HeaderValue::from_static(NO_CONNECTIONS);
        headers.entry(CONNECTION_ALLOWLIST).or_insert(none);
        response
    }

    async fn routed(&self, desk: &Desk, asked: &Parts) -> Response<Body> {
        if let Some(why) = guard::view_refused(&asked.uri, &asked.headers, &self.hosts) {
            return server::refusal(StatusCode::FORBIDDEN, why);
        }
        if asked.method != Method::GET {
            return server::only_allowed(&Method::GET);
        }
        let id = asked.uri.path().strip_prefix('/');
        let Some(found) = id.and_then(|id| desk.documents().found(id)) else {
            return nothing_here();
        };
        let Some(core) = desk.core().upgrade() else {
            return server::refusal(StatusCode::SERVICE_UNAVAILABLE, "Swarmed is quitting.");
        };
        let browsers = |device: &PairedDevice| device.kind == DeviceKind::Browser;
        let host = guard::host(&asked.headers).unwrap_or_default();
        let place = Place {
            documents: &guard::origin_at(&host, self.port),
            page: &guard::origin_at(&host, self.ui_port),
        };
        let Some((html, sent)) = found.read(core, browsers, place).await else {
            return nothing_here();
        };
        // What cannot be sent as a header serves nothing, as in the app.
        let (Ok(policy), Ok(connections)) = (
            HeaderValue::from_str(&sent),
            HeaderValue::from_str(sent.connections()),
        ) else {
            return nothing_here();
        };
        let mut response = Response::new(server::whole(html));
        let headers = response.headers_mut();
        let html = HeaderValue::from_static("text/html; charset=utf-8");
        headers.insert(CONTENT_TYPE, html);
        headers.insert(CONTENT_SECURITY_POLICY, policy);
        headers.insert(CONNECTION_ALLOWLIST, connections);
        response
    }
}

/// The addresses agents' views are served at beside the UI's `addresses`: each at the next
/// port, or at port 0 for one at port 0, where the system chooses (the tests'). Or why there
/// are none, for the user.
pub(crate) fn views_addresses(addresses: &[SocketAddr]) -> Result<Vec<SocketAddr>, String> {
    addresses
        .iter()
        .map(|address| {
            let port = match address.port() {
                0 => Some(0),
                port => remote_views_port(port),
            };
            let said = || {
                format!(
                    "Remote access serves agents' views at the port after {}, and there is none \
                     after it: choose a lower `remote_port` in settings.toml.",
                    address.port()
                )
            };
            port.map(|port| SocketAddr::new(address.ip(), port))
                .ok_or_else(said)
        })
        .collect()
}

/// The document `found`, with what is its own to be sent with, if its device is still paired and
/// `may` be shown it, and the core still has it. Documents come from `origin`. Reads the store, and
/// an app's file.
fn shown_now(
    core: &Core,
    found: &Found,
    may: impl Fn(&PairedDevice) -> bool,
    origin: &str,
) -> Option<(String, DocumentPolicy)> {
    let devices = core.paired_devices().ok()?;
    let device = devices.iter().find(|paired| paired.id == found.device)?;
    if !may(device) {
        return None;
    }
    match &found.document {
        Document::View(id) => core.view(id).map(|html| (html, DocumentPolicy::of_view())),
        Document::App(id) => core.app_document(id),
        Document::Check => Some((VIEW_CHECK.to_owned(), DocumentPolicy::of_check(origin))),
    }
}

/// Whether `path` is an id this server could have handed out: [`ID_LENGTH`] lowercase hex
/// digits.
fn is_id(path: &str) -> bool {
    path.len() == ID_LENGTH && path.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A new id: 16 random bytes from the system, in lowercase hex. None if the system gave none.
pub(crate) fn random_id() -> Option<String> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut bytes = [0_u8; ID_LENGTH / 2];
    getrandom::fill(&mut bytes).ok()?;
    let id = bytes
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 15])
        .map(|nibble| char::from(HEX[usize::from(nibble)]))
        .collect();
    Some(id)
}

/// `404`, the same for a path that is no id, an id never handed out, and one whose device or
/// document is gone.
fn nothing_here() -> Response<Body> {
    server::refusal(StatusCode::NOT_FOUND, "Nothing is here.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_random_and_only_an_id_is_taken_for_one() {
        let one = random_id().expect("an id");
        let other = random_id().expect("an id");
        assert_ne!(one, other);
        assert!(is_id(&one) && is_id(&other), "{one} {other}");
        for not_one in [
            "",
            "0123456789abcdef",
            "0123456789ABCDEF0123456789ABCDEF",
            "0123456789abcdef0123456789abcdeg",
            "0123456789abcdef0123456789abcdef0",
            "../123456789abcdef0123456789abcd",
        ] {
            assert!(!is_id(not_one), "{not_one}");
        }
    }

    #[test]
    fn the_oldest_document_of_a_device_makes_room_for_its_new_one_and_no_others() {
        let mut shown = Shown::default();
        shown.put("another's".to_owned(), 2, Document::View("a".to_owned()));
        shown.put("first".to_owned(), 1, Document::View("a".to_owned()));
        for n in 0..MAX_SHOWN {
            shown.put(format!("{n}"), 1, Document::App(format!("{n}")));
        }
        assert_eq!(shown.documents.len(), MAX_SHOWN + 1);
        assert!(!shown.documents.contains_key("first"));
        assert!(shown.documents.contains_key("another's"));

        shown.forget(&HashSet::from([1]));
        assert_eq!(shown.documents.len(), 1);
        assert!(shown.documents.contains_key("another's"));
        assert_eq!(shown.order.len(), 1);
    }

    #[test]
    fn views_are_at_the_next_port_and_the_last_port_has_none() {
        let at = |text: &str| text.parse::<SocketAddr>().expect("an address");
        let views = views_addresses(&[at("127.0.0.1:24287"), at("100.101.102.103:24287")]);
        assert_eq!(
            views,
            Ok(vec![at("127.0.0.1:24288"), at("100.101.102.103:24288")])
        );
        assert_eq!(
            views_addresses(&[at("127.0.0.1:0")]),
            Ok(vec![at("127.0.0.1:0")])
        );
        let said = views_addresses(&[at("127.0.0.1:65535")]).expect_err("no port after");
        assert!(said.contains("65535"), "{said}");
    }
}
