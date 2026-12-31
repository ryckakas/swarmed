//! A gRPC client for one server only: the gRPC of a task's Android emulator, on this machine.
//!
//! The emulator serves its `EmulatorController` (`lib/emulator_controller.proto`) over gRPC,
//! which is HTTP/2 with a few rules on top. The Device pane makes four calls of it, of a handful
//! of messages (`proto.rs`): `getStatus`, `getScreenshot` only when the status does not say the
//! panel's size, `streamScreenshot` and `streamInputEvent`. That much is written here over `h2`
//! rather than taken from tonic and prost, which would bring a code generator run at build time,
//! `protoc`, and a stack of services for one server on `127.0.0.1`.
//!
//! What gRPC asks of a client, and is done here:
//!
//! - **HTTP/2 with prior knowledge**, without TLS: the emulator listens on `127.0.0.1` alone.
//! - **A request** is a `POST` to `/android.emulation.control.EmulatorController/<method>`,
//!   with `content-type: application/grpc`, `te: trailers`, and `authorization: Bearer
//!   <token>`: Swarmed starts an emulator for the pane, the one kind with a gRPC, with
//!   `-grpc-use-token`.
//! - **Each message** is one byte saying whether it is compressed (never, here), its length in
//!   four bytes, then the message.
//! - **The outcome** is `grpc-status`: in the trailers, or in the head of an answer that ends at
//!   once without a message (a refused token). Its `grpc-message` is never read: the emulator
//!   says in it the token it was sent (``The token `Bearer …` is invalid``), so what went wrong
//!   is told by the status's name alone. Nor is what `h2` says of a call or connection that
//!   failed, which may hold what the emulator said as it closed it: only Swarmed's few words
//!   for how it failed (closed, reset, refused, timed out).
//! - **A large flow-control window.** A picture in RGB888 is megabytes; at HTTP/2's default
//!   window of 64 KiB, each would wait a round trip every 64 KiB.
//!
//! What a client against servers it does not know needs is left out on purpose: compression,
//! deadlines sent to the server (`grpc-timeout`; a call here is given up by dropping it, which
//! cancels its stream), retries, and the reflection and health services. Every call is given
//! [`CALL_LIMIT`] to answer, a stream of answers to begin.
//!
//! **The token is the user's.** It is read from the emulator's own file each time a link is
//! made (`android/discovery.rs`) and held in memory only while the link is, to be sent with each
//! call: marked sensitive, so that HPACK never keeps it in a table, and never logged, in a
//! `Debug`, or written down.

use std::fmt;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use bytes::{Buf, BufMut, Bytes, BytesMut};
use h2::client::{self, ResponseFuture, SendRequest};
use h2::{RecvStream, SendStream};
use http::{HeaderMap, HeaderValue, Method, Request, StatusCode};
use tokio::net::TcpStream;

use super::Aborting;

/// Where the emulator's service is, before each method's name.
const SERVICE: &str = "/android.emulation.control.EmulatorController/";

/// How much of one call's answer may be on its way unread: a few pictures at the pane's size.
const STREAM_WINDOW: u32 = 16 << 20;

/// How much of every call's answers together may be on its way unread.
const CONNECTION_WINDOW: u32 = 32 << 20;

/// The largest frame the emulator may send, HTTP/2's own limit: a picture in few frames.
const MAX_FRAME: u32 = (1 << 24) - 1;

/// The largest message taken: a picture of a large panel, uncompressed, with room to spare.
const MAX_MESSAGE: usize = 64 << 20;

/// How long a call with one answer is given, and a call of many to answer at all.
pub(super) const CALL_LIMIT: Duration = Duration::from_secs(10);

/// A connection to the emulator's gRPC. The connection ends as this is dropped.
pub(super) struct Link {
    port: u16,
    send: SendRequest<Bytes>,
    bearer: HeaderValue,
    /// What drives the connection, which ends with it.
    _driver: Aborting,
}

