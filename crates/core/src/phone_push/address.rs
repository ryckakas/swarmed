//! Where a push may be sent: to Google's push service, and nowhere else.
//!
//! - **The phone says its address, and the host goes there.** So whoever has a phone could have this
//!   Mac call on anything it reaches, unless one function says what an address may be: [`taken`]. It
//!   is asked as a phone registers and again before each push, since the database is a file.
//! - **It judges the address as it was parsed,** never the text, which a parser may read otherwise
//!   than the eye does.
//! - **It takes only what is written as the parser itself writes it.** The push service gives its
//!   addresses out like that. Whatever the parser had to put right has another reason to be there: a
//!   line break or a tab inside, a backslash, capitals in the host, a port that is the usual one.

use url::Url;

/// The one host that pushes go to.
const HOST: &str = "fcm.googleapis.com";

/// The longest address that is taken, in bytes. Those of today have some 200.
const LONGEST: usize = 2048;

/// `written` as an address that a push may be sent to, or none for anything else.
pub(super) fn taken(written: &str) -> Option<Url> {
    if written.len() > LONGEST {
        return None;
    }
    let address = Url::parse(written).ok()?;
    let there = address.scheme() == "https"
        && address.host_str() == Some(HOST)
        && address.port().is_none()
        && address.username().is_empty()
        && address.password().is_none();
    (there && address.as_str() == written).then_some(address)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_addresses_of_googles_push_service_are_taken_as_they_are() {
        for path in ["wp/fI3_x-9:APA91bE", "fcm/send/fI3_x-9:APA91bE"] {
            let written = format!("https://fcm.googleapis.com/{path}");
            let address = taken(&written).expect("is taken");
            assert_eq!(address.as_str(), written);
        }
        let longest = format!("https://fcm.googleapis.com/{}", "a".repeat(LONGEST - 27));
        assert_eq!(longest.len(), LONGEST);
        assert!(taken(&longest).is_some());
        assert!(taken(&format!("{longest}a")).is_none());
    }

    #[test]
    fn nothing_else_is_taken() {
        for written in [
            "",
            "fcm.googleapis.com/wp/a",
            "http://fcm.googleapis.com/wp/a",
            "ftp://fcm.googleapis.com/wp/a",
            "https://example.com/wp/a",
            "https://googleapis.com/wp/a",
            "https://www.fcm.googleapis.com/wp/a",
            "https://fcm.googleapis.com.example.com/wp/a",
            "https://fcm.googleapis.com@example.com/wp/a",
            "https://example.com/fcm.googleapis.com/wp/a",
            "https://example.com/#https://fcm.googleapis.com/wp/a",
            "https://user@fcm.googleapis.com/wp/a",
            "https://user:password@fcm.googleapis.com/wp/a",
            "https://:password@fcm.googleapis.com/wp/a",
            "https://@fcm.googleapis.com/wp/a",
            "https://fcm.googleapis.com:8443/wp/a",
            "https://fcm.googleapis.com:443/wp/a",
            "https://127.0.0.1/wp/a",
            "https://[::1]/wp/a",
            "https://142.250.0.95/wp/a",
            "https://FCM.googleapis.com/wp/a",
            "HTTPS://fcm.googleapis.com/wp/a",
            "https://fcm.googleapis.com./wp/a",
            "https://fcm.google\tapis.com/wp/a",
            "https://fcm.googleapis.com/wp\n/a",
            "https://fcm.googleapis.com/wp/a\r\nHost: example.com",
            "https://fcm.googleapis.com\\@example.com/wp/a",
            "https:\\\\fcm.googleapis.com\\wp\\a",
            " https://fcm.googleapis.com/wp/a",
            "https://fcm.googleapis.com/wp/a\n",
            "https:fcm.googleapis.com/wp/a",
            "https://fcm\u{ff0e}googleapis.com/wp/a",
            "https://fcm.googleapis.com/wp/../a",
        ] {
            assert!(taken(written).is_none(), "{written:?}");
        }
    }
}
