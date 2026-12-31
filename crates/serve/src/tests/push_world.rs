//! What the tests of the pushes share (`push/`): what stands in for Google's push service, and a phone
//! that reads what comes from there.
//!
//! **No test reaches Google.** The client leads each name where [`Google`] says, which is to a server on
//! 127.0.0.1 or nowhere, and it can speak from this computer to itself alone (`push/client.rs`).

use std::collections::{BTreeMap, VecDeque};
use std::convert::Infallible;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use http_body_util::{BodyExt, Empty};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use reqwest::Certificate;
use reqwest::dns::{Name, Resolve, Resolving};
use ring::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::agreement::{ECDH_P256, EphemeralPrivateKey, UnparsedPublicKey, agree_ephemeral};
use ring::hkdf::{HKDF_SHA256, KeyType, Salt};
#[expect(
    deprecated,
    reason = "ring has no other way to a key pair that is used more than once"
)]
use ring::test::rand::FixedSliceRandom;
use rusqlite::params;
use swarmed_core::{
    CHATS, Core, KEY_BYTES, NewTaskOptions, Paths, PhoneHostKey, SessionOptions, hooks,
};
use swarmed_phone::{
    PhoneKey, PushAddress, PushKey, PushRegistration, PushSecret, Pushed, WaitingKind, Waits,
};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

use super::phone_world::{Running, World, ioreg, run, until, world};
use crate::push::PushService;

/// The one host a push may go to.
pub(super) const GOOGLE: &str = "fcm.googleapis.com";

/// A name that is another's.
pub(super) const ANOTHER: &str = "push.test";

/// A push as it came.
#[derive(Debug, Clone)]
pub(super) struct Came {
    /// The method and the path.
    pub(super) asked: String,
    /// By their names in small letters.
    pub(super) headers: BTreeMap<String, String>,
    pub(super) body: Vec<u8>,
    pub(super) at: Instant,
}

/// What it says to a push.
#[derive(Debug, Clone)]
pub(super) enum Says {
    Status(u16),
    /// The status, with this header.
    With(u16, &'static str, String),
    /// Nothing, and the connection ends.
    HangsUp,
    /// Nothing, for as long as anybody waits.
    Waits,
    /// `201`, after so long.
    Slowly(Duration),
}

/// What was asked of it, and what it says next.
#[derive(Default)]
struct Kept {
    names: Mutex<Vec<String>>,
    connections: AtomicUsize,
    came: Mutex<Vec<Came>>,
    /// What it says to those that come next. To all after them `201`.
    says: Mutex<VecDeque<Says>>,
}

/// What stands in for Google's push service.
pub(super) struct Google {
    pub(super) address: SocketAddr,
    pub(super) certificate: Certificate,
    kept: Arc<Kept>,
    _serving: Running,
}

/// Leads Google's name to what stands in for it, and every other nowhere.
pub(super) struct Names {
    kept: Arc<Kept>,
    google: SocketAddr,
}

impl Resolve for Names {
    fn resolve(&self, name: Name) -> Resolving {
        let name = name.as_str().to_owned();
        let google = (name == GOOGLE).then_some(self.google);
        self.kept.names.lock().expect("not poisoned").push(name);
        leads(google)
    }
}

/// Where a name leads, or that it leads nowhere.
pub(super) fn leads(to: Option<SocketAddr>) -> Resolving {
    Box::pin(async move {
        let to = to.ok_or("nobody has this name")?;
        let addresses: reqwest::dns::Addrs = Box::new(std::iter::once(to));
        Ok(addresses)
    })
}

/// A certificate for these names, which nobody trusts who was not told to. macOS takes none that is good
/// for more than 825 days. OpenSSL, the system's TLS on Linux, finds one that it trusts by its subject,
/// so no two have the same.
fn certificate(names: &[&str]) -> (Certificate, ServerConfig) {
    const DAY: Duration = Duration::from_hours(24);
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let names: Vec<String> = names.iter().map(ToString::to_string).collect();
    let mut asked = rcgen::CertificateParams::new(names).expect("are names");
    let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = rcgen::date_time_ymd(1970, 1, 1) + since_1970.expect("is later");
    (asked.not_before, asked.not_after) = (now - DAY, now + DAY * 30);
    asked.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    let nth = MADE.fetch_add(1, Ordering::Relaxed);
    let subject = &mut asked.distinguished_name;
    subject.push(rcgen::DnType::CommonName, format!("Stand-in {nth}"));
    let key = rcgen::KeyPair::generate().expect("makes a key");
    let made = asked.self_signed(&key).expect("signs itself");
    let trusted = Certificate::from_der(made.der()).expect("is one");
    let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(key.serialize_der()));
    let config = ServerConfig::builder_with_provider(iroh::tls::default_provider())
        .with_safe_default_protocol_versions()
        .expect("speaks TLS")
        .with_no_client_auth()
        .with_single_cert(vec![made.der().clone()], key);
    (trusted, config.expect("takes it"))
}