impl fmt::Debug for Link {
    // Never the token.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Link")
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

/// Connects to the gRPC on `127.0.0.1:<port>` with `token`, within `limit`: an emulator that
/// runs and does not answer would otherwise hold whoever connects.
pub(super) async fn connect(port: u16, token: &str, limit: Duration) -> Result<Link, String> {
    tokio::time::timeout(limit, connected(port, token))
        .await
        .map_err(|_| late())?
}

async fn connected(port: u16, token: &str) -> Result<Link, String> {
    let mut bearer = HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|_| "its gRPC token is not one a header can carry".to_string())?;
    bearer.set_sensitive(true);
    let tcp = TcpStream::connect(("127.0.0.1", port))
        .await
        .map_err(|error| {
            let how = cut_off(error.kind());
            format!("its gRPC could not be reached: the connection {how}")
        })?;
    tcp.set_nodelay(true).ok();
    let (send, connection) = client::Builder::new()
        .initial_window_size(STREAM_WINDOW)
        .initial_connection_window_size(CONNECTION_WINDOW)
        .max_frame_size(MAX_FRAME)
        .handshake::<_, Bytes>(tcp)
        .await
        .map_err(|error| broken(&error))?;
    let driver = tokio::spawn(async move {
        // An error ends the connection, which every call on it then says.
        connection.await.ok();
    });
    Ok(Link {
        port,
        send,
        bearer,
        _driver: Aborting(driver),
    })
}

impl Link {
    /// Calls `method` with `message` and returns its one answer.
    pub(super) async fn unary(&self, method: &str, message: &[u8]) -> Result<Bytes, String> {
        tokio::time::timeout(CALL_LIMIT, self.answered(method, message))
            .await
            .map_err(|_| late())?
    }

    async fn answered(&self, method: &str, message: &[u8]) -> Result<Bytes, String> {
        let mut answers = self.streamed(method, message).await?;
        let answer = answers.next().await?;
        if answers.next().await?.is_some() {
            return Err("its gRPC answered more than once".to_string());
        }
        answer.ok_or_else(|| "its gRPC answered nothing".to_string())
    }

    /// Calls `method` with `message` and returns its answers as they come, once the server has
    /// answered the call within `limit`: an emulator that hangs would otherwise hold whoever
    /// calls, for good. Its answers then take as long as they take. Dropped, the call is
    /// cancelled.
    pub(super) async fn server_stream(
        &self,
        method: &str,
        message: &[u8],
        limit: Duration,
    ) -> Result<Incoming, String> {
        tokio::time::timeout(limit, self.streamed(method, message))
            .await
            .map_err(|_| late())?
    }

    async fn streamed(&self, method: &str, message: &[u8]) -> Result<Incoming, String> {
        let (answer, mut send) = self.open(method)?;
        send.send_data(framed(message), true)
            .map_err(|error| broken(&error))?;
        let (head, body) = answer.await.map_err(|error| broken(&error))?.into_parts();
        if head.status != StatusCode::OK {
            return Err(format!("its gRPC answered HTTP {}", head.status));
        }
        status(&head.headers)?;
        Ok(Incoming {
            body,
            buffer: BytesMut::new(),
        })
    }

    /// Calls `method`, to send it messages as they come. Without waiting: whatever is sent
    /// goes in the order sent.
    pub(super) fn client_stream(&self, method: &str) -> Result<Outgoing, String> {
        let (answer, send) = self.open(method)?;
        Ok(Outgoing { send, answer })
    }

    /// Opens a call of `method`. Only the handful of calls of one pane share the connection, so
    /// the server's limit on calls at once is never reached and nothing waits for room.
    fn open(&self, method: &str) -> Result<(ResponseFuture, SendStream<Bytes>), String> {
        let request = Request::builder()
            .method(Method::POST)
            .uri(format!("http://127.0.0.1:{}{SERVICE}{method}", self.port))
            .header("content-type", "application/grpc")
            .header("te", "trailers")
            .header("authorization", self.bearer.clone())
            .body(())
            .map_err(|_| "its gRPC call could not be written".to_string())?;
        self.send
            .clone()
            .send_request(request, false)
            .map_err(|error| broken(&error))
    }
}

/// The answers of a call, as they come.
pub(super) struct Incoming {
    body: RecvStream,
    /// What came of the next message so far.
    buffer: BytesMut,
}

impl Incoming {
    /// The next answer; `None` once the call ended well.
    pub(super) async fn next(&mut self) -> Result<Option<Bytes>, String> {
        let mut message = self.whole()?;
        while message.is_none() && self.more().await? {
            message = self.whole()?;
        }
        match message {
            Some(message) => Ok(Some(message)),
            None => self.ended().await,
        }
    }

