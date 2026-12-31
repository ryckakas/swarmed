//! What the tests of the way in for phones share (`phone/`): a host on throwaway data, relays,
//! and callers.
//!
//! **Nothing here leaves 127.0.0.1**, n0's servers above all: every endpoint is bound to loopback,
//! knows only relays there, and asks a nameserver there, which nobody runs. Never use iroh's `N0`
//! preset, nor its default relays.

use std::iter::StepBy;
use std::net::{Ipv4Addr, SocketAddr};
use std::ops::Range;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use iroh::dns::{DnsResolver, NameserverConfig};
use iroh::endpoint::{
    Builder, Closed, Connection, ConnectionError, PortmapperConfig, RecvStream, presets,
};
use iroh::test_utils::run_relay_server;
use iroh::tls::CaTlsConfig;
use iroh::{
    Endpoint, EndpointAddr, NetReportConfig, RelayConfig, RelayMap, RelayMode, RelayUrl, SecretKey,
};
use swarmed_core::agent::FakeBackend;
use swarmed_core::{Core, Paths, PhoneConnection, PhonePairingTimes};
use swarmed_phone::{Host, Link, Phone, PhoneKey, ReachError, Unreached};
use swarmed_protocol::{ALPN, Answer, CloseCode, Hello, SPOKEN, frame};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{oneshot, watch};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::timeout;

use super::{Files, paths_in};
use crate::desk::Desk;
use crate::phone::{Limits, Nameservers, RequestLimits, Ways};
use crate::push::PushService;
use crate::{Assets, FINGERPRINT};

/// Longer than anything here takes, so that a test that hangs fails.
pub(super) const PATIENCE: Duration = Duration::from_secs(20);

/// The fingerprint of the UI's files here.
pub(super) const UI: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

/// The UI's files with a fingerprint among them.
pub(super) struct Ui;

impl Assets for Ui {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        if path == FINGERPRINT {
            return Some((UI.as_bytes().to_vec(), "text/plain".to_owned()));
        }
        Files.get(path)
    }
}

/// A task that ends once this is dropped.
pub(super) struct Running(JoinHandle<()>);