impl Came {
    pub(super) fn header(&self, name: &str) -> &str {
        &self.headers[&name.to_lowercase()]
    }
}

impl Google {
    pub(super) async fn new() -> Self {
        Self::by(certificate(&[GOOGLE, ANOTHER, "127.0.0.1"])).await
    }

    /// One that can prove no other name than this.
    pub(super) async fn called(name: &str) -> Self {
        Self::by(certificate(&[name])).await
    }

    async fn by((certificate, tls): (Certificate, ServerConfig)) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let listener = listener.expect("a port");
        let kept = Arc::<Kept>::default();
        Self {
            address: listener.local_addr().expect("an address"),
            certificate,
            kept: Arc::clone(&kept),
            _serving: run(serves(listener, TlsAcceptor::from(Arc::new(tls)), kept)),
        }
    }

    pub(super) fn names(&self) -> Names {
        Names {
            kept: Arc::clone(&self.kept),
            google: self.address,
        }
    }

    /// The client as Swarmed has it, with this in place of Google's push service.
    pub(super) fn service(&self) -> PushService {
        PushService::led_by(self.names(), Some(self.certificate.clone()))
    }

    /// Has it say this to those that come next, each to one of them.
    pub(super) fn says(&self, next: impl IntoIterator<Item = Says>) {
        self.kept.says.lock().expect("not poisoned").extend(next);
    }

    /// All that came.
    pub(super) fn came(&self) -> Vec<Came> {
        self.kept.came.lock().expect("not poisoned").clone()
    }

    /// The push that comes after the first `before`.
    pub(super) async fn next(&self, before: usize) -> Came {
        until("a push", || self.came().get(before).cloned()).await
    }

    /// The push for `phone` that comes after the first `before` of its own.
    pub(super) async fn next_for(&self, phone: &Receiver, before: usize) -> Came {
        let asked = format!("POST {}", phone.path());
        let its_own = || {
            let mut came = self.came().into_iter();
            came.by_ref().filter(|came| came.asked == asked).nth(before)
        };
        until("a push for this phone", its_own).await
    }

    /// The names that were looked up, and how many connections came.
    pub(super) fn asked(&self) -> (Vec<String>, usize) {
        let names = self.kept.names.lock().expect("not poisoned").clone();
        (names, self.kept.connections.load(Ordering::SeqCst))
    }

    /// Sees that nothing was looked up, and that nobody came.
    #[track_caller]
    pub(super) fn is_left_alone(&self, what: &str) {
        assert_eq!(self.asked(), (Vec::new(), 0), "{what}");
    }
}

async fn serves(listener: TcpListener, tls: TlsAcceptor, kept: Arc<Kept>) {
    let mut at_work = JoinSet::new();
    while let Ok((connection, _)) = listener.accept().await {
        kept.connections.fetch_add(1, Ordering::SeqCst);
        at_work.spawn(served(connection, tls.clone(), Arc::clone(&kept)));
    }
}

async fn served(connection: TcpStream, tls: TlsAcceptor, kept: Arc<Kept>) {
    let Ok(connection) = tls.accept(connection).await else {
        return;
    };
    let answers = service_fn(move |request| answered(request, Arc::clone(&kept)));
    let connection = TokioIo::new(connection);
    let serving = hyper::server::conn::http1::Builder::new().serve_connection(connection, answers);
    serving.await.ok();
}

/// Keeps `request`, and says what is next. An error ends the connection.
async fn answered(
    request: Request<Incoming>,
    kept: Arc<Kept>,
) -> Result<Response<Empty<Bytes>>, &'static str> {
    let (head, body) = request.into_parts();
    let headers = head.headers.iter().map(|(name, value)| {
        let value = value.to_str().expect("is text");
        (name.as_str().to_owned(), value.to_owned())
    });
    let came = Came {
        asked: format!("{} {}", head.method, head.uri),
        headers: headers.collect(),
        body: body
            .collect()
            .await
            .map_err(|_| "broken off")?
            .to_bytes()
            .into(),
        at: Instant::now(),
    };
    kept.came.lock().expect("not poisoned").push(came);
    let says = kept.says.lock().expect("not poisoned").pop_front();
    let answer = Response::builder();
    let answer = match says.unwrap_or(Says::Status(201)) {
        Says::Status(status) => answer.status(status),
        Says::With(status, name, value) => answer.status(status).header(name, value),
        Says::HangsUp => return Err("hangs up"),
        Says::Waits => std::future::pending::<Infallible>().await,
        Says::Slowly(after) => {
            tokio::time::sleep(after).await;
            answer.status(201)
        }
    };
    Ok(answer.body(Empty::new()).expect("is an answer"))
}