    /// Takes in what came next of the answers; `false` once nothing more comes.
    async fn more(&mut self) -> Result<bool, String> {
        let Some(chunk) = self.body.data().await else {
            return Ok(false);
        };
        let chunk = chunk.map_err(|error| broken(&error))?;
        // Taken off the window at once: what is kept is bounded by the message's length.
        let flow = self.body.flow_control();
        flow.release_capacity(chunk.len())
            .map_err(|error| broken(&error))?;
        self.buffer.extend_from_slice(&chunk);
        Ok(true)
    }

    /// The next message, once all of it came.
    fn whole(&mut self) -> Result<Option<Bytes>, String> {
        let Some(head) = self.buffer.get(..5) else {
            return Ok(None);
        };
        if head[0] != 0 {
            return Err("its gRPC sent a compressed message, which was not asked for".to_string());
        }
        let length = u32::from_be_bytes([head[1], head[2], head[3], head[4]]);
        let length = usize::try_from(length).unwrap_or(usize::MAX);
        if length > MAX_MESSAGE {
            return Err(format!("its gRPC sent a message of {length} bytes"));
        }
        let wanted = 5 + length;
        if self.buffer.len() < wanted {
            // A picture is gathered into one allocation, not grown into.
            self.buffer.reserve(wanted - self.buffer.len());
            return Ok(None);
        }
        self.buffer.advance(5);
        Ok(Some(self.buffer.split_to(length).freeze()))
    }

    /// The call ended: whether it ended well, as its trailers say.
    async fn ended(&mut self) -> Result<Option<Bytes>, String> {
        if !self.buffer.is_empty() {
            return Err("its gRPC ended in the middle of a message".to_string());
        }
        let trailers = self.body.trailers().await.map_err(|error| broken(&error))?;
        status(&trailers.unwrap_or_default())?;
        Ok(None)
    }
}

/// A call that is sent messages as they come. Dropped, it ends, and what it still had to send
/// with it.
pub(super) struct Outgoing {
    send: SendStream<Bytes>,
    answer: ResponseFuture,
}

impl fmt::Debug for Outgoing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Outgoing").finish_non_exhaustive()
    }
}

impl Outgoing {
    /// Sends `message`, after those sent before. Says why not when the call ended: as the
    /// server said, if it did.
    pub(super) fn send(&mut self, message: &[u8]) -> Result<(), String> {
        match self.send.send_data(framed(message), false) {
            Ok(()) => Ok(()),
            Err(error) => Err(self.refusal().unwrap_or_else(|| broken(&error))),
        }
    }

    /// Why the server ended the call, if it answered already.
    fn refusal(&mut self) -> Option<String> {
        let mut looked = Context::from_waker(Waker::noop());
        match Pin::new(&mut self.answer).poll(&mut looked) {
            Poll::Ready(Ok(answer)) => status(answer.headers()).err(),
            Poll::Ready(Err(error)) => Some(broken(&error)),
            Poll::Pending => None,
        }
    }
}

impl Drop for Outgoing {
    fn drop(&mut self) {
        // Ends the call as the client does when it has no more to send; one that ended already
        // refuses, which is all the same.
        self.send.send_data(Bytes::new(), true).ok();
    }
}

/// A message with gRPC's prefix: not compressed, and its length.
fn framed(message: &[u8]) -> Bytes {
    let mut out = BytesMut::with_capacity(5 + message.len());
    out.put_u8(0);
    out.put_u32(u32::try_from(message.len()).unwrap_or(u32::MAX));
    out.put_slice(message);
    out.freeze()
}

/// Whether `headers`, a head or trailers, say the call ended well; why not, by the status's
/// name alone, if they do not: never with `grpc-message`, where the emulator repeats the token.
/// Headers without a `grpc-status` say nothing.
fn status(headers: &HeaderMap) -> Result<(), String> {
    let Some(code) = headers.get("grpc-status") else {
        return Ok(());
    };
    let code: u32 = code
        .to_str()
        .ok()
        .and_then(|code| code.parse().ok())
        .unwrap_or(2);
    if code == 0 {
        return Ok(());
    }
    let name = code_name(code);
    Err(match code {
        7 | 16 => format!("the emulator refused Swarmed's token ({name})"),
        _ => format!("its gRPC answered {name}"),
    })
}

