//! What every request is checked for before anything else of it is looked at, as the tasks'
//! browsers refuse pages (`browser/address.rs`): each rule refused is `403`, and a body sent
//! with it is only read to be dropped (`server.rs`).
//!
//! - **`Host` is one of the server's own addresses**, on every request: an address it listens
//!   on with its port, and for loopback `localhost` and `[::1]` with it. A page on another
//!   site whose name the attacker points at `127.0.0.1` (DNS rebinding) sends its own name, and
//!   is refused. A request line naming a host of its own (absolute form) is refused too:
//!   browsers send it only to a proxy.
//!
//! On the API alone (`/api` and under it), what a page elsewhere could send is refused too:
//!
//! - **`Origin`, when there is one, is this server's**: `http://` and the `Host`. A page
//!   elsewhere that posts here is refused whatever it sends.
//! - **`Sec-Fetch-Site`, when there is one, is `same-origin` or `none`** (typed into the
//!   address bar), so that a browser that says a request is cross-site is believed.
//!
//! The UI's files are anyone's who reaches the server: they hold nothing of the user's, and a
//! pairing link opened from a mail or a chat is a navigation from another site, which has to
//! reach the pairing screen. No frame of another site can hold them (`frame-ancestors 'none'`
//! in their policy). No CORS header is ever sent, so no page elsewhere can read an answer
//! either.
//!
//! The views port (`views.rs`) has a guard of its own, [`view_refused`], as strict about
//! `Host`, its own names alone: the UI port's names are not among them. Then, since a
//! document there is only ever loaded into a frame of the UI's page:
//!
//! - **`Sec-Fetch-Dest`, when there is one, is `iframe`**: a document opened in a tab of its
//!   own, or fetched by a script, is refused.
//! - **`Sec-Fetch-Site`, when there is one, is `same-site`**: the UI's page is the same site at
//!   another port. Typed in the address bar (`none`), from another site, or from a document
//!   of the views port itself, whose origin is opaque, is refused.

use std::net::SocketAddr;

use hyper::Uri;
use hyper::header::{AsHeaderName, HOST, HeaderMap, HeaderName, ORIGIN};

use crate::server;

/// The `Sec-Fetch-Site` header, which `hyper` does not name.
const SEC_FETCH_SITE: &str = "sec-fetch-site";

/// The `Sec-Fetch-Dest` header, which `hyper` does not name.
const SEC_FETCH_DEST: &str = "sec-fetch-dest";

/// The `Host` values a request to a server listening on `bound` may carry, in lowercase.
pub(crate) fn hosts(bound: &[SocketAddr]) -> Vec<String> {
    let mut hosts = Vec::new();
    for address in bound {
        hosts.push(address.to_string());
        if address.ip().is_loopback() {
            let port = address.port();
            hosts.push(format!("localhost:{port}"));
            hosts.push(format!("[::1]:{port}"));
        }
    }
    hosts
}

/// Why the request to `uri` with `headers` is refused before anything else of it is read, or
/// none: `hosts` are the server's own, as [`hosts`] gives them.
pub(crate) fn refused(uri: &Uri, headers: &HeaderMap, hosts: &[String]) -> Option<&'static str> {
    let host = match own_host(uri, headers, hosts) {
        Ok(host) => host,
        Err(why) => return Some(why),
    };
    if !server::of_api(uri.path()) {
        return None;
    }
    let origin = only(headers, &ORIGIN).map(str::to_ascii_lowercase);
    if headers.contains_key(ORIGIN) && origin != Some(format!("http://{host}")) {
        return Some("Only this server's own pages may call it.");
    }
    let site = HeaderName::from_static(SEC_FETCH_SITE);
    if headers.contains_key(&site) && !matches!(only(headers, &site), Some("same-origin" | "none"))
    {
        return Some("Only this server's own pages may call it.");
    }
    None
}

/// Why a request to the views port, to `uri` with `headers`, is refused before anything else
/// of it is read, or none: `hosts` are that port's own, as [`hosts`] gives them for its
/// addresses.
pub(crate) fn view_refused(
    uri: &Uri,
    headers: &HeaderMap,
    hosts: &[String],
) -> Option<&'static str> {
    if let Err(why) = own_host(uri, headers, hosts) {
        return Some(why);
    }
    let dest = HeaderName::from_static(SEC_FETCH_DEST);
    if headers.contains_key(&dest) && only(headers, &dest) != Some("iframe") {
        return Some("An agent's view is shown only in a frame of Swarmed's page.");
    }
    let site = HeaderName::from_static(SEC_FETCH_SITE);
    if headers.contains_key(&site) && only(headers, &site) != Some("same-site") {
        return Some("An agent's view is shown only in a frame of Swarmed's page.");
    }
    None
}

/// The `Host` of a request to `uri` with `headers`, in lowercase, if it is one of `hosts`; else
/// why the request is refused.
fn own_host(uri: &Uri, headers: &HeaderMap, hosts: &[String]) -> Result<String, &'static str> {
    if uri.authority().is_some() {
        return Err("A request names its address in its Host header alone.");
    }
    let Some(host) = host(headers) else {
        return Err("A request needs one Host header.");
    };
    if !hosts.contains(&host) {
        return Err("This server is not reached by that name.");
    }
    Ok(host)
}

/// The `Host` `headers` hold once, in lowercase: one of the server's own names once the guard
/// let the request through.
pub(crate) fn host(headers: &HeaderMap) -> Option<String> {
    only(headers, &HOST).map(str::to_ascii_lowercase)
}

/// The origin at `port` of the name `host` reached the server by: `http://`, the name without
/// its port, and `port`. `[::1]` keeps its brackets.
pub(crate) fn origin_at(host: &str, port: u16) -> String {
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    format!("http://{name}:{port}")
}

