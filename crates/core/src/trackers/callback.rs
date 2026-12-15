//! The browser coming back from a tracker's consent page, to a listener of Swarmed's own on
//! `127.0.0.1`.
//!
//! - **Only `GET /callback` with the state sent** is taken. Anything else (the browser's icon,
//!   a page of anyone's asking for the callback with another state or none, to end the sign-in
//!   with an error of its own) is answered "not found", and the listener waits on.
//! - **One connection at a time, none for long**: a request's head is read to at most
//!   [`MOST_HEAD`] bytes within [`HEAD_WAIT`]. A connection that says nothing in that time (a
//!   browser's preconnect, any program on the machine) is dropped, so it cannot hold the
//!   listener from the browser coming back.
//! - **Its query** gives the code and the issuer, or the server's refusal (`error`,
//!   `error_description`), each decoded. rmcp checks the state again as it trades the code.
//! - **The tab gets a plain page** saying how it went, the tracker's words escaped, and that it
//!   can be closed. Nothing on it loads anything.

use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// The most of a request's head that is read.
const MOST_HEAD: usize = 16 * 1024;

/// How long a connection has to say what it asks for.
pub(super) const HEAD_WAIT: Duration = Duration::from_secs(3);

/// What the browser brought back to the callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Came {
    /// The sign-in was allowed: the code to trade, and the issuer if named.
    Allowed {
        code: String,
        issuer: Option<String>,
    },
    /// The user or the server refused, in the server's words.
    Refused(String),
}

/// Percent-decodes a query's part, `+` as a space; a broken escape is kept as it is.
fn decoded(part: &str) -> String {
    let bytes = part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (byte, hex) {
            (b'%', Some(value)) => {
                out.push(value);
                at += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                at += 1;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The value of `key` in `query`, decoded.
fn value(query: &str, key: &str) -> Option<String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(name, _)| decoded(name) == key)
        .map(|(_, value)| decoded(value))
}

/// The state an authorization address (`https://…/authorize?…&state=…`) sends.
pub(super) fn state_of(url: &str) -> Option<String> {
    let (_, query) = url.split_once('?')?;
    value(query, "state").filter(|state| !state.is_empty())
}

/// What a request's target (`/callback?code=…`) brings back for the sign-in that sent
/// `state`, or `None` for a target that is not the callback, or not with that state.
pub(super) fn came(target: &str, state: &str) -> Option<Came> {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/callback" || value(query, "state").as_deref() != Some(state) {
        return None;
    }
    if let Some(error) = value(query, "error") {
        let said = value(query, "error_description").unwrap_or_default();
        let said = if said.trim().is_empty() {
            error
        } else {
            format!("{error}: {said}")
        };
        return Some(Came::Refused(said));
    }
    match value(query, "code") {
        Some(code) => Some(Came::Allowed {
            code,
            issuer: value(query, "iss"),
        }),
        None => Some(Came::Refused(
            "the tracker came back without a code".to_string(),
        )),
    }
}

/// The target of a request's head: `/callback?…` of `GET /callback?… HTTP/1.1`.
fn target_of(head: &str) -> Option<&str> {
    let mut words = head.lines().next()?.split_whitespace();
    (words.next()? == "GET").then_some(())?;
    words.next()
}

/// Reads a request's head from `stream`, up to its blank line or [`MOST_HEAD`] bytes.
async fn head_of(stream: &mut TcpStream) -> std::io::Result<String> {
    let mut head = Vec::new();
    let mut chunk = [0_u8; 1024];
    while head.len() < MOST_HEAD && !head.windows(4).any(|end| end == b"\r\n\r\n") {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        head.extend_from_slice(chunk.get(..read).unwrap_or_default());
    }
    Ok(String::from_utf8_lossy(&head).into_owned())
}

/// Writes `status` and `body`, an HTML page, as the answer on `stream`, and closes it.
pub(super) async fn answer(stream: &mut TcpStream, status: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    // A tab already gone has nothing to be told.
    stream.write_all(response.as_bytes()).await.ok();
    stream.shutdown().await.ok();
}