/// gRPC's name for a status code.
fn code_name(code: u32) -> String {
    let name = match code {
        1 => "CANCELLED",
        3 => "INVALID_ARGUMENT",
        4 => "DEADLINE_EXCEEDED",
        5 => "NOT_FOUND",
        7 => "PERMISSION_DENIED",
        8 => "RESOURCE_EXHAUSTED",
        9 => "FAILED_PRECONDITION",
        12 => "UNIMPLEMENTED",
        13 => "INTERNAL",
        14 => "UNAVAILABLE",
        16 => "UNAUTHENTICATED",
        2 => "UNKNOWN",
        other => return format!("status {other}"),
    };
    name.to_string()
}

/// What went wrong with a call or its connection, in Swarmed's words alone: never h2's, which
/// carry what the emulator said as it closed the connection (a `GOAWAY`'s debug data).
fn broken(error: &h2::Error) -> String {
    if let Some(io) = error.get_io() {
        return format!("its gRPC connection {}", cut_off(io.kind()));
    }
    let said = if error.is_go_away() {
        "its gRPC connection was closed"
    } else if error.is_reset() {
        "its gRPC call was reset"
    } else {
        "its gRPC connection failed"
    };
    said.to_string()
}

/// What became of a connection, by its error's kind alone.
fn cut_off(kind: std::io::ErrorKind) -> &'static str {
    use std::io::ErrorKind;
    match kind {
        ErrorKind::ConnectionRefused => "was refused",
        ErrorKind::ConnectionReset => "was reset",
        ErrorKind::TimedOut => "timed out",
        ErrorKind::ConnectionAborted
        | ErrorKind::BrokenPipe
        | ErrorKind::NotConnected
        | ErrorKind::UnexpectedEof => "was closed",
        _ => "failed",
    }
}

