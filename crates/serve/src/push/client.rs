//! The client that hands a push to Google's push service, made in this one place: `clippy.toml`
//! refuses the usual ways to make one anywhere else.
//!
//! - **`https` alone, and where the push says.** The core has judged the address (`phone_push/address.rs`
//!   there), and nothing here leads away from it: no redirect is followed, and no proxy is used, of
//!   the environment's or the system's, which would learn when each push is sent.
//! - **TLS is the system's, and named.** The build has rustls too, for iroh alone and with no
//!   cryptography set up for anybody else. Which of the two a client takes by itself hangs on what
//!   other crates have turned on.
//! - **A connection for each push,** over HTTP/1.1. There are few, and a connection that was kept is
//!   dead once the Mac has slept: the push sent over it would wait for its whole time in vain. Nor is
//!   any open to Google while nothing is sent.
//! - **Each is sent once.** Whether it is tried again is for the core to say (`phone_push/tries.rs`).
//! - **Of the answer only its status counts,** and how long to wait, if that is said in seconds. Its
//!   body is not read.
//! - **A failure is passed on without its text,** which has the address in it.
//! - **Nothing is logged.** `reqwest` would name the host it connects to, and what it is built on more.
//!   They do so by `log` and `tracing`, which are compiled out (`phone/endpoint.rs`).
//! - **No test reaches Google,** also when it is written wrong. In a test build no name is looked up:
//!   the test alone says where one leads, by default nowhere, and the client can speak from this
//!   computer to itself alone. There is no such choice in any other build.

use std::time::Duration;

use hyper::header::{HeaderMap, RETRY_AFTER};
use reqwest::redirect::Policy;
use reqwest::{Client, ClientBuilder, retry, tls};
use swarmed_core::{PHONE_PUSH_ANSWER_WITHIN, PhonePushAnswer, PhonePushMessage};

/// Google's push service, as this Mac speaks to it. A clone is the same one.
#[derive(Debug, Clone)]
pub(crate) struct PushService {
    /// None if the system's TLS cannot be set up, which then counts as not reached.
    client: Option<Client>,
}

/// All that a client is for pushes, whichever build it is in.
fn configured() -> ClientBuilder {
    Client::builder()
        .tls_backend_native()
        .tls_version_min(tls::Version::TLS_1_2)
        .https_only(true)
        .redirect(Policy::none())
        .no_proxy()
        .referer(false)
        .retry(retry::never())
        .http1_only()
        .pool_max_idle_per_host(0)
        .timeout(PHONE_PUSH_ANSWER_WITHIN)
}

impl Default for PushService {
    #[cfg(not(test))]
    fn default() -> Self {
        Self::by(configured())
    }

    #[cfg(test)]
    fn default() -> Self {
        Self::led_by(Nowhere, None)
    }
}

impl PushService {
    fn by(configured: ClientBuilder) -> Self {
        #[expect(
            clippy::disallowed_methods,
            reason = "the one place that makes a client for pushes"
        )]
        let client = configured.build();
        Self {
            client: client.ok(),
        }
    }

    /// Sends `message`, and says what the push service answered.
    pub(crate) async fn answers(&self, message: &PhonePushMessage) -> PhonePushAnswer {
        let Some(client) = &self.client else {
            return PhonePushAnswer::None;
        };
        let to = client.post(message.address().clone());
        let request = message
            .headers()
            .fold(to, |request, (name, value)| request.header(name, value));
        let answer = request.body(message.body().to_vec()).send().await;
        answer.map_or(PhonePushAnswer::None, |answer| PhonePushAnswer::Status {
            status: answer.status().as_u16(),
            retry_after: retry_after(answer.headers()),
        })
    }
}

/// How long the push service asks to wait, if it says so in seconds. It may name a day and an hour
/// too, which counts as nothing said.
fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let said = headers.get(RETRY_AFTER)?.to_str().ok()?;
    said.trim().parse().ok().map(Duration::from_secs)
}

/// Leads every name nowhere: what a test has that says nothing of the push service.
#[cfg(test)]
struct Nowhere;

#[cfg(test)]
impl reqwest::dns::Resolve for Nowhere {
    fn resolve(&self, _name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async { Err("no test looks up a name".into()) })
    }
}

#[cfg(test)]
impl PushService {
    /// The same client, where `names` says where each name leads, and that takes the certificate
    /// `trusted` beside those that the system does.
    pub(crate) fn led_by(
        names: impl reqwest::dns::Resolve + 'static,
        trusted: Option<reqwest::Certificate>,
    ) -> Self {
        let led = configured()
            .dns_resolver(names)
            .local_address(std::net::IpAddr::from(std::net::Ipv4Addr::LOCALHOST))
            .tls_certs_merge(trusted);
        Self::by(led)
    }
}

#[cfg(test)]
mod tests {
    use hyper::header::HeaderValue;

    use super::*;

    #[test]
    fn a_wait_counts_that_is_said_in_seconds() {
        let after = |said: &'static str| {
            let said = HeaderValue::from_static(said);
            retry_after(&HeaderMap::from_iter([(RETRY_AFTER, said)]))
        };
        assert_eq!(after("120"), Some(Duration::from_secs(120)));
        assert_eq!(after(" 0 "), Some(Duration::ZERO));
        for nothing in ["", "soon", "-1", "1.5", "Wed, 30 Dec 2026 07:28:00 GMT"] {
            assert_eq!(after(nothing), None, "{nothing}");
        }
        assert_eq!(retry_after(&HeaderMap::new()), None);
    }

    /// As every other build makes it. By rustls, for which nobody has set up any cryptography, there
    /// would be none.
    #[test]
    fn the_released_client_is_made() {
        assert!(PushService::by(configured()).client.is_some());
    }

    #[tokio::test]
    async fn it_goes_nowhere_without_tls() {
        let service = PushService::default();
        let client = service.client.as_ref().expect("is made");
        let asked = client.get("http://127.0.0.1:9/").send().await;
        assert!(asked.expect_err("is refused").is_builder(), "it was tried");
    }
}
