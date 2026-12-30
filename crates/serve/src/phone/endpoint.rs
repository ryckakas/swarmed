//! The host's iroh endpoint, opened in this one place: `clippy.toml` refuses it anywhere else.
//!
//! It starts from iroh's `Minimal` preset, which has no relays and no address lookup of its own,
//! and never from `N0`, which publishes where an endpoint is to n0's DNS. What leaves the machine
//! by itself is then only this: a connection to the relays it is given (HTTPS, and address
//! discovery on UDP port 7842), and the look-up of their names. A connection begins at a relay:
//! what the port tells whoever finds it is in `serving.rs`. On top of that it leaves out what iroh
//! does by default:
//!
//! - **Port mapping,** which asks the router to open a port. It is not in the build either.
//! - **The captive portal check,** a plain HTTP request to a relay. The probes over HTTPS stay:
//!   on a network without UDP they alone find the nearest relay.
//! - **Public DNS servers,** which iroh asks once the system's give no answer.
//! - **A proxy from the environment,** which would see which relay is used, and iroh's options to
//!   write a connection's secrets or its packets to a file (`keylog`, `qlog`).
//!
//! What iroh logs, the host's ID and addresses among it, is compiled out.
//!
//! **A second endpoint is opened here too,** for a moment, while other relays have to be proven
//! (`moving.rs`, [`open_to_prove`]). It is opened as the host's own is and leaves out the same. It has
//! a key made for it alone, since a relay passes what comes for a key to the endpoint that came with
//! it last: with the host's it would cut the host off. It sends nothing over IP, so it can only be
//! connected to a relay, and it takes no call.
//!
//! A caller has proven nothing until its handshake is through, so a connection starts with what
//! anybody may have: no stream and no datagram of its own, and a window that holds the answer to a
//! welcome twice. Only a phone that is in gets more (`requests/`). How much may be on its way to
//! the other side, and on one stream, is the same for all, since iroh takes that here and nowhere
//! later.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use iroh::dns::{DnsResolver, NameserverConfig};
use iroh::endpoint::{BindError, Builder, PortmapperConfig, QuicTransportConfig, VarInt, presets};
use iroh::tls::CaTlsConfig;
use iroh::{Endpoint, NetReportConfig, RelayConfig, RelayMap, RelayMode, RelayUrl, SecretKey};
use swarmed_core::{PHONE_RELAYS, PhoneHostKey};
use swarmed_protocol::ALPN;

use super::requests::RequestLimits;
use crate::push::PushService;

/// A build in which either of the two could still log does not compile. A dependency that brings a
/// logger then has nothing of iroh's to print.
const _: () = assert!(
    tracing::level_filters::STATIC_MAX_LEVEL
        .into_level()
        .is_none()
        && matches!(log::STATIC_MAX_LEVEL, log::LevelFilter::Off),
    "`log` and `tracing` have to be off, by `max_level_off` in the root Cargo.toml"
);

/// How many bytes a caller may have on their way to the host at once.
pub(super) const WINDOW: u32 = 8 * 1024;

/// How the endpoint opens and what it allows, as only a test changes it: the default is what
/// Swarmed does, and nothing outside this crate can name this.
#[derive(Debug, Clone, Default)]
pub(crate) struct Ways {
    /// The relays that stand in for the default ones, with the port each has for address discovery.
    pub(crate) relays: Option<RelayMap>,
    /// Relays that may be named in the settings, for the port each has for address discovery. One
    /// that is not among them has it at iroh's own.
    pub(crate) known: Option<RelayMap>,
    /// Which certificates of a relay are trusted, in place of those Mozilla trusts.
    pub(crate) trusted: Option<CaTlsConfig>,
    /// The one address to listen on, in place of every interface at a port the system picks.
    pub(crate) bind: Option<SocketAddr>,
    /// The nameservers, in place of the system's.
    pub(crate) nameservers: Option<Nameservers>,
    /// The proxy HTTP goes through, in place of none.
    pub(crate) proxy: Option<RelayUrl>,
    pub(crate) limits: Limits,
    /// What a phone may ask for once it is in.
    pub(crate) requests: RequestLimits,
    /// What takes the pushes for phones that are not (`push/`).
    pub(crate) pushes: PushService,
}

