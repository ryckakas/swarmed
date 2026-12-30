//! What a document for a frame is sent with, so that it stays off the network: two headers, which
//! belong together at every door that gives such documents out over HTTP or in its manner.
//!
//! - **`Content-Security-Policy`,** which every browser heeds: what the document may load and
//!   connect to by the ways that a policy names.
//! - **`Connection-Allowlist`,** which not every browser heeds: the origins that anything in the
//!   document may connect to, whichever way it does. What does not heed it does not complain, so
//!   [`super::rule`] says how a page finds out.
//!
//! The second is as narrow as the first, and never narrows it: an app that declared a `wss:`
//! origin has it listed as `https:`, the one way the list takes it, and is kept to `wss:` there by
//! its policy.

use std::ops::Deref;

use super::VIEW_POLICY;

/// The value of `Connection-Allowlist` that lets a document connect to nothing.
///
/// Never an empty value in its place: that counts as no header at all.
pub const NO_CONNECTIONS: &str = "()";

/// What a document for a frame is sent with. It reads as the text of its
/// `Content-Security-Policy`, and [`connections`](Self::connections) is the value of the
/// `Connection-Allowlist` that has to go with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentPolicy {
    policy: String,
    connections: String,
}

impl DocumentPolicy {
    /// What an agent's view is sent with.
    #[must_use]
    pub fn of_view() -> Self {
        Self {
            policy: VIEW_POLICY.to_owned(),
            connections: NO_CONNECTIONS.to_owned(),
        }
    }

    /// What an app is sent with whose policy is `policy` and lets it reach the origins `reaches`.
    pub(crate) fn of_app(policy: &str, reaches: &[String]) -> Self {
        Self {
            policy: policy.to_owned(),
            connections: listed(reaches).unwrap_or_else(|| NO_CONNECTIONS.to_owned()),
        }
    }

    /// What the check ([`super::VIEW_CHECK`]) is sent with by the server at `origin`: as a view, but
    /// that its policy lets it ask that server. So it is the list alone that can keep it from that.
    ///
    /// The origin is written out, since not every browser takes `'self'` for anything in a document
    /// without an origin of its own.
    #[must_use]
    pub fn of_check(origin: &str) -> Self {
        Self::of_view().and(&format!("connect-src {origin}"))
    }

    /// The same with `directives` after those of its policy.
    #[must_use]
    pub fn and(mut self, directives: &str) -> Self {
        self.policy.push_str("; ");
        self.policy.push_str(directives);
        self
    }

    /// The value of the `Connection-Allowlist` to send beside the policy.
    #[must_use]
    pub fn connections(&self) -> &str {
        &self.connections
    }
}

impl Deref for DocumentPolicy {
    type Target = str;

    fn deref(&self) -> &str {
        &self.policy
    }
}

/// The list of `origins`, each once and in their order. None if one of them cannot be listed: a
/// list that says less than was meant is no better than one that lets nothing through.
fn listed(origins: &[String]) -> Option<String> {
    let mut entries: Vec<String> = Vec::new();
    for origin in origins {
        let entry = entry_of(origin)?;
        if !entries.contains(&entry) {
            entries.push(entry);
        }
    }
    Some(format!("({})", entries.join(" ")))
}

