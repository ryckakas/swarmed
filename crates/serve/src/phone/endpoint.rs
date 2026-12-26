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
//! A caller has proven nothing until its handshake is through, so a connection starts with what
//! anybody may have: no stream and no datagram of its own, and a window that holds the answer to a
//! welcome twice. Only a phone that is in gets more (`requests/`). How much may be on its way to
//! the other side, and on one stream, is the same for all, since iroh takes that here and nowhere
//! later.

use std::net::SocketAddr;
use std::time::Duration;

use iroh::dns::{DnsResolver, NameserverConfig};
use iroh::endpoint::{BindError, Builder, PortmapperConfig, QuicTransportConfig, VarInt, presets};
use iroh::tls::CaTlsConfig;
use iroh::{Endpoint, NetReportConfig, RelayMap, RelayMode, RelayUrl, SecretKey};
use swarmed_protocol::ALPN;

use super::Wanted;
use super::requests::RequestLimits;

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
    /// The relays, in place of the core's, with the port each has for address discovery.
    pub(crate) relays: Option<RelayMap>,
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
    /// How long the endpoint may take to tell everyone that it closes.
    pub(crate) closing: Duration,
    /// How long another way of a phone, directly or through a relay, has to hold before it is
    /// noted.
    pub(crate) way_holds: Duration,
    /// How often it is noted again that a phone is connected. A note counts for
    /// `swarmed_core::CONNECTED_FOR`.
    pub(crate) noted_every: Duration,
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
        }
    }
}

/// Opens the endpoint. If it cannot, why, in words for the user that name no address.
pub(crate) async fn open(wanted: &Wanted, ways: &Ways) -> Result<Endpoint, String> {
    let relays = match &ways.relays {
        Some(relays) => relays.clone(),
        None => relay_map(&wanted.relays)?,
    };
    let mut report = NetReportConfig::default();
    report.captive_portal_check = false;
    let builder = Endpoint::builder(presets::Minimal)
        .secret_key(SecretKey::from_bytes(wanted.key.bytes()))
        .alpns(vec![ALPN.to_vec()])
        .relay_mode(RelayMode::Custom(relays))
        .transport_config(for_anybody(&ways.requests))
        .dns_resolver(names(ways.nameservers.as_ref()))
        .portmapper_config(PortmapperConfig::Disabled)
        .net_report_config(report);
    #[expect(
        clippy::disallowed_methods,
        reason = "the one place that opens the host's endpoint"
    )]
    let opened = changed(builder, ways)?.bind().await;
    opened.map_err(|error| could_not_open(&error))
}

/// The relays at `addresses`, each with address discovery at iroh's own port for it.
fn relay_map(addresses: &[String]) -> Result<RelayMap, String> {
    let relays = addresses.iter().map(|address| {
        let relay = address.parse::<RelayUrl>();
        relay.map_err(|_| format!("`{address}` is not the address of a relay"))
    });
    relays.collect()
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