/// The value of `name` if `headers` hold it once, as text.
pub(crate) fn only(headers: &HeaderMap, name: impl AsHeaderName) -> Option<&str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?;
    if values.next().is_some() {
        return None;
    }
    value.to_str().ok()
}

#[cfg(test)]
mod tests {
    use hyper::Request;

    use super::*;

    /// Why `request` is refused, if it is.
    fn refused_of(request: &Request<()>, hosts: &[String]) -> Option<&'static str> {
        refused(request.uri(), request.headers(), hosts)
    }

    fn request(headers: &[(&str, &str)]) -> Request<()> {
        let mut request = Request::builder().uri("/api");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        request.body(()).expect("a request")
    }

    fn served() -> Vec<String> {
        let bound = [
            "127.0.0.1:24287".parse().expect("an address"),
            "100.101.102.103:24287".parse().expect("an address"),
        ];
        hosts(&bound)
    }

    #[test]
    fn loopback_is_reached_by_its_names_and_the_tailnet_by_its_address() {
        assert_eq!(
            served(),
            [
                "127.0.0.1:24287",
                "localhost:24287",
                "[::1]:24287",
                "100.101.102.103:24287"
            ]
        );
    }

    #[test]
    fn a_request_to_one_of_its_own_names_from_its_own_page_is_let_through() {
        let hosts = served();
        for host in [
            "127.0.0.1:24287",
            "LOCALHOST:24287",
            "100.101.102.103:24287",
        ] {
            assert_eq!(
                refused_of(&request(&[("host", host)]), &hosts),
                None,
                "{host}"
            );
        }
        let own = request(&[
            ("host", "100.101.102.103:24287"),
            ("origin", "http://100.101.102.103:24287"),
            ("sec-fetch-site", "same-origin"),
        ]);
        assert_eq!(refused_of(&own, &hosts), None);
        let typed = request(&[("host", "localhost:24287"), ("sec-fetch-site", "none")]);
        assert_eq!(refused_of(&typed, &hosts), None);
    }

    #[test]
    fn another_name_origin_or_site_is_refused() {
        let hosts = served();
        let refusals = [
            request(&[]),
            request(&[("host", "evil.test")]),
            request(&[("host", "evil.test:24287")]),
            request(&[("host", "127.0.0.1:1")]),
            request(&[("host", "127.0.0.1:24287"), ("host", "evil.test")]),
            request(&[("host", "127.0.0.1:24287"), ("origin", "http://evil.test")]),
            request(&[("host", "127.0.0.1:24287"), ("origin", "null")]),
            request(&[
                ("host", "127.0.0.1:24287"),
                ("origin", "https://127.0.0.1:24287"),
            ]),
            request(&[
                ("host", "127.0.0.1:24287"),
                ("origin", "http://localhost:24287"),
            ]),
            request(&[
                ("host", "127.0.0.1:24287"),
                ("sec-fetch-site", "cross-site"),
            ]),
            request(&[("host", "127.0.0.1:24287"), ("sec-fetch-site", "same-site")]),
        ];
        for asked in refusals {
            assert!(
                refused_of(&asked, &hosts).is_some(),
                "{:?}",
                asked.headers()
            );
        }
        let absolute = Request::builder()
            .uri("http://127.0.0.1:24287/api")
            .header("host", "127.0.0.1:24287")
            .body(())
            .expect("a request");
        assert!(refused_of(&absolute, &hosts).is_some());
    }

    #[test]
    fn the_views_port_takes_its_own_names_and_a_frame_of_the_same_site_alone() {
        let bound = ["127.0.0.1:24288".parse().expect("an address")];
        let hosts = hosts(&bound);
        let view_refused_of =
            |request: &Request<()>| view_refused(request.uri(), request.headers(), &hosts);
        let framed = request(&[
            ("host", "127.0.0.1:24288"),
            ("sec-fetch-dest", "iframe"),
            ("sec-fetch-site", "same-site"),
        ]);
        assert_eq!(view_refused_of(&framed), None);
        // A browser that says nothing of where a fetch is from or for is let through.
        assert_eq!(view_refused_of(&request(&[("host", "[::1]:24288")])), None);
        for refusal in [
            request(&[("host", "127.0.0.1:24287")]),
            request(&[("host", "evil.test:24288")]),
            request(&[("host", "127.0.0.1:24288"), ("sec-fetch-dest", "document")]),
            request(&[
                ("host", "127.0.0.1:24288"),
                ("sec-fetch-dest", "iframe"),
                ("sec-fetch-dest", "iframe"),
            ]),
            request(&[
                ("host", "127.0.0.1:24288"),
                ("sec-fetch-site", "cross-site"),
            ]),
            request(&[
                ("host", "127.0.0.1:24288"),
                ("sec-fetch-site", "same-origin"),
            ]),
            request(&[("host", "127.0.0.1:24288"), ("sec-fetch-site", "none")]),
        ] {
            assert!(
                view_refused_of(&refusal).is_some(),
                "{:?}",
                refusal.headers()
            );
        }
    }

    #[test]
    fn an_origin_at_another_port_keeps_the_name_it_was_reached_by() {
        assert_eq!(
            origin_at("127.0.0.1:24287", 24_288),
            "http://127.0.0.1:24288"
        );
        assert_eq!(
            origin_at("localhost:24288", 24_287),
            "http://localhost:24287"
        );
        assert_eq!(origin_at("[::1]:24287", 24_288), "http://[::1]:24288");
        assert_eq!(
            origin_at("100.101.102.103:24287", 24_288),
            "http://100.101.102.103:24288"
        );
    }
}
