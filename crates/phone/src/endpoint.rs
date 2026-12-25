//! The phone's iroh endpoint, opened in this one place: `clippy.toml` refuses it anywhere else.
//!
//! It starts from iroh's `Minimal` preset, which has no relays and no address lookup of its own,
//! and never from `N0`, which publishes where an endpoint is to n0's DNS. On top of that it leaves
//! out what iroh does by default and the phone never asked for:
//!
//! - **Port mapping,** which asks the router to open a port. It is not in the build either.
//! - **The captive portal check,** a plain HTTP request.
//! - **Public DNS servers,** which iroh asks when the system's give no answer.
//!
//! What iroh logs, the host's ID and addresses among it, is compiled out of a release build.
//!
//! Early data (0-RTT) is never used, since it can be replayed, and iroh's options to write a
//! connection's secrets or its packets to a file (`keylog`, `qlog`) stay off.

use iroh::dns::DnsResolver;
use iroh::endpoint::{Builder, PortmapperConfig, QuicTransportConfig, VarInt, presets};
use iroh::{Endpoint, NetReportConfig, RelayMap, RelayMode, RelayUrl};

use crate::key::PhoneKey;

/// A release build in which either of the two could still log does not compile. A dependency that
/// brings a logger then has nothing of iroh's to print.
const _: () = assert!(
    cfg!(debug_assertions)
        || (tracing::level_filters::STATIC_MAX_LEVEL
            .into_level()
            .is_none()
            && matches!(log::STATIC_MAX_LEVEL, log::LevelFilter::Off)),
    "a release build needs `release_max_level_off` of both `log` and `tracing`"
);

/// How many streams a host may have open towards the phone: the one of the first messages.
const HOST_STREAMS: u32 = 1;

/// Opens the phone's endpoint, which connects to the nearest of `relays`. None if it cannot.
pub(crate) async fn open(key: &PhoneKey, relays: &[RelayUrl]) -> Option<Endpoint> {
    let mut report = NetReportConfig::default();
    report.captive_portal_check = false;
    let transport = QuicTransportConfig::builder()
        .max_concurrent_bidi_streams(VarInt::from_u32(HOST_STREAMS))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        .build();
    let dns = DnsResolver::builder()
        .with_system_defaults()
        .disable_fallback()
        .build();
    let builder = Endpoint::builder(presets::Minimal)
        .secret_key(key.secret())
        .relay_mode(RelayMode::Custom(RelayMap::from_iter(
            relays.iter().cloned(),
        )))
        .dns_resolver(dns)
        .portmapper_config(PortmapperConfig::Disabled)
        .net_report_config(report)
        .transport_config(transport);
    #[expect(
        clippy::disallowed_methods,
        reason = "the one place that opens the phone's endpoint"
    )]
    let opened = for_this_build(builder)?.bind().await;
    opened.ok()
}

#[cfg(not(feature = "loopback"))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the tests' build can fail here, and the two have one shape"
)]
fn for_this_build(builder: Builder) -> Option<Builder> {
    Some(builder)
}

/// Never leaves the machine, and takes the certificate a test's relay signed for itself.
#[cfg(feature = "loopback")]
fn for_this_build(builder: Builder) -> Option<Builder> {
    builder
        .ca_tls_config(iroh::tls::CaTlsConfig::insecure_skip_verify())
        .clear_ip_transports()
        .bind_addr((std::net::Ipv4Addr::LOCALHOST, 0))
        .ok()
}