/// A phone as far as its pushes go: what it registers with, and its reading of one, by the standard
/// (RFC 8291) and with none of the core's own code.
#[derive(Debug, Clone, Copy)]
pub(super) struct Receiver {
    /// The private half of the key that its pushes are encrypted for.
    private: [u8; 32],
    secret: [u8; 16],
}

struct Length(usize);

impl KeyType for Length {
    fn len(&self) -> usize {
        self.0
    }
}

impl Receiver {
    /// One of a few, by its number.
    pub(super) const fn new(number: u8) -> Self {
        Self {
            private: [number; 32],
            secret: [number; 16],
        }
    }

    #[expect(
        deprecated,
        reason = "ring has no other way to a key pair that is used more than once"
    )]
    fn private(&self) -> EphemeralPrivateKey {
        let random = FixedSliceRandom {
            bytes: &self.private,
        };
        EphemeralPrivateKey::generate(&ECDH_P256, &random).expect("makes one")
    }

    fn public(&self) -> [u8; 65] {
        let public = self.private().compute_public_key().expect("has one");
        public.as_ref().try_into().expect("is a point")
    }

    /// Where it gets its pushes.
    pub(super) fn path(&self) -> String {
        format!("/wp/phone-{}:APA91b", self.private[0])
    }

    /// What it registers with at a host that signs with `signer`.
    pub(super) fn registration(&self, signer: PushKey) -> PushRegistration {
        self.registration_at(&format!("https://{GOOGLE}{}", self.path()), signer)
    }

    pub(super) fn registration_at(&self, address: &str, signer: PushKey) -> PushRegistration {
        PushRegistration {
            address: PushAddress::new(address),
            signer,
            key: PushKey::new(self.public()),
            secret: PushSecret::new(self.secret),
            off: [WaitingKind::Finished; 0].into(),
        }
    }

    /// What the body of a push holds, as this phone decrypts it.
    pub(super) fn opens(&self, body: &[u8]) -> Vec<u8> {
        let (head, record) = body.split_at(86);
        let (salt, theirs) = (&head[..16], &head[21..]);
        let shared = agree_ephemeral(
            self.private(),
            &UnparsedPublicKey::new(&ECDH_P256, theirs),
            |shared| Salt::new(HKDF_SHA256, &self.secret).extract(shared),
        );
        let info: [&[u8]; 3] = [b"WebPush: info\0", &self.public(), theirs];
        let mut material = [0; 32];
        let shared = shared.expect("they agree");
        let filled = shared
            .expand(&info, Length(32))
            .expect("is short")
            .fill(&mut material);
        filled.expect("is as long");
        let keys = Salt::new(HKDF_SHA256, salt).extract(&material);
        let key = keys.expand(&[b"Content-Encoding: aes128gcm\0"], &AES_128_GCM);
        let mut nonce = [0; 12];
        let filled = keys
            .expand(&[b"Content-Encoding: nonce\0"], Length(12))
            .expect("is short")
            .fill(&mut nonce);
        filled.expect("is as long");
        let mut content = record.to_vec();
        let content = LessSafeKey::new(UnboundKey::from(key.expect("is short"))).open_in_place(
            Nonce::assume_unique_for_key(nonce),
            Aad::empty(),
            &mut content,
        );
        let content = content.expect("is encrypted for this phone");
        content
            .strip_suffix(&[2])
            .expect("is the last record")
            .to_vec()
    }

    /// What a push says to this phone, whose address and encryption it has.
    #[track_caller]
    pub(super) fn reads(&self, came: &Came) -> Pushed {
        assert_eq!(came.asked, format!("POST {}", self.path()));
        assert_eq!(came.body.len(), 2151, "every push is as long as any other");
        Pushed::read(&self.opens(&came.body))
    }

    /// What a push says waits.
    #[track_caller]
    pub(super) fn waits(&self, came: &Came) -> Waits {
        match self.reads(came) {
            Pushed::Waits(waits) => waits,
            other => panic!("{other:?}"),
        }
    }
}

/// The titles of all that waits, with what kind each is.
pub(super) fn listed(waits: &Waits) -> Vec<(&str, WaitingKind)> {
    let named = waits.waits.iter().map(|one| (one.title.as_str(), one.kind));
    named.collect()
}

/// A host that has notices on, too, and nobody at its Mac.
pub(super) fn telling() -> World {
    let host = world();
    stands_in_for_the_mac(&host.paths);
    turn(&host.core, [true; 3]);
    host
}

