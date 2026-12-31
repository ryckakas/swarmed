//! A small HTTP/1.1 client over a socket: what a browser sends, written out, so that the tests
//! can send what a browser would not, and read a stream as it comes.

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::events::PING_EVERY;

/// An answer of the server.
#[derive(Debug)]
pub(super) struct Answer {
    pub(super) status: u16,
    pub(super) headers: Vec<(String, String)>,
    pub(super) body: Vec<u8>,
}

impl Answer {
    /// The value of header `name`, if the answer has it.
    pub(super) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(named, _)| named.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The body, as JSON.
    pub(super) fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&self.body)))
    }

    /// The `{error}` of a refusal.
    pub(super) fn error(&self) -> String {
        self.json()["error"]
            .as_str()
            .unwrap_or_else(|| panic!("no error: {self:?}"))
            .to_owned()
    }
}

/// A request: its method and path, its headers beside `Host`, and its body.
pub(super) struct Asked<'a> {
    pub(super) method: &'a str,
    pub(super) path: &'a str,
    /// The `Host` sent: the server's own address when none.
    pub(super) host: Option<&'a str>,
    pub(super) headers: Vec<(&'a str, String)>,
    pub(super) body: Option<Vec<u8>>,
}

impl<'a> Asked<'a> {
    pub(super) fn new(method: &'a str, path: &'a str) -> Self {
        Self {
            method,
            path,
            host: None,
            headers: Vec::new(),
            body: None,
        }
    }

    pub(super) fn header(mut self, name: &'a str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    pub(super) fn token(self, token: &str) -> Self {
        self.header("Authorization", format!("Bearer {token}"))
    }

    pub(super) fn json(mut self, value: &Value) -> Self {
        self.body = Some(serde_json::to_vec(value).expect("JSON"));
        self.header("Content-Type", "application/json")
    }

    /// The request as written on the wire, up to its body.
    fn head(&self, address: SocketAddr) -> String {
        let host = self.host.map_or_else(|| address.to_string(), str::to_owned);
        let mut head = format!("{} {} HTTP/1.1\r\nHost: {host}\r\n", self.method, self.path);
        for (name, value) in &self.headers {
            write!(head, "{name}: {value}\r\n").expect("a string takes it");
        }
        // A length of its own, said by a test, is sent as it is.
        if !self
            .headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        {
            let length = self.body.as_ref().map_or(0, Vec::len);
            write!(head, "Content-Length: {length}\r\n").expect("a string takes it");
        }
        head.push_str("Connection: close\r\n\r\n");
        head
    }

    /// Sends the request and leaves its answer unread.
    pub(super) fn sent(&self, address: SocketAddr) -> TcpStream {
        let mut stream = TcpStream::connect(address).expect("connects");
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .expect("a timeout");
        stream
            .write_all(self.head(address).as_bytes())
            .expect("writes");
        if let Some(body) = &self.body {
            stream.write_all(body).expect("writes");
        }
        stream
    }

    /// Sends the request and reads the whole answer.
    pub(super) fn send(&self, address: SocketAddr) -> Answer {
        let mut reader = BufReader::new(self.sent(address));
        let (status, headers) = head_of(&mut reader);
        let chunked = headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("transfer-encoding") && value.eq_ignore_ascii_case("chunked")
        });
        let mut body = Vec::new();
        if chunked {
            body = std::iter::from_fn(|| chunk_of(&mut reader))
                .flatten()
                .collect();
        } else {
            reader.read_to_end(&mut body).expect("reads");
        }
        Answer {
            status,
            headers,
            body,
        }
    }

    /// Sends the request and reads its answer's lines as they come.
    pub(super) fn stream(&self, address: SocketAddr) -> (Answer, Lines) {
        let mut reader = BufReader::new(self.sent(address));
        let (status, headers) = head_of(&mut reader);
        let answer = Answer {
            status,
            headers,
            body: Vec::new(),
        };
        let lines = Lines {
            reader,
            pending: Vec::new(),
        };
        (answer, lines)
    }
}