/// Nameservers for a test.
#[derive(Debug, Clone)]
pub(crate) struct Nameservers {
    /// Those that stand for the system's.
    pub(crate) system: Vec<NameserverConfig>,
    /// Those that stand for the public ones, which are never asked.
    pub(crate) public: Vec<NameserverConfig>,
}

/// How many may be here at once, and how long things may take.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    /// Places all callers share. A place is held from the first packet until the caller is known or
    /// gone.
    pub(crate) shared: usize,
    /// Places a paired phone has of its own, on top of those.
    pub(crate) named: usize,
    /// How long a caller nobody knows keeps its place once it is refused. With the shared places it
    /// says how often strangers have the store looked into, whatever keys they use.
    pub(crate) refused: Duration,
    /// How long a caller that is not paired has to finish its handshake. A paired phone, which may
    /// be on a slow network, has all of `meeting` for it.
    pub(crate) handshake: Duration,
    /// How long a caller has, from its first packet, for all of the first messages.
    pub(crate) meeting: Duration,
    /// How long a refusal has to arrive before the connection is closed behind it.
    pub(crate) farewell: Duration,
    /// How often the core is asked whether the user has said yes to the phone that waits.
    pub(crate) asks_every: Duration,
    /// Connections one phone may have: with one more, its oldest goes.
    pub(crate) of_one_phone: usize,
    /// Connections all phones together may have: one more is told to try again.
    pub(crate) in_all: usize,
    /// How often every phone that is in is looked up again.
    pub(crate) check_every: Duration,
    /// How long an endpoint may take to close: the host's own, which tells everyone that it does, and
    /// one that proves a list.
    pub(crate) closing: Duration,
    /// How long another way of a phone, directly or through a relay, has to hold before it is
    /// noted.
    pub(crate) way_holds: Duration,
    /// How often it is noted again that a phone is connected. A note counts for
    /// `swarmed_core::CONNECTED_FOR`.
    pub(crate) noted_every: Duration,
    /// How long the relays that went from the list stay after phones were told of the new ones: for
    /// one that calls just then, by what it knew.
    pub(crate) relays_overlap: Duration,
    /// How long the second endpoint has to connect to one of the new relays.
    pub(crate) proving: Duration,
    /// How long it is until the next one tries, which doubles with each up to `longest_pause`.
    pub(crate) pause: Duration,
    pub(crate) longest_pause: Duration,
    /// How long what reads or writes the store may hold the phones up once Swarmed quits. The core
    /// waits a second for all of it.
    pub(crate) leaving: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            shared: 8,
            named: 2,
            refused: Duration::from_millis(250),
            handshake: Duration::from_secs(4),
            meeting: Duration::from_secs(10),
            farewell: Duration::from_millis(500),
            asks_every: Duration::from_millis(300),
            of_one_phone: 3,
            in_all: 32,
            check_every: crate::events::PING_EVERY,
            closing: Duration::from_secs(3),
            way_holds: Duration::from_secs(2),
            noted_every: Duration::from_mins(1),
            relays_overlap: Duration::from_secs(10),
            proving: Duration::from_secs(10),
            pause: Duration::from_secs(5),
            longest_pause: Duration::from_mins(5),
            leaving: Duration::from_millis(300),
        }
    }
}

/// Opens the endpoint, which phones know by `key`. If it cannot, why, in words for the user that name
/// no address.
pub(crate) async fn open(
    key: &PhoneHostKey,
    relays: &RelayMap,
    ways: &Ways,
) -> Result<Endpoint, String> {
    let key = SecretKey::from_bytes(key.bytes());
    let host = configured(key, relays, ways)?.alpns(vec![ALPN.to_vec()]);
    bound(host).await
}

/// Opens the endpoint that finds out whether one of `relays` takes this Mac.
pub(crate) async fn open_to_prove(relays: &RelayMap, ways: &Ways) -> Result<Endpoint, String> {
    let proves = configured(SecretKey::generate(), relays, ways)?;
    bound(proves.clear_ip_transports()).await
}

/// An endpoint with this key and `relays`, without what iroh does by itself and nobody asked for.
fn configured(key: SecretKey, relays: &RelayMap, ways: &Ways) -> Result<Builder, String> {
    let mut report = NetReportConfig::default();
    report.captive_portal_check = false;
    let builder = Endpoint::builder(presets::Minimal)
        .secret_key(key)
        .relay_mode(RelayMode::Custom(copy_of(relays)))
        .transport_config(for_anybody(&ways.requests))
        .dns_resolver(names(ways.nameservers.as_ref()))
        .portmapper_config(PortmapperConfig::Disabled)
        .net_report_config(report);
    changed(builder, ways)
}