/// Puts a program in place of macOS's `ioreg` that says what [`untouched_for`] has it say, and that only
/// if it is asked as the real one has to be. Put there by a child process, since one this process held
/// open would be "Text file busy" to a test starting it on Linux.
fn stands_in_for_the_mac(paths: &Paths) {
    let program = ioreg(paths);
    let source = program.with_extension("source");
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in\n\
         '-w0 -d1 -n Root') echo '\"IOConsoleLocked\" = No' ;;\n\
         '-w0 -rd1 -c IOHIDSystem') cat '{}' ;;\n\
         *) exit 64 ;;\nesac\n",
        untouched(paths).display()
    );
    std::fs::write(&source, script).expect("writes");
    let installed = Command::new("install")
        .args(["-m", "755"])
        .args([&source, &program])
        .status();
    assert!(installed.expect("installs").success());
    untouched_for(paths, 24 * 60 * 60);
}

/// Where the stand-in for the Mac has for how long nobody touched it.
fn untouched(paths: &Paths) -> PathBuf {
    paths.data_dir.join("untouched")
}

/// From now on nobody has touched the Mac for this many seconds, however long that is asked. It is not
/// locked. With less than 120 somebody uses it.
pub(super) fn untouched_for(paths: &Paths, seconds: u64) {
    let nanos = seconds * 1_000_000_000;
    let says = format!("\"HIDIdleTime\" = {nanos}\n");
    std::fs::write(untouched(paths), says).expect("writes");
}

/// The same, with a place for chats.
pub(super) async fn telling_with_chats() -> World {
    let host = telling();
    let chats = NewTaskOptions::default();
    let made = host
        .core
        .task_new(CHATS, TASK, chats, &hooks::discard)
        .await;
    made.expect("creates");
    host
}

/// The task that the chats here are in.
const TASK: &str = "ideas";

/// A chat called `title`, to which nothing was said.
pub(super) fn chat(core: &Core, title: &str) -> i64 {
    let options = SessionOptions {
        title: Some(title.to_owned()),
        ..SessionOptions::default()
    };
    let session = core.session_new(CHATS, TASK, &options);
    session.expect("creates").id
}

/// A chat called `title` that stands at `status`, with an answer that nobody has read if it is one that
/// brings any.
pub(super) fn waits(host: &World, title: &str, status: &str) -> i64 {
    let id = chat(&host.core, title);
    stands(host, id, status);
    id
}

/// Has chat `id` stand at `status` from now on, and says so to whoever listens.
pub(super) fn stands(host: &World, id: i64, status: &str) {
    let store = rusqlite::Connection::open(host.paths.db_file()).expect("opens");
    let sql = "UPDATE sessions SET status = ?2, unread = ?2 IN ('idle', 'errored'), \
               status_since = unixepoch(), status_changed_at = unixepoch() WHERE id = ?1";
    store.execute(sql, params![id, status]).expect("writes");
    let title = host.core.session(id).expect("reads").title;
    host.core.session_rename(id, &title).expect("says so");
}

/// Turns each of the three settings that notices on a phone need on or off.
pub(super) fn turn(core: &Core, [access, phone, push]: [bool; 3]) {
    let mut settings = core.settings().expect("reads");
    settings.remote_access = access;
    settings.remote_phone = phone;
    settings.remote_push = push;
    core.set_settings(&settings).expect("saves");
}

/// The host's key, by which phones know it.
pub(super) fn host_key(core: &Core) -> PhoneHostKey {
    core.phone_host_key_or_new().expect("has one")
}

/// Has the phone with this key say to the core itself that `receiver` gets its pushes.
pub(super) fn registers(core: &Core, key: &PhoneKey, receiver: &Receiver) {
    let (under, key) = (host_key(core), key.public());
    let to = receiver.registration(signer(core));
    core.phone_push_register(&under, &key, &to)
        .expect("registers");
}

/// The key that `core` signs its pushes with, as it tells any phone that asks.
pub(super) fn signer(core: &Core) -> PushKey {
    let standing = core.phone_push_standing(&host_key(core), &[0; KEY_BYTES]);
    standing.expect("tells").key.expect("notices are on")
}

mod tests {
    use super::*;

    /// The example of RFC 8291, appendix A.
    const CONTENT: &[u8] = b"When I grow up, I want to be a watermelon";
    const PRIVATE: &str = "q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94";
    const SECRET: &str = "BTBZMqHH6r4Tts7J_aSIgg";
    const BODY: &str = "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIg\
                        Dll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2K\
                        s3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN";

    fn bytes<const LENGTH: usize>(written: &str) -> [u8; LENGTH] {
        let bytes = swarmed_protocol::HiddenBytes::<LENGTH>::read(written);
        *bytes.expect("is base64url of that length").bytes()
    }

    #[test]
    fn the_receiver_here_reads_the_standards_own_example() {
        let receiver = Receiver {
            private: bytes(PRIVATE),
            secret: bytes(SECRET),
        };
        assert_eq!(receiver.opens(&bytes::<144>(BODY)), CONTENT);
    }
}