/// Waits on `listener` for the browser to come back to the callback of the sign-in that sent
/// `state`, answering anything else "not found", and dropping a connection that says nothing
/// within `head_wait`; returns what it brought, with the connection to answer it on.
pub(super) async fn next_callback(
    listener: &TcpListener,
    state: &str,
    head_wait: Duration,
) -> std::io::Result<(TcpStream, Came)> {
    loop {
        let (mut stream, _) = listener.accept().await?;
        let Ok(Ok(head)) = tokio::time::timeout(head_wait, head_of(&mut stream)).await else {
            // Silent, or gone: nothing to answer.
            continue;
        };
        match target_of(&head).and_then(|target| came(target, state)) {
            Some(came) => return Ok((stream, came)),
            None => answer(&mut stream, "404 Not Found", &page("Nothing here.")).await,
        }
    }
}

/// `text` safe to put in a page.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A plain page saying `text`, which is escaped.
pub(super) fn page(text: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Swarmed</title></head>\
         <body style=\"font-family: system-ui, sans-serif; margin: 3em\"><p>{}</p></body></html>",
        escaped(text)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_callbacks_query_is_read_decoded() {
        assert_eq!(
            came(
                "/callback?code=a%2Fb+c&state=s-1&iss=https%3A%2F%2Fauth.example",
                "s-1"
            ),
            Some(Came::Allowed {
                code: "a/b c".to_string(),
                issuer: Some("https://auth.example".to_string()),
            })
        );
        assert_eq!(
            came(
                "/callback?error=access_denied&error_description=The+user+said+no&state=s",
                "s"
            ),
            Some(Came::Refused("access_denied: The user said no".to_string()))
        );
        assert_eq!(
            came("/callback?state=s&error=access_denied", "s"),
            Some(Came::Refused("access_denied".to_string()))
        );
        assert!(matches!(
            came("/callback?state=s", "s"),
            Some(Came::Refused(_))
        ));
        // Not the callback, or not with the state sent: an error of anyone's included.
        assert_eq!(came("/favicon.ico", "s"), None);
        assert_eq!(came("/callbackx?code=a&state=s", "s"), None);
        assert_eq!(came("/callback?code=a&state=other", "s"), None);
        assert_eq!(came("/callback?error=x", "s"), None);
        assert_eq!(decoded("100%"), "100%");
        assert_eq!(
            target_of("GET /callback?x HTTP/1.1\r\nHost: h\r\n\r\n"),
            Some("/callback?x")
        );
        assert_eq!(target_of("POST /callback HTTP/1.1\r\n\r\n"), None);
        assert_eq!(
            state_of("https://auth.example/authorize?client_id=c&state=a%2Bb&scope=read")
                .as_deref(),
            Some("a+b")
        );
        assert_eq!(state_of("https://auth.example/authorize?client_id=c"), None);
    }

    #[test]
    fn the_page_says_its_words_and_runs_nothing() {
        let said = page("Refused: <script>alert(1)</script> & \"more\"");
        assert!(said.contains("&lt;script&gt;alert(1)&lt;/script&gt; &amp; &quot;more&quot;"));
        assert!(!said.contains("<script>"));
    }

    /// What a browser asking for `target` on `port` is answered.
    async fn asked(port: u16, target: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("connects");
        let request = format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        stream.write_all(request.as_bytes()).await.expect("asks");
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.expect("reads");
        answer
    }

    /// A connection that says nothing, then a page ending the sign-in with another state, then
    /// the browser asking for its icon and coming back to the callback.
    async fn browse(port: u16) -> [String; 3] {
        let silent = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("connects");
        let stray = asked(port, "/callback?error=access_denied&state=guessed").await;
        let icon = asked(port, "/favicon.ico").await;
        let back = asked(port, "/callback?code=c1&state=s1").await;
        drop(silent);
        [stray, icon, back]
    }

    #[tokio::test]
    async fn the_listener_waits_past_silence_and_strangers_for_its_callback() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("binds");
        let port = listener.local_addr().expect("bound").port();
        let browser = tokio::spawn(browse(port));
        let wait = Duration::from_millis(200);
        let (mut stream, came) = next_callback(&listener, "s1", wait)
            .await
            .expect("comes back");
        assert_eq!(
            came,
            Came::Allowed {
                code: "c1".to_string(),
                issuer: None
            }
        );
        answer(&mut stream, "200 OK", &page("Signed in.")).await;
        let [stray, icon, back] = browser.await.expect("the browser ran");
        assert!(stray.starts_with("HTTP/1.1 404"), "{stray}");
        assert!(icon.starts_with("HTTP/1.1 404"), "{icon}");
        assert!(back.starts_with("HTTP/1.1 200 OK"), "{back}");
        assert!(back.contains("Signed in."), "{back}");
    }
}