/// The status and headers of an answer.
fn head_of(reader: &mut BufReader<TcpStream>) -> (u16, Vec<(String, String)>) {
    let mut line = String::new();
    reader.read_line(&mut line).expect("a status line");
    let status = line
        .split(' ')
        .nth(1)
        .and_then(|status| status.parse().ok())
        .unwrap_or_else(|| panic!("a status: {line:?}"));
    let mut headers = Vec::new();
    loop {
        line.clear();
        reader.read_line(&mut line).expect("a header");
        let Some((name, value)) = line.trim_end().split_once(':') else {
            return (status, headers);
        };
        headers.push((name.trim().to_owned(), value.trim().to_owned()));
    }
}

/// The next chunk of a chunked body, or none at its end.
fn chunk_of(reader: &mut BufReader<TcpStream>) -> Option<Vec<u8>> {
    let mut size = String::new();
    if reader.read_line(&mut size).ok()? == 0 {
        return None;
    }
    chunk_after(reader, &size)
}

/// The lines of a streamed answer, as they come.
pub(super) struct Lines {
    reader: BufReader<TcpStream>,
    pending: Vec<u8>,
}

/// What came next on a stream.
#[derive(Debug, PartialEq)]
pub(super) enum Next {
    Line(Value),
    /// The stream ended.
    Ended,
    /// Nothing came for as long as was waited.
    Quiet,
}

impl Next {
    fn is_ping(&self) -> bool {
        matches!(self, Self::Line(line) if line["ping"].is_u64())
    }
}

impl Lines {
    /// The next line, waiting at most `wait` for each piece of it.
    pub(super) fn next(&mut self, wait: Duration) -> Next {
        self.reader
            .get_ref()
            .set_read_timeout(Some(wait))
            .expect("a timeout");
        loop {
            let piece = match self.line_read() {
                Some(line) => return Next::Line(line),
                None => self.piece(),
            };
            match piece {
                Some(Ok(piece)) => self.pending.extend(piece),
                Some(Err(())) => return Next::Quiet,
                None => return Next::Ended,
            }
        }
    }

    /// The first line of what was read, taken, if a whole one was.
    fn line_read(&mut self) -> Option<Value> {
        let end = self.pending.iter().position(|byte| *byte == b'\n')?;
        let line: Vec<u8> = self.pending.drain(..=end).collect();
        Some(serde_json::from_slice(&line).expect("a line of JSON"))
    }

    /// The next chunk; an error when none came in time, none at the end.
    fn piece(&mut self) -> Option<Result<Vec<u8>, ()>> {
        let mut size = String::new();
        match self.reader.read_line(&mut size) {
            Ok(0) => return None,
            Ok(_) => {}
            Err(_) => return Some(Err(())),
        }
        chunk_after(&mut self.reader, &size).map(Ok)
    }

    /// The next line that is not a ping.
    pub(super) fn next_said(&mut self, wait: Duration) -> Next {
        let said = std::iter::repeat_with(|| self.next(wait)).find(|next| !next.is_ping());
        said.unwrap_or(Next::Ended)
    }

    /// Reads on to the ping that a stream begins with. It need not be the first line: an event that
    /// waits already can go before it. One that comes only when the next is due is too late.
    #[track_caller]
    pub(super) fn pinged(&mut self) {
        let until = Instant::now() + PING_EVERY / 2;
        let mut came = Vec::new();
        let is_other = |next: &Next| matches!(next, Next::Line(_)) && !next.is_ping();
        while came.last().is_none_or(is_other) && Instant::now() < until {
            let left = until.saturating_duration_since(Instant::now());
            // No wait at all would be no limit.
            came.push(self.next(left.max(Duration::from_millis(1))));
        }
        let pinged = came.last().is_some_and(Next::is_ping);
        assert!(pinged, "no ping at once, but {came:?}");
    }
}

/// The chunk whose size line was `size`, or none at the end.
fn chunk_after(reader: &mut BufReader<TcpStream>, size: &str) -> Option<Vec<u8>> {
    let size = usize::from_str_radix(size.trim(), 16).ok()?;
    if size == 0 {
        return None;
    }
    let mut chunk = vec![0; size + 2];
    reader.read_exact(&mut chunk).ok()?;
    chunk.truncate(size);
    Some(chunk)
}
