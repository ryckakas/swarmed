//! A small host of raw iroh on 127.0.0.1, which says just enough for the phone to hear one of
//! everything. How a host really behaves is for the tests of `crates/phone` and `crates/serve`.

use std::any::Any;
use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::sync::Arc;

use iroh::endpoint::{Connection, Incoming, IncomingAddr, RecvStream, SendStream, VarInt, presets};
use iroh::test_utils::run_relay_server;
use iroh::tls::CaTlsConfig;
use iroh::{Endpoint, NetReportConfig, RelayMode, RelayUrl, SecretKey};
use swarmed_protocol::{
    ALPN, AnswerHead, CloseCode, Hello, HostWord, Numbers, PairingCode, PairingWord, RequestHead,
    Welcome, frame,
};

use tokio::task::JoinSet;

use super::soon;
use crate::{Code, Host};

/// A host on a relay of its own.
pub(super) struct SmallHost {
    endpoint: Endpoint,
    relay: RelayUrl,
    _server: Box<dyn Any>,
}

/// A phone that is connected, and the stream of the first messages.
pub(super) struct Met {
    connection: Connection,
    to_phone: SendStream,
    from_phone: RecvStream,
}

/// A request, and the stream it came on.
pub(super) struct Asked {
    pub(super) head: RequestHead,
    pub(super) body: Vec<u8>,
    to_phone: SendStream,
}

impl SmallHost {
    pub(super) async fn new() -> Self {
        let (map, relay, server) = run_relay_server().await.expect("a relay on loopback");
        let mut report = NetReportConfig::default();
        report.captive_portal_check = false;
        let builder = Endpoint::builder(presets::Minimal)
            .secret_key(SecretKey::generate())
            .alpns(vec![ALPN.to_vec()])
            .relay_mode(RelayMode::Custom(map))
            .ca_tls_config(CaTlsConfig::insecure_skip_verify())
            .net_report_config(report)
            .clear_ip_transports()
            .bind_addr((Ipv4Addr::LOCALHOST, 0))
            .expect("a loopback address");
        #[expect(clippy::disallowed_methods, reason = "a small host of these tests")]
        let bound = Box::pin(builder.bind()).await;
        let endpoint = bound.expect("a socket on loopback");
        soon(endpoint.online()).await;
        Self {
            endpoint,
            relay,
            _server: Box::new(server),
        }
    }

    fn id(&self) -> [u8; 32] {
        *self.endpoint.id().as_bytes()
    }

    /// Where the phone finds it.
    pub(super) fn found(&self) -> Arc<Host> {
        let relays = [self.relay.to_string()];
        Host::at(self.id().into(), &relays).expect("a host on loopback")
    }

    /// The code it shows.
    pub(super) fn code(&self) -> Arc<Code> {
        let code = PairingCode {
            host: self.id(),
            secret: [7; 32],
            relays: vec![self.relay.to_string()],
        };
        Code::read(&code.written()).expect("a code of a host on loopback")
    }

    /// Takes the phone's next connection and welcomes it.
    pub(super) async fn welcomes(&self) -> Connection {
        self.lets_in().await.connection
    }

    /// The same, with the stream on which it says more.
    pub(super) async fn lets_in(&self) -> Met {
        let welcome = Welcome {
            version: "0.4.40".into(),
            speaks: vec![1],
            ui: None,
        };
        self.says(&Hello::Welcome(welcome)).await
    }

    /// Takes a phone it does not know up to where both show the number.
    pub(super) async fn shows(&self, number: &str) -> Met {
        calls(&self.endpoint).await.refuse();
        let mut claims = self.says(&pair_with()).await;
        let claim = framed(&mut claims.from_phone, frame::CLAIM).await;
        claim.expect("a claim");
        claims.word(&PairingWord::CallAgain).await;
        let mut waits = self.says(&pair_with()).await;
        let number = PairingWord::Number {
            number: number.into(),
            host: "Studio".into(),
        };
        waits.word(&number).await;
        waits
    }