impl Running {
    /// Whether it has ended by itself.
    pub(super) fn has_ended(&self) -> bool {
        self.0.is_finished()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub(super) fn run(task: impl Future<Output = ()> + Send + 'static) -> Running {
    Running(tokio::spawn(task))
}

/// A host on throwaway data, whose core keeps house.
pub(super) struct World {
    pub(super) core: Arc<Core>,
    pub(super) paths: Paths,
    _dir: TempDir,
}

/// A core on the data at `paths`, which never asks Tailscale, nor the Mac that a test runs on whether
/// somebody uses it. It does not keep house yet.
pub(super) fn core_on(paths: &Paths) -> Core {
    let mut core = Core::with_backend(paths.clone(), Arc::new(FakeBackend::default()))
        .expect("the core opens");
    core.set_remote_loopback_only();
    core.set_ioreg_program(ioreg(paths), PATIENCE);
    core
}

/// The program that a core on the data at `paths` asks whether somebody uses the Mac. Nobody does as long
/// as it is not there. The tests of the pushes put one there (`push_world.rs`).
pub(super) fn ioreg(paths: &Paths) -> PathBuf {
    paths.data_dir.join("ioreg")
}

/// A host with everything off and nobody paired, whose core does not keep house yet.
pub(super) fn world_beside_the_house() -> World {
    let dir = TempDir::new().expect("temp dir");
    let paths = paths_in(&dir.path().canonicalize().expect("temp dir resolves"));
    World {
        core: Arc::new(core_on(&paths)),
        paths,
        _dir: dir,
    }
}

/// A host that keeps house, with everything on. Nobody is paired yet.
pub(super) fn world() -> World {
    world_with(PhonePairingTimes::default())
}

/// The same, where the parts of a pairing last as long as `times` says.
pub(super) fn world_with(times: PhonePairingTimes) -> World {
    let mut world = world_beside_the_house();
    let core = Arc::get_mut(&mut world.core);
    core.expect("nobody else has it yet")
        .set_phone_pairing_times(times);
    world.core.arrive().expect("arrives");
    assert!(world.core.house_here());
    world.set(true, true);
    world
}

impl World {
    /// Turns remote access to `access`, and the phone app to `phone`.
    pub(super) fn set(&self, access: bool, phone: bool) {
        let mut settings = self.core.settings().expect("reads");
        settings.remote_access = access;
        settings.remote_phone = phone;
        self.core.set_settings(&settings).expect("saves");
    }

    /// Has the user name these addresses as the relays, or none.
    pub(super) fn name_relays(&self, addresses: &[&str]) {
        name_relays(&self.core, addresses);
    }

    /// Pairs the phone with this key, and gives the device's id.
    pub(super) fn pair(&self, key: &PhoneKey) -> i64 {
        let paired = self.core.phone_app_add("Phone", &key.public());
        paired.expect("pairs").id
    }

    /// The key of a phone that was paired here until the user revoked it.
    pub(super) fn revoked(&self) -> PhoneKey {
        let key = PhoneKey::generate();
        self.core.pairing_revoke(self.pair(&key)).expect("revokes");
        key
    }

    /// Whether device `id` was ever seen.
    pub(super) fn seen(&self, id: i64) -> bool {
        let devices = self.core.paired_devices().expect("lists");
        let device = devices.iter().find(|device| device.id == id);
        device.expect("is on the list").last_seen_at.is_some()
    }

    /// Makes the phones' table unreadable, as a damaged store is, or readable again.
    pub(super) fn store_readable(&self, readable: bool) {
        self.table_readable("phone_apps", readable);
    }

    /// Does the same to the pairings' table.
    pub(super) fn pairings_readable(&self, readable: bool) {
        self.table_readable("phone_pairings", readable);
    }

    fn table_readable(&self, table: &str, readable: bool) {
        let store = rusqlite::Connection::open(self.paths.db_file()).expect("opens");
        let gone = format!("{table}_gone");
        let (from, to) = if readable {
            (gone.as_str(), table)
        } else {
            (table, gone.as_str())
        };
        store
            .execute_batch(&format!("ALTER TABLE {from} RENAME TO {to}"))
            .expect("renames");
    }

    /// Makes the settings no text, or puts them back as they were.
    pub(super) fn settings_readable(&self, readable: bool) {
        let settings = self.paths.settings();
        let kept = settings.with_extension("kept");
        if readable {
            std::fs::rename(kept, settings).expect("puts them back");
        } else {
            std::fs::copy(&settings, kept).expect("keeps them");
            std::fs::write(settings, [0xff, 0xfe]).expect("writes");
        }
    }

    /// The host's ID, by which callers find it.
    pub(super) fn id(&self) -> iroh::EndpointId {
        id_of(&self.core)
    }

    /// The host as a pairing code would name it, on `relays`.
    pub(super) fn host(&self, relays: &[&RelayUrl]) -> Host {
        host_of(&self.core, relays)
    }

    /// Runs the loop for phones, the one `follow_remote` runs.
    pub(super) fn follow(&self, ways: Ways) -> Running {
        run(crate::phone::follow(self.desk(Ui), ways))
    }

    /// What both ways in share, with `assets` for the UI's files.
    pub(super) fn desk(&self, assets: impl Assets + 'static) -> Arc<Desk> {
        Arc::new(Desk::new(Arc::downgrade(&self.core), Arc::new(assets)))
    }

    /// Runs the loop for phones over `desk`, and waits until the host is connected to its relay.
    pub(super) async fn up_with(&self, desk: &Arc<Desk>, ways: Ways) -> Running {
        let running = run(crate::phone::follow(Arc::clone(desk), ways));
        self.connected().await;
        running
    }

    /// Waits until how the way in stands is as `wanted` says, and gives it.
    pub(super) async fn stands(
        &self,
        wanted: impl Fn(&PhoneConnection) -> bool,
    ) -> PhoneConnection {
        until("the way in to stand as it should", || {
            Some(self.core.phone_connection()).filter(&wanted)
        })
        .await
    }

    /// Waits until the host is connected to its relay.
    pub(super) async fn connected(&self) {
        self.stands(|now| matches!(now, PhoneConnection::Relay { .. }))
            .await;
    }

    /// Runs the loop for phones, and waits until the host is connected to its relay.
    pub(super) async fn up(&self, ways: Ways) -> Running {
        let running = self.follow(ways);
        self.connected().await;
        running
    }
}

/// Has the user name these addresses as the relays, or none, by this core.
pub(super) fn name_relays(core: &Core, addresses: &[&str]) {
    let mut settings = core.settings().expect("reads");
    settings.remote_relays = addresses.iter().map(ToString::to_string).collect();
    core.set_settings(&settings).expect("saves");
}

fn id_of(core: &Core) -> iroh::EndpointId {
    let key = core.phone_host_key().expect("reads").expect("a key");
    SecretKey::from_bytes(key.bytes()).public()
}

/// The host whose core this is, as a pairing code would name it, on `relays`.
pub(super) fn host_of(core: &Core, relays: &[&RelayUrl]) -> Host {
    let relays: Vec<String> = relays.iter().map(ToString::to_string).collect();
    Host::new(id_of(core).as_bytes(), &relays).expect("a host on loopback")
}

/// Waits until `seen` gives something.
pub(super) async fn until<T>(what: &str, seen: impl Fn() -> Option<T>) -> T {
    let enough = Instant::now() + PATIENCE;
    loop {
        if let Some(found) = seen() {
            return found;
        }
        assert!(Instant::now() < enough, "waited too long for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// What a caller is told that is turned away before it connects: a stranger, or anybody while there
/// is no place for it.
pub(super) const REFUSED: ReachError = ReachError::NotReached(Unreached::Refused);

/// Reaches `host` with `phone`, a few times over if need be: for a host that is only about to
/// take it.
pub(super) async fn reached_soon(phone: &Phone, host: &Host) -> Link {
    let mut reached = phone.reach(host).await;
    for _ in 0..20 {
        let Err(_) = reached else { break };
        tokio::time::sleep(Duration::from_millis(50)).await;
        reached = phone.reach(host).await;
    }
    reached.expect("gets in")
}

/// Waits until a call of `phone` ends with `wanted`.
pub(super) async fn until_told(phone: &Phone, host: &Host, wanted: &ReachError) {
    let enough = Instant::now() + PATIENCE;
    while phone.reach(host).await.err().as_ref() != Some(wanted) {
        assert!(Instant::now() < enough, "never told {wanted}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A relay on 127.0.0.1, iroh's own, which runs as long as this is held.
pub(super) struct Relay {
    pub(super) map: RelayMap,
    pub(super) url: RelayUrl,
    /// Dropped, it tells the relay to stop.
    running: oneshot::Sender<()>,
    stopped: JoinHandle<()>,
}

impl Relay {
    /// Stops it, and waits until everyone it served has lost it.
    pub(super) async fn stop(self) {
        drop(self.running);
        self.stopped.await.expect("stops");
    }
}

pub(super) async fn relay() -> Relay {
    let (map, url, server) = run_relay_server().await.expect("a relay on loopback");
    let (running, stop) = oneshot::channel::<()>();
    let service = server.relay_service().expect("it serves").clone();
    // Dropping iroh's server alone would leave those that are connected to it connected. Its
    // `shutdown` leaves them too now and then (iroh-relay 1.7.0): once the part for address discovery
    // has ended, it cuts off the task that ends them, begun or not. So they are ended here as well.
    let stopped = tokio::spawn(async move {
        stop.await.ok();
        server.shutdown().await.ok();
        service.shutdown().await;
    });
    Relay {
        map,
        url,
        running,
        stopped,
    }
}

/// How the host's endpoint opens here: on loopback, with `relays`.
pub(super) fn ways(relays: &RelayMap) -> Ways {
    Ways {
        relays: Some(relays.clone()),
        known: None,
        trusted: Some(CaTlsConfig::insecure_skip_verify()),
        bind: Some((Ipv4Addr::LOCALHOST, 0).into()),
        nameservers: Some(Nameservers {
            system: vec![nobody()],
            public: Vec::new(),
        }),
        proxy: None,
        limits: Limits::default(),
        requests: RequestLimits::default(),
        pushes: PushService::default(),
    }
}

/// The same, where the user may name any relay of `others` too.
pub(super) fn beside(relays: &RelayMap, others: &[&RelayMap]) -> Ways {
    let known = others.iter().flat_map(|map| map.relays::<Vec<_>>());
    Ways {
        known: Some(known.collect()),
        ..ways(relays)
    }
}

/// Limits under which the host goes over to other relays without long waits.
pub(super) fn hurried() -> Limits {
    Limits {
        relays_overlap: Duration::from_millis(500),
        proving: Duration::from_secs(2),
        pause: Duration::from_millis(200),
        longest_pause: Duration::from_millis(400),
        ..Limits::default()
    }
}

/// The same, with these limits on what a phone may ask for.
pub(super) fn asking(relays: &RelayMap, requests: RequestLimits) -> Ways {
    Ways {
        requests,
        ..ways(relays)
    }
}

/// The same, with these limits.
pub(super) fn limited(relays: &RelayMap, limits: Limits) -> Ways {
    Ways {
        limits,
        ..ways(relays)
    }
}

/// A nameserver nobody runs, so that a name asked for by mistake is never asked for elsewhere.
fn nobody() -> NameserverConfig {
    NameserverConfig::udp(Ipv4Addr::LOCALHOST.into()).with_port(9)
}

/// A phone with this key, as the app is.
pub(super) fn phone(key: &PhoneKey) -> Phone {
    Phone::new(key.clone(), "0.1.0 (tests)")
}

/// An iroh endpoint of the tests' own, on loopback, with `relays` or none: for a caller that does
/// what the app never does, and to see what iroh does by default.
pub(super) fn raw(key: SecretKey, relays: Option<&RelayMap>) -> Builder {
    let mut report = NetReportConfig::default();
    report.captive_portal_check = false;
    let relays = relays.map_or(RelayMode::Disabled, |map| RelayMode::Custom(map.clone()));
    let names = DnsResolver::builder().add_nameserver_config(nobody());
    Endpoint::builder(presets::Minimal)
        .secret_key(key)
        .relay_mode(relays)
        .ca_tls_config(CaTlsConfig::insecure_skip_verify())
        .dns_resolver(names.disable_fallback().build())
        .portmapper_config(PortmapperConfig::Disabled)
        .net_report_config(report)
        .clear_ip_transports()
        .bind_addr((Ipv4Addr::LOCALHOST, 0))
        .expect("a loopback address")
}

pub(super) async fn opened(builder: Builder) -> Endpoint {
    #[expect(clippy::disallowed_methods, reason = "a caller of the tests' own")]
    let opened = builder.bind().await;
    opened.expect("a socket on loopback")
}

/// A caller that has no way but through `relay`, and there behind `valve`, connected to it.
pub(super) async fn behind(valve: &Valve, relay: &Relay, key: SecretKey) -> Endpoint {
    let caller = raw(key, Some(&relay.map)).clear_ip_transports();
    let caller = opened(caller.proxy_url((*valve.url).clone())).await;
    let online = timeout(PATIENCE, caller.online()).await;
    online.expect("the valve lets it through to the relay");
    caller
}

/// Has `caller`, whose key is a paired phone's, call the host and answer its welcome, as the app
/// does: for what the app does not show of its connection.
pub(super) async fn welcomed(caller: &Endpoint, host: EndpointAddr) -> Connection {
    welcomed_with_words(caller, host).await.0
}

/// The same, with the stream on which the host says more.
pub(super) async fn welcomed_with_words(
    caller: &Endpoint,
    host: EndpointAddr,
) -> (Connection, RecvStream) {
    let through = async {
        let connection = caller.connect(host, ALPN).await.expect("connects");
        let (mut to_host, mut from_host) = connection.accept_bi().await.expect("a first word");
        let hello = framed_body(&mut from_host, frame::FIRST_MESSAGE).await;
        assert!(matches!(Hello::read(&hello), Hello::Welcome(_)));
        let answer = Answer::to(SPOKEN, "0.1.0 (tests)").framed();
        to_host
            .write_all(&answer.expect("fits"))
            .await
            .expect("says");
        to_host.finish().expect("says all");
        (connection, from_host)
    };
    let through = timeout(PATIENCE, through).await;
    through.expect("in time")
}

/// The body of what the host writes next.
pub(super) async fn framed_body(from_host: &mut RecvStream, limit: usize) -> Vec<u8> {
    let mut prefix = [0; frame::PREFIX];
    from_host.read_exact(&mut prefix).await.expect("reads");
    let length = frame::body_length(prefix, limit);
    let mut body = vec![0; length.expect("within the limit")];
    from_host.read_exact(&mut body).await.expect("reads");
    body
}

/// How a connection ends, heard by listening from its start on.
///
/// Who asks the connection later is told what came last, and that need not be the host's code: an
/// endpoint soon forgets a connection it closed, and answers what still comes for it with a reset.
pub(super) type Ending = Pin<Box<dyn Future<Output = Option<Closed>> + Send>>;

/// Begins to listen for how `connection` ends: to be called as soon as it is there.
pub(super) fn ending_of(connection: &Connection) -> Ending {
    Box::pin(connection.weak_handle().closed())
}

/// The code the host closed a connection with, by how that ended.
pub(super) async fn closed_with(ending: impl Future<Output = Option<Closed>>) -> CloseCode {
    let closed = timeout(PATIENCE, ending).await.expect("an end");
    match closed.expect("it was open").reason {
        ConnectionError::ApplicationClosed(close) => {
            CloseCode::from_number(close.error_code.into_inner()).expect("a known code")
        }
        other => panic!("not closed by the host: {other:?}"),
    }
}

/// Limits under which only what happens on this host cuts a phone off, and never a check.
pub(super) fn no_checks() -> Limits {
    Limits {
        check_every: Duration::from_secs(3600),
        ..Limits::default()
    }
}

/// A socket on loopback that counts what comes to it: for a caller to name as an address of its own.
pub(super) struct Heard {
    pub(super) at: SocketAddr,
    count: Arc<AtomicUsize>,
    _listening: Running,
}

impl Heard {
    pub(super) async fn new() -> Self {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let socket = socket.expect("a port");
        let count = Arc::default();
        Self {
            at: socket.local_addr().expect("an address"),
            count: Arc::clone(&count),
            _listening: run(packets_counted(socket, count)),
        }
    }

    /// How many packets came.
    pub(super) fn packets(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }
}

/// The host with this ID, through `relay`.
pub(super) fn through(relay: &Relay, id: iroh::EndpointId) -> EndpointAddr {
    EndpointAddr::new(id).with_relay_url(relay.url.clone())
}

/// The ports the tests hand out themselves: below those a system hands out, so that no other test is
/// given one of them meanwhile.
const PORTS: Range<u16> = 20_000..32_000;

/// How many of them one run of the tests has to itself.
const BLOCK: u16 = 500;

/// How long a port may stay taken after it was let go of: longer than a short program runs.
///
/// On macOS a socket is kept from other programs only a moment after it was made. One that another
/// thread starts in between has the socket too, and with it the port, until it ends.
const LET_GO: Duration = Duration::from_millis(100);

/// The ports of this run of the tests. Runs side by side on one computer each have their own.
struct Block {
    /// The first of them, held until the run ends: by it other runs see whose they are.
    _held: std::net::TcpListener,
    /// Those not given to a test yet, of each two in a row the first.
    left: StepBy<Range<u16>>,
}

impl Block {
    /// The first block that no other run has, looked for from one that is seldom another's.
    fn new() -> Self {
        let blocks = PORTS.step_by(BLOCK.into());
        let from = usize::try_from(std::process::id()).expect("a number") % blocks.len();
        let mut in_turn = blocks.clone().skip(from).chain(blocks.take(from));
        let ours = in_turn.find_map(|start| {
            let held = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, start)).ok()?;
            Some(Self {
                _held: held,
                left: (start + 2..start + BLOCK).step_by(2),
            })
        });
        ours.expect("a block no other run has")
    }
}

/// A port nobody has now, over UDP and over TCP, and the next one over TCP too: the server for
/// browsers takes two in a row. No other test is given it, in this run or in another.
///
/// It can still be taken for a moment ([`LET_GO`]) when it is used. The two ways in try again by
/// themselves; a test that takes a port itself asks for a [`held_port`].
pub(super) fn free_port() -> u16 {
    static OURS: LazyLock<std::sync::Mutex<Block>> =
        LazyLock::new(|| std::sync::Mutex::new(Block::new()));
    let over_tcp = |port: u16| std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok();
    loop {
        let next = OURS.lock().expect("not poisoned").left.next();
        let port = next.expect("a port is left of this run's");
        if port_is_free(port) && over_tcp(port) && over_tcp(port + 1) {
            return port;
        }
    }
}

/// A [`free_port`] that is taken over TCP until this is dropped: another one where it was gone
/// before it could be taken.
pub(super) fn held_port() -> std::net::TcpListener {
    loop {
        if let Ok(held) = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, free_port())) {
            return held;
        }
    }
}

/// Whether nobody has `port` over UDP. One that is taken is looked at once more after [`LET_GO`]: an
/// earlier look may be all that still holds it.
pub(super) fn port_is_free(port: u16) -> bool {
    let free = || std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).is_ok();
    free() || {
        std::thread::sleep(LET_GO);
        free()
    }
}

/// What stands where a relay would and only counts who comes: connections over TCP and packets
/// over UDP. It answers nobody.
pub(super) struct StandIn {
    pub(super) map: RelayMap,
    tcp: Arc<AtomicUsize>,
    open: Arc<AtomicUsize>,
    udp: Arc<AtomicUsize>,
    _counting: [Running; 2],
}

impl StandIn {
    pub(super) async fn new() -> Self {
        let relay = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let relay = relay.expect("a port");
        let discovery = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let discovery = discovery.expect("a port");
        let map = map_of(
            &relay.local_addr().expect("an address"),
            discovery.local_addr().expect("an address").port(),
        );
        let (tcp, open, udp) = (Arc::default(), Arc::default(), Arc::default());
        let counting = [
            run(connections_counted(
                relay,
                Arc::clone(&tcp),
                Arc::clone(&open),
            )),
            run(packets_counted(discovery, Arc::clone(&udp))),
        ];
        Self {
            map,
            tcp,
            open,
            udp,
            _counting: counting,
        }
    }

    /// The address it stands at.
    pub(super) fn url(&self) -> RelayUrl {
        self.map.urls::<Vec<_>>().remove(0)
    }

    /// How many of the connections are still there.
    pub(super) fn open(&self) -> usize {
        self.open.load(Ordering::SeqCst)
    }

    /// How many connections and how many packets came.
    pub(super) fn seen(&self) -> (usize, usize) {
        (
            self.tcp.load(Ordering::SeqCst),
            self.udp.load(Ordering::SeqCst),
        )
    }
}

/// A relay at `address`, with address discovery at UDP port `discovery`.
fn map_of(address: &SocketAddr, discovery: u16) -> RelayMap {
    let url: RelayUrl = format!("https://{address}").parse().expect("an address");
    let mut config = RelayConfig::from(url);
    if let Some(quic) = config.quic.as_mut() {
        quic.port = discovery;
    }
    config.into()
}

async fn connections_counted(relay: TcpListener, count: Arc<AtomicUsize>, open: Arc<AtomicUsize>) {
    // Held, since a caller that is hung up on may give up on the relay.
    let mut held = JoinSet::new();
    while let Ok((mut connection, _)) = relay.accept().await {
        count.fetch_add(1, Ordering::SeqCst);
        open.fetch_add(1, Ordering::SeqCst);
        let open = Arc::clone(&open);
        held.spawn(async move {
            tokio::io::copy(&mut connection, &mut tokio::io::sink())
                .await
                .ok();
            open.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

async fn packets_counted(discovery: UdpSocket, count: Arc<AtomicUsize>) {
    let mut packet = [0; 2048];
    while discovery.recv_from(&mut packet).await.is_ok() {
        count.fetch_add(1, Ordering::SeqCst);
    }
}

/// A way to a relay for a caller of the tests' own ([`raw`]) that can be shut: a proxy on loopback.
/// While it is shut, what the caller says still gets through, and nothing comes back to it.
pub(super) struct Valve {
    pub(super) url: RelayUrl,
    open: watch::Sender<bool>,
    passes: Arc<AtomicUsize>,
    _passing: Running,
}

impl Valve {
    pub(super) async fn new() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let listener = listener.expect("a port");
        let address = listener.local_addr().expect("an address");
        let (open, opened) = watch::channel(true);
        let passes = Arc::default();
        Self {
            url: format!("http://{address}").parse().expect("an address"),
            open,
            passes: Arc::clone(&passes),
            _passing: run(all_passed(listener, opened, passes)),
        }
    }

    /// How many connections go through it now.
    pub(super) fn passes(&self) -> usize {
        self.passes.load(Ordering::SeqCst)
    }

    pub(super) fn turn(&self, open: bool) {
        self.open.send_replace(open);
    }
}

async fn all_passed(listener: TcpListener, open: watch::Receiver<bool>, passes: Arc<AtomicUsize>) {
    let mut passing = JoinSet::new();
    while let Ok((caller, _)) = listener.accept().await {
        let (open, passes) = (open.clone(), Arc::clone(&passes));
        passing.spawn(async move {
            passes.fetch_add(1, Ordering::SeqCst);
            passed(caller, open).await;
            passes.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

/// Takes `caller` where its `CONNECT` asks to go, for as long as either end stays.
async fn passed(mut caller: TcpStream, open: watch::Receiver<bool>) -> Option<()> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(caller.read_u8().await.ok()?);
    }
    let head = String::from_utf8(head).ok()?;
    let to = head.strip_prefix("CONNECT ")?.split(' ').next()?;
    let to: SocketAddr = to.parse().ok()?;
    assert!(to.ip().is_loopback(), "nothing here leaves the machine");
    let relay = TcpStream::connect(to).await.ok()?;
    caller.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.ok()?;
    let (mut from_caller, to_caller) = caller.into_split();
    let (from_relay, mut to_relay) = relay.into_split();
    tokio::select! {
        _ = tokio::io::copy(&mut from_caller, &mut to_relay) => {}
        _ = held_back(from_relay, to_caller, open) => {}
    }
    Some(())
}

/// Passes on what comes, while `open` says so.
async fn held_back(
    mut from: OwnedReadHalf,
    mut to: OwnedWriteHalf,
    mut open: watch::Receiver<bool>,
) -> Option<()> {
    let mut part = vec![0; 16 * 1024];
    loop {
        let length = from.read(&mut part).await.ok()?;
        open.wait_for(|open| *open).await.ok()?;
        to.write_all(part.get(..length).filter(|part| !part.is_empty())?)
            .await
            .ok()?;
    }
}

/// An HTTP server on loopback that keeps the first line of each request. It answers with `status`,
/// and to a relay's probe that it is well, or it would never be taken for the nearest.
pub(super) struct Http {
    pub(super) url: RelayUrl,
    asked: Arc<std::sync::Mutex<Vec<String>>>,
    _answering: Running,
}

impl Http {
    pub(super) async fn answering(status: &'static str) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let listener = listener.expect("a port");
        let address = listener.local_addr().expect("an address");
        let asked = Arc::default();
        Self {
            url: format!("http://{address}").parse().expect("an address"),
            asked: Arc::clone(&asked),
            _answering: run(answered(listener, status, asked)),
        }
    }

    pub(super) fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("not poisoned").clone()
    }
}

async fn answered(
    listener: TcpListener,
    status: &'static str,
    asked: Arc<std::sync::Mutex<Vec<String>>>,
) {
    while let Ok((mut connection, _)) = listener.accept().await {
        let mut request = [0; 4096];
        let read = timeout(PATIENCE, connection.read(&mut request)).await;
        let read = read.ok().and_then(Result::ok).unwrap_or_default();
        let request = String::from_utf8_lossy(&request[..read]).into_owned();
        let line = request.lines().next().unwrap_or_default().to_owned();
        let status = if line.contains("/ping") {
            "200 OK"
        } else {
            status
        };
        asked.lock().expect("not poisoned").push(line);
        let answer = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        connection.write_all(answer.as_bytes()).await.ok();
    }
}