fn late() -> String {
    "its gRPC did not answer in time".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use h2::server::SendResponse;
    use http::Response;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::sync::mpsc;

    const TOKEN: &str = "a-made-up-token"; // gitleaks:allow

    /// Another token, of letters no refusal's words have.
    const ANOTHER: &str = "Qz7xVw9KpJ"; // gitleaks:allow

    /// What the test server was asked: each call's method and the messages it was sent.
    type Heard = mpsc::UnboundedSender<(String, Vec<u8>)>;

    /// A server standing in for the emulator's gRPC: it refuses another token, saying it back
    /// as the emulator does, answers
    /// `getStatus` with one message, `streamScreenshot` with two cut across odd frames, and
    /// tells of every message `streamInputEvent` is sent.
    async fn serve(heard: Heard) -> u16 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("binds");
        let port = listener.local_addr().expect("has an address").port();
        tokio::spawn(calls(listener, heard));
        port
    }

    /// Answers every call of the first connection made to `listener`.
    async fn calls(listener: TcpListener, heard: Heard) {
        let (tcp, _) = listener.accept().await.expect("accepts");
        let mut connection = h2::server::handshake(tcp).await.expect("shakes hands");
        while let Some(call) = connection.accept().await {
            let (request, respond) = call.expect("a call");
            tokio::spawn(answer(request, respond, heard.clone()));
        }
    }

    /// Tells of each whole message at the front of `buffer`, and takes it out.
    fn whole_messages(buffer: &mut Vec<u8>, method: &str, heard: &Heard) {
        while let Some(end) = message_end(buffer) {
            heard
                .send((method.to_string(), buffer[5..end].to_vec()))
                .ok();
            buffer.drain(..end);
        }
    }

    /// Where the message at the front of `buffer` ends, if all of it is there.
    fn message_end(buffer: &[u8]) -> Option<usize> {
        let length = u32::from_be_bytes(buffer.get(1..5)?.try_into().ok()?);
        let end = 5 + usize::try_from(length).ok()?;
        (buffer.len() >= end).then_some(end)
    }

    /// The next `count` messages the server tells of.
    async fn told_of(
        told: &mut mpsc::UnboundedReceiver<(String, Vec<u8>)>,
        count: usize,
    ) -> Vec<(String, Vec<u8>)> {
        let mut got = Vec::new();
        while got.len() < count {
            got.push(told.recv().await.expect("heard"));
        }
        got
    }

    /// Whether `told` holds three characters in a row of `token`.
    fn holds_part(told: &str, token: &str) -> bool {
        (0..=token.len() - 3).any(|at| told.contains(&token[at..at + 3]))
    }

    async fn answer(request: Request<RecvStream>, mut respond: SendResponse<Bytes>, heard: Heard) {
        let method = request.uri().path().trim_start_matches(SERVICE).to_string();
        let bearer = request
            .headers()
            .get("authorization")
            .and_then(|bearer| bearer.to_str().ok())
            .unwrap_or_default()
            .to_string();
        if bearer != format!("Bearer {TOKEN}") {
            let said = format!("The token `{bearer}` is invalid").replace(' ', "%20");
            let refused = Response::builder()
                .header("grpc-status", "16")
                .header("grpc-message", said)
                .body(())
                .expect("a response");
            respond.send_response(refused, true).expect("refuses");
            return;
        }
        let mut body = request.into_body();
        let mut buffer = Vec::new();
        while let Some(chunk) = body.data().await {
            let chunk = chunk.expect("data");
            body.flow_control().release_capacity(chunk.len()).ok();
            buffer.extend_from_slice(&chunk);
            whole_messages(&mut buffer, &method, &heard);
        }
        if method == "hang" {
            // Never answered, as an emulator that hangs.
            std::future::pending::<()>().await;
        }
        let mut send = respond
            .send_response(Response::new(()), false)
            .expect("answers");
        let answers: Vec<&[u8]> = match method.as_str() {
            "getStatus" => vec![b"status"],
            "streamScreenshot" => vec![b"first", b"second picture"],
            _ => vec![],
        };
        let mut all = Vec::new();
        for answer in answers {
            all.extend_from_slice(&framed(answer));
        }
        // Cut across messages' boundaries, as frames may be.
        for piece in all.chunks(3) {
            send.send_data(Bytes::copy_from_slice(piece), false)
                .expect("sends");
        }
        let mut trailers = HeaderMap::new();
        trailers.insert("grpc-status", HeaderValue::from_static("0"));
        send.send_trailers(trailers).expect("ends");
    }

    #[tokio::test]
    async fn a_call_is_answered_and_a_stream_comes_whole_across_frames() {
        let (heard, mut told) = mpsc::unbounded_channel();
        let port = serve(heard).await;
        let link = connect(port, TOKEN, Duration::from_secs(5))
            .await
            .expect("connects");
        assert_eq!(
            link.unary("getStatus", b"").await.expect("answers"),
            &b"status"[..]
        );
        let mut pictures = link
            .server_stream("streamScreenshot", b"format", CALL_LIMIT)
            .await
            .expect("streams");
        assert_eq!(
            pictures.next().await.expect("one"),
            Some(Bytes::from_static(b"first"))
        );
        assert_eq!(
            pictures.next().await.expect("two"),
            Some(Bytes::from_static(b"second picture"))
        );
        assert_eq!(pictures.next().await.expect("ends well"), None);
        let mut input = link.client_stream("streamInputEvent").expect("opens");
        input.send(b"down").expect("sends");
        input.send(b"up").expect("sends");
        let got = told_of(&mut told, 4).await;
        // Kept until heard: dropped, a call is reset, and what it still had to send goes with it.
        drop(input);
        let said = |method: &str, message: &[u8]| (method.to_string(), message.to_vec());
        assert_eq!(
            got,
            [
                said("getStatus", b""),
                said("streamScreenshot", b"format"),
                said("streamInputEvent", b"down"),
                said("streamInputEvent", b"up"),
            ]
        );
    }

    #[tokio::test]
    async fn another_token_is_refused_with_why_and_never_shown() {
        let (heard, _told) = mpsc::unbounded_channel();
        let port = serve(heard).await;
        let link = connect(port, ANOTHER, Duration::from_secs(5))
            .await
            .expect("connects");
        let refused = link.unary("getStatus", b"").await.expect_err("refused");
        assert_eq!(
            refused,
            "the emulator refused Swarmed's token (UNAUTHENTICATED)"
        );
        // Not a part of it, though the emulator said it back.
        let streamed = link.server_stream("streamScreenshot", b"", CALL_LIMIT);
        let streamed = streamed.await.err();
        let streamed = streamed.expect("refused too");
        assert!(!holds_part(&refused, ANOTHER), "{refused}");
        assert!(!holds_part(&streamed, ANOTHER), "{streamed}");
        assert!(!holds_part(&format!("{link:?}"), ANOTHER));
    }

    #[tokio::test]
    async fn a_call_never_answered_is_given_up_within_its_limit() {
        let (heard, _told) = mpsc::unbounded_channel();
        let port = serve(heard).await;
        let link = connect(port, TOKEN, Duration::from_secs(5))
            .await
            .expect("connects");
        let hung = link.server_stream("hang", b"", Duration::from_millis(200));
        let hung = tokio::time::timeout(Duration::from_secs(5), hung).await;
        let hung = hung.expect("given up in time").err();
        assert_eq!(hung.as_deref(), Some("its gRPC did not answer in time"));
    }

    #[tokio::test]
    async fn nothing_listening_is_said() {
        // The port of this end of a connection: nothing listens on it, and nobody else is given it
        // while the connection is there. One that was listened on and let go of will not do: on
        // macOS a program that another test starts at that moment has the listener too, and with it
        // the port, until it ends. Nor will one that is only bound, where macOS answers nothing.
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("binds");
        let there = listener.local_addr().expect("has an address");
        let held = TcpStream::connect(there).await.expect("connects");
        let port = held.local_addr().expect("has an address").port();
        let failed = connect(port, TOKEN, Duration::from_secs(5))
            .await
            .expect_err("nothing there");
        assert_eq!(
            failed,
            "its gRPC could not be reached: the connection was refused"
        );
    }

    #[tokio::test]
    async fn what_the_emulator_says_as_it_closes_the_connection_is_never_told() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("binds");
        let port = listener.local_addr().expect("has an address").port();
        let said = format!("The token `Bearer {ANOTHER}` is invalid");
        tokio::spawn(going_away(listener, said.into_bytes()));
        let link = connect(port, TOKEN, Duration::from_secs(5))
            .await
            .expect("connects");
        let failed = link.unary("getStatus", b"").await.expect_err("closed");
        assert_eq!(failed, "its gRPC connection was closed");
        assert!(!holds_part(&failed, ANOTHER), "{failed}");
    }

    /// Takes one connection and, once its first call has come, closes it as the emulator may:
    /// a `GOAWAY` of a protocol error, no call taken, with `said` as its debug data.
    async fn going_away(listener: TcpListener, said: Vec<u8>) {
        let (mut tcp, _) = listener.accept().await.expect("accepts");
        let mut preface = [0u8; 24];
        tcp.read_exact(&mut preface).await.expect("the preface");
        while frame_kind(&mut tcp).await != HEADERS {}
        tcp.write_all(&go_away(&said)).await.expect("closes");
        let mut rest = Vec::new();
        tcp.read_to_end(&mut rest).await.ok();
    }

    /// The type of a frame that opens a call.
    const HEADERS: u8 = 1;

    /// Reads one frame, and says its type.
    async fn frame_kind(tcp: &mut TcpStream) -> u8 {
        let mut head = [0u8; 9];
        tcp.read_exact(&mut head).await.expect("a frame");
        let length = u32::from_be_bytes([0, head[0], head[1], head[2]]);
        let mut payload = vec![0u8; usize::try_from(length).expect("small")];
        tcp.read_exact(&mut payload).await.expect("its payload");
        head[3]
    }

    /// The server's empty settings, then a `GOAWAY` of a protocol error with `said`.
    fn go_away(said: &[u8]) -> Vec<u8> {
        let mut frames = vec![0, 0, 0, 4, 0, 0, 0, 0, 0];
        let length = u32::try_from(8 + said.len()).expect("small").to_be_bytes();
        frames.extend_from_slice(&length[1..]);
        frames.extend_from_slice(&[7, 0, 0, 0, 0, 0]);
        frames.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
        frames.extend_from_slice(said);
        frames
    }

    #[test]
    fn messages_are_prefixed_with_their_length() {
        assert_eq!(framed(b"ab").as_ref(), [0, 0, 0, 0, 2, b'a', b'b']);
    }

    #[test]
    fn a_status_says_why_in_words() {
        let mut headers = HeaderMap::new();
        assert_eq!(status(&headers), Ok(()));
        headers.insert("grpc-status", HeaderValue::from_static("0"));
        assert_eq!(status(&headers), Ok(()));
        headers.insert("grpc-status", HeaderValue::from_static("14"));
        headers.insert(
            "grpc-message",
            HeaderValue::from_static("the%20token%20sent"),
        );
        assert_eq!(
            status(&headers),
            Err("its gRPC answered UNAVAILABLE".to_string())
        );
        headers.insert("grpc-status", HeaderValue::from_static("7"));
        assert_eq!(
            status(&headers),
            Err("the emulator refused Swarmed's token (PERMISSION_DENIED)".to_string())
        );
    }
}