    /// The phone's next connection, once it was told this and has answered.
    async fn says(&self, hello: &Hello) -> Met {
        let connection = through(&self.endpoint).await;
        let (mut to_phone, mut from_phone) = connection.open_bi().await.expect("a stream");
        let hello = hello.framed().expect("a short hello");
        to_phone.write_all(&hello).await.expect("a phone");
        // A phone that only pairs, and is known already, may be gone by now.
        let _answer = framed(&mut from_phone, frame::FIRST_MESSAGE).await;
        Met {
            connection,
            to_phone,
            from_phone,
        }
    }
}

/// The connection of the next call that the phone goes through with.
///
/// After a call was refused, the rest of it now and then looks like another, which nobody goes
/// through with. So this takes calls side by side.
async fn through(endpoint: &Endpoint) -> Connection {
    let mut handshakes = JoinSet::new();
    loop {
        tokio::select! {
            incoming = calls(endpoint) => {
                handshakes.spawn(incoming.into_future());
            }
            Some(Ok(Ok(connection))) = handshakes.join_next() => return connection,
        }
    }
}

/// The next call that begins at the relay, as the first of a phone always does.
async fn calls(endpoint: &Endpoint) -> Incoming {
    loop {
        let incoming = endpoint.accept().await.expect("it is open");
        if matches!(incoming.remote_addr(), IncomingAddr::Relay { .. }) {
            return incoming;
        }
        incoming.ignore();
    }
}

fn pair_with() -> Hello {
    Hello::Pair(Numbers {
        version: "0.4.40".into(),
        speaks: vec![1],
    })
}

impl Met {
    pub(super) async fn word(&mut self, word: &PairingWord) {
        let word = word.framed().expect("a short word");
        self.to_phone.write_all(&word).await.expect("a phone");
    }

    /// Says that the host is found at `relay` from now on, and nowhere else.
    pub(super) async fn moves_to(&mut self, relay: &str) {
        let relays = vec![relay.into()];
        let word = HostWord::Relays { relays }.framed().expect("a short word");
        self.to_phone.write_all(&word).await.expect("a phone");
    }

    pub(super) fn revokes(&self) {
        revokes(&self.connection);
    }
}

/// The next request, whole.
pub(super) async fn asked(connection: &Connection) -> Asked {
    let (to_phone, mut from_phone) = connection.accept_bi().await.expect("a request");
    let head = framed(&mut from_phone, frame::REQUEST_HEAD).await;
    let head = RequestHead::read(&head.expect("a head")).expect("one that can be read");
    let mut body = vec![0; usize::try_from(head.length).expect("a short body")];
    from_phone.read_exact(&mut body).await.expect("the body");
    Asked {
        head,
        body,
        to_phone,
    }
}

impl Asked {
    /// Answers with `body`, which has no end if it is of no `length`.
    pub(super) async fn answers(&mut self, status: u16, length: Option<u64>, body: &str) {
        let head = AnswerHead {
            status,
            headers: BTreeMap::from([("Content-Type".into(), "application/json".into())]),
            coding: None,
            length,
        };
        let head = head.framed().expect("a short head");
        let answer = [head.as_slice(), body.as_bytes()].concat();
        self.to_phone.write_all(&answer).await.expect("a phone");
    }
}

/// The bytes behind their length, or none once the phone is gone.
async fn framed(from_phone: &mut RecvStream, most: usize) -> Option<Vec<u8>> {
    let mut prefix = [0; frame::PREFIX];
    from_phone.read_exact(&mut prefix).await.ok()?;
    let mut body = vec![0; frame::body_length(prefix, most).ok()?];
    from_phone.read_exact(&mut body).await.ok()?;
    Some(body)
}

pub(super) fn revokes(connection: &Connection) {
    let code = VarInt::from_u32(CloseCode::NotPaired.number());
    connection.close(code, b"");
}