/// `origin` as an entry of the list, if it is one that [`crate::app_policy`] lets through.
fn entry_of(origin: &str) -> Option<String> {
    let host = ["https://", "wss://"]
        .iter()
        .find_map(|scheme| origin.strip_prefix(scheme))?;
    // None of these can end the quoted text or stand for more than itself, but for the `*` that
    // begins a host.
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b':');
    let named = host.strip_prefix("*.").unwrap_or(host);
    (!named.is_empty() && named.bytes().all(plain)).then(|| format!("\"https://{host}\""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AppCsp, app_policy};

    fn texts(all: &[&str]) -> Vec<String> {
        all.iter().map(|one| (*one).to_owned()).collect()
    }

    /// The list of an app whose server declared these, and what of them its policy lets through.
    fn of_declared(connect: &[&str], resources: &[&str]) -> (String, Vec<String>) {
        let built = app_policy(&AppCsp {
            connect: texts(connect),
            resources: texts(resources),
            ..AppCsp::default()
        });
        let sent = DocumentPolicy::of_app(&built.policy, &built.reaches);
        assert_eq!(&*sent, built.policy);
        (sent.connections().to_owned(), built.reaches)
    }

    #[test]
    fn a_view_connects_to_nothing_and_an_app_to_what_its_policy_lets_through() {
        assert_eq!(&*DocumentPolicy::of_view(), VIEW_POLICY);
        assert_eq!(DocumentPolicy::of_view().connections(), "()");
        for (connect, resources, list) in [
            (&[][..], &[][..], "()"),
            (
                &["https://api.example.com"],
                &[],
                r#"("https://api.example.com")"#,
            ),
            (
                &["https://a.example.com:8443"],
                &["https://*.b.example.com", "https://c.example.com/"],
                r#"("https://a.example.com:8443" "https://*.b.example.com" "https://c.example.com")"#,
            ),
            // One origin, however often it is declared.
            (
                &["https://a.example.com", "HTTPS://A.example.com/"],
                &["https://a.example.com"],
                r#"("https://a.example.com")"#,
            ),
            // The list takes a socket by its `https` name, which may be declared beside it.
            (
                &["wss://a.example.com:9000"],
                &[],
                r#"("https://a.example.com:9000")"#,
            ),
            (
                &[
                    "wss://a.example.com",
                    "https://b.example.com",
                    "https://a.example.com",
                ],
                &[],
                r#"("https://a.example.com" "https://b.example.com")"#,
            ),
        ] {
            assert_eq!(of_declared(connect, resources).0, list, "{connect:?}");
        }
    }

    #[test]
    fn what_an_apps_policy_refuses_is_in_no_list() {
        let refused = [
            "http://a.example.com",
            "ws://a.example.com",
            "a.example.com",
            "https://",
            "https://*",
            "https://*.",
            "https://localhost",
            "https://127.0.0.1",
            "https://[::1]",
            "https://a.example.com/path",
            "https://a.example.com:",
            "https://a.example.com:123456",
            "https://a..example.com",
            "https://-a.example.com",
            "https://a.*.example.com",
            "https://user@a.example.com",
            "https://a.example.com\" \"https://b.example.com",
            "https://a.example.com) (",
            "https://a.example.com\r\nX: y",
            "https://ä.example.com",
            "",
            "*",
        ];
        assert_eq!(of_declared(&refused, &refused), ("()".to_owned(), vec![]));
        let mut all = refused.to_vec();
        all.push("https://good.example.com");
        assert_eq!(
            of_declared(&all[refused.len() - 5..], &[]).0,
            r#"("https://good.example.com")"#
        );
    }

    #[test]
    fn an_origin_that_cannot_be_listed_leaves_a_list_that_lets_nothing_through() {
        for odd in [
            "",
            "https://",
            "https://*.",
            "https://*",
            "http://a.example.com",
            "a.example.com",
            "https://a.example.com\"",
            "https://a.example.com\\",
            "https://a.example.com b",
            "https://a.example.com/x",
            "https://a.example.com\n",
            "https://ä.example.com",
            "https://a.example.com;x",
        ] {
            let origins = texts(&["https://good.example.com", odd]);
            let sent = DocumentPolicy::of_app("default-src 'none'", &origins);
            assert_eq!(sent.connections(), "()", "{odd:?}");
        }
    }

    #[test]
    fn the_check_may_ask_its_own_server_and_the_list_alone_keeps_it_from_that() {
        let sent = DocumentPolicy::of_check("http://127.0.0.1:24288").and("sandbox allow-scripts");
        let policy =
            format!("{VIEW_POLICY}; connect-src http://127.0.0.1:24288; sandbox allow-scripts");
        assert_eq!(&*sent, policy);
        assert_eq!(sent.connections(), "()");
    }
}