async fn bound(builder: Builder) -> Result<Endpoint, String> {
    #[expect(
        clippy::disallowed_methods,
        reason = "the one place that opens an endpoint of the host's"
    )]
    let opened = builder.bind().await;
    opened.map_err(|error| could_not_open(&error))
}

/// The same relays in a map of its own. A clone of a map is the same one, and an endpoint changes the
/// one it was given as relays come and go.
pub(super) fn copy_of(relays: &RelayMap) -> RelayMap {
    relays.relays()
}

/// The relays at `addresses`, as the core lists them.
pub(crate) fn relay_map(addresses: &[String], ways: &Ways) -> Result<RelayMap, String> {
    let relays = match &ways.relays {
        Some(stand_in) if addresses == PHONE_RELAYS => copy_of(stand_in),
        _ => named(addresses, ways)?,
    };
    if relays
        .urls::<Vec<_>>()
        .iter()
        .all(|relay| allowed(relay, ways))
    {
        Ok(relays)
    } else {
        Err("a test may only name relays on this computer".to_string())
    }
}

/// The relays at `addresses`, each with address discovery at iroh's own port for it, unless a test
/// knows another.
fn named(addresses: &[String], ways: &Ways) -> Result<RelayMap, String> {
    let relays = addresses.iter().map(|address| {
        let relay: RelayUrl = address
            .parse()
            .map_err(|_| "an address in the list is not that of a relay".to_string())?;
        let known = ways.known.as_ref().and_then(|known| known.get(&relay));
        Ok(known.unwrap_or_else(|| Arc::new(RelayConfig::from(relay))))
    });
    relays.collect()
}

/// Whether the endpoint may go to `relay`, as far as this build goes.
#[cfg(not(test))]
const fn allowed(_relay: &RelayUrl, _ways: &Ways) -> bool {
    true
}

/// No test reaches a real relay, also when it forgets to say where its own are. A name under `.test`
/// belongs to nobody, and is looked up only where the test has a nameserver for it.
#[cfg(test)]
fn allowed(relay: &RelayUrl, ways: &Ways) -> bool {
    let Some(host) = relay.host_str() else {
        return false;
    };
    let address = host.parse::<std::net::IpAddr>();
    let of_nobody = host.rsplit('.').next() == Some("test");
    address.is_ok_and(|address| address.is_loopback()) || (ways.nameservers.is_some() && of_nobody)
}

/// What a connection may do before the host knows whose it is, and how much may be on its way at
/// any time: to the other side, and to the host on one stream.
fn for_anybody(later: &RequestLimits) -> QuicTransportConfig {
    QuicTransportConfig::builder()
        .max_concurrent_bidi_streams(VarInt::from_u32(0))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        .datagram_receive_buffer_size(None)
        .receive_window(VarInt::from_u32(WINDOW))
        .stream_receive_window(VarInt::from_u32(later.stream_window))
        .send_window(later.send_window.into())
        .build()
}

/// What finds the relays' addresses: the system's nameservers and no others.
fn names(instead: Option<&Nameservers>) -> DnsResolver {
    let builder = DnsResolver::builder();
    let builder = match instead {
        None => builder.with_system_defaults(),
        Some(given) => builder
            .add_nameserver_configs(given.system.clone())
            .fallback_nameserver_configs(given.public.clone()),
    };
    builder.disable_fallback().build()
}

/// `builder` with what a test changes.
fn changed(mut builder: Builder, ways: &Ways) -> Result<Builder, String> {
    if let Some(trusted) = &ways.trusted {
        builder = builder.ca_tls_config(trusted.clone());
    }
    if let Some(proxy) = &ways.proxy {
        builder = builder.proxy_url((**proxy).clone());
    }
    let Some(address) = ways.bind else {
        return Ok(builder);
    };
    builder
        .clear_ip_transports()
        .bind_addr(address)
        .map_err(|_| "the address to listen on is not one".to_string())
}

/// Why it did not open, without what iroh says of it, which may name addresses.
fn could_not_open(error: &BindError) -> String {
    match error {
        BindError::Sockets { source, .. } => {
            format!(
                "no network port could be opened for phones ({})",
                source.kind()
            )
        }
        _ => "the way in for phones could not be set up".to_string(),
    }
}
