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

use std::net::SocketAddr;

use hyper::Uri;
use hyper::header::{HOST, HeaderMap, HeaderName, ORIGIN};

use crate::server;

/// The `Sec-Fetch-Site` header, which `hyper` does not name.
const SEC_FETCH_SITE: &str = "sec-fetch-site";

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
    if uri.authority().is_some() {
        return Some("A request names its address in its Host header alone.");
    }
    let Some(host) = only(headers, &HOST).map(str::to_ascii_lowercase) else {
        return Some("A request needs one Host header.");
    };
    if !hosts.contains(&host) {
        return Some("This server is not reached by that name.");
    }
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

/// The value of `name` if `headers` hold it once, as text.
fn only<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Option<&'a str> {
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
}
