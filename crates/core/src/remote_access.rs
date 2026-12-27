//! Where Swarmed can be reached from a browser on another device, and whether it is (#714).
//!
//! - **A setting, off by default** (`remote_access`), with a port of its own (`remote_port`,
//!   [`REMOTE_PORT`] unless the user chose another). Only the user turns it on, in Settings or
//!   by running `swarmed serve`, which is refused in an agent's shell: `configure` cannot reach
//!   either, not even as a proposal (`configure.rs`), since they widen what can reach the
//!   machine.
//! - **Two ports, side by side.** The UI and its commands at `remote_port`, and agents' views
//!   and MCP apps at the next ([`remote_views_port`]), an origin of their own: `swarmed-serve`
//!   listens on both or on neither, and Settings lists both ([`RemoteStatus::views_port`]).
//! - **Loopback and the tailnet, nothing else.** The server listens on `127.0.0.1` always, and
//!   on the Mac's Tailscale address when it has one ([`Core::remote_addresses`]); never on
//!   `0.0.0.0` or another interface. Tailscale encrypts what crosses the tailnet, so the token
//!   never crosses a network in the clear; a plain LAN would carry it so, and is refused. A
//!   test pins it to loopback ([`Core::set_remote_loopback_only`]), and Tailscale is not asked.
//! - **The Tailscale address is Tailscale's word.** It is what the user's `tailscale ip -4`
//!   prints, found on the `PATH` of the user's shell (`shellenv.rs`), or else in the Mac app's
//!   bundle at [`TAILSCALE_APP`]. It is taken only inside `100.64.0.0/10`, the range tailnet
//!   addresses come from: whatever else a program of that name prints is not listened on, and
//!   the status says why. The answer is kept for [`ASK_EVERY`], so that a server checking every
//!   few seconds, and a status read at every look, start no process each time. A process that
//!   takes longer than [`TAILSCALE_TIMEOUT`] counts as Tailscale not running.
//! - **Blocking.** Asking Tailscale runs a process with `std::process`, not Tokio's: a command
//!   of the app that is not `async` has no runtime to spawn on (`docs/development/core.md`). Call
//!   [`Core::remote_status`] and [`remote_bind_addresses`] off an async runtime's threads
//!   (`spawn_blocking`), or from a thread of their own.
//! - **One server, the house's.** Only the Swarmed that keeps house serves (`presence.rs`), the
//!   app or `swarmed serve`: an agent started from a paired browser is then never "elsewhere"
//!   for the window (`claim_run`). Any other says [`RemoteStatus::elsewhere`] when the house is
//!   held by another process. The server says whether it listens
//!   ([`Core::remote_listening_set`], read as [`Core::remote_serving`]) and why it could not
//!   ([`Core::remote_problem_set`]), and the status passes the problem on.
//! - **A change of the server's problem is told**, as a configuration event of kind
//!   `remote_access` on session id 0, so that Settings, which shows the status, reads it again:
//!   a port another program holds is said there as soon as the server finds it.
//! - **Phones come another way** (`phone_app.rs`): over iroh, by a relay or directly, behind a
//!   setting of its own (`remote_phone`) that counts only while `remote_access` is on. How that
//!   way stands is kept beside this server's problem, and is told as a change of the same kind.
//! - **A Swarmed that quits tells the phones first** ([`Core::leave`]), so that they try again at
//!   once and find another one that takes over. Its endpoint waits for that
//!   ([`Core::phones_leaving`]), closes, and says so ([`Core::phones_told`]). Leaving waits for it
//!   no longer than [`PHONES_TOLD_WITHIN`], and not at all while no endpoint is open.
//! - **Whether one is open is said by the endpoint for this alone**
//!   ([`Core::phone_endpoint_opens`]). [`PhoneConnection`] cannot tell: it names a problem, such as
//!   a host key that cannot be read, while the endpoint is open and phones are connected. Asking to
//!   open and leaving are decided under one lock, so none opens that leaving would not know of.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::agent::AgentEvent;
use crate::phone_app::PhoneConnection;
use crate::{Core, lock};

/// The kind of [`AgentEvent::ConfigChanged`] that says how remote access stands changed.
pub(crate) const REMOTE_CHANGED: &str = "remote_access";

/// The port remote access listens on unless the user chose another.
///
/// Unassigned in IANA's registry (24250 to 24320 are), and below every system's range of
/// ephemeral ports (Linux's starts at 32768, macOS's at 49152), so no outgoing connection is
/// ever handed it.
pub const REMOTE_PORT: u16 = 24_287;

/// The port agents' views and MCP apps are served at, beside remote access's `port`.
///
/// The next one, so that they come from an origin of their own on the same addresses. None for
/// the last port there is, 65535, which has no next: remote access cannot listen then, and
/// says so.
#[must_use]
pub const fn remote_views_port(port: u16) -> Option<u16> {
    port.checked_add(1)
}

/// Where the Mac app of Tailscale keeps the program that answers its command line, for a user
/// who has no `tailscale` on their `PATH`.
pub const TAILSCALE_APP: &str = "/Applications/Tailscale.app/Contents/MacOS/Tailscale";

/// How long an answer of Tailscale is kept before it is asked again.
pub const ASK_EVERY: Duration = Duration::from_secs(60);

/// How long `tailscale ip -4` may take before it counts as Tailscale not running.
pub const TAILSCALE_TIMEOUT: Duration = Duration::from_secs(3);

/// How long leaving waits at most for the phones to be told, from its start on. A relay that is
/// gone or a phone that lost its network must not hold it up.
const PHONES_TOLD_WITHIN: Duration = Duration::from_secs(1);

/// How often a running `tailscale` is looked at while it is waited for.
const POLL: Duration = Duration::from_millis(20);

/// The range every tailnet address is in: Tailscale's carrier-grade NAT block, `100.64.0.0/10`.
const TAILNET: (Ipv4Addr, u32) = (Ipv4Addr::new(100, 64, 0, 0), 10);

/// What Tailscale's command line said of this machine, as [`RemoteStatus`] tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TailscaleState {
    /// `tailscale ip -4` printed an address. It is listened on only if it is in
    /// `100.64.0.0/10`; otherwise [`RemoteStatus::problem`] says why it is not.
    Found,
    /// The command is there, but printed no address, failed, or took too long: Tailscale is
    /// stopped, logged out or not connected.
    NotRunning,
    /// No `tailscale` on the user's `PATH`, and no Tailscale app.
    NoCommand,
}

/// Whether Swarmed can be reached from a browser on another device, and at which addresses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteStatus {
    /// Whether the user turned remote access on (`remote_access`).
    pub on: bool,
    /// The port it listens on, or would (`remote_port`).
    pub port: u16,
    /// The port agents' views and MCP apps are served at, or would be: the next one
    /// ([`remote_views_port`]). None when `port` is the last there is.
    pub views_port: Option<u16>,
    /// The addresses it listens on while it is on, or would, as `http://ip:port`: loopback
    /// always, then the Mac's Tailscale address when it has one.
    pub addresses: Vec<String>,
    /// What Tailscale's command line said.
    pub tailscale: TailscaleState,
    /// Whether another Swarmed keeps house on this data, which is the one that serves: this one
    /// does not.
    pub elsewhere: bool,
    /// Why remote access does not work as it should, in words for the user: the settings could
    /// not be read, Tailscale's address is outside the tailnet's range, or the server could
    /// not listen.
    pub problem: Option<String>,
}

/// What Tailscale's command line said, as it was last asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tailnet {
    /// An address in `100.64.0.0/10`.
    Found(Ipv4Addr),
    /// An address outside that range, which is not used.
    Outside(Ipv4Addr),
    NotRunning,
    NoCommand,
}

impl Tailnet {
    /// The address to listen on, if there is one to use.
    const fn address(self) -> Option<Ipv4Addr> {
        match self {
            Self::Found(address) => Some(address),
            Self::Outside(_) | Self::NotRunning | Self::NoCommand => None,
        }
    }

    const fn state(self) -> TailscaleState {
        match self {
            Self::Found(_) | Self::Outside(_) => TailscaleState::Found,
            Self::NotRunning => TailscaleState::NotRunning,
            Self::NoCommand => TailscaleState::NoCommand,
        }
    }

    /// What is wrong with the answer, for the user.
    fn problem(self) -> Option<String> {
        let Self::Outside(address) = self else {
            return None;
        };
        let (base, bits) = TAILNET;
        Some(format!(
            "Tailscale says this Mac's address is {address}, which is outside {base}/{bits}, \
             where tailnet addresses are, so remote access does not listen on it"
        ))
    }
}

/// The last answer of Tailscale, and when it was had.
static ASKED: Mutex<Option<(Instant, Tailnet)>> = Mutex::new(None);

/// Whether `address` is a tailnet's: in `100.64.0.0/10`.
#[must_use]
pub fn in_tailnet(address: Ipv4Addr) -> bool {
    let (base, bits) = TAILNET;
    let mask = u32::MAX << (32 - bits);
    u32::from(address) & mask == u32::from(base)
}

/// The IPv4 address `tailscale ip -4` printed: the first line that is one, whatever else was
/// printed around it.
fn printed_address(printed: &str) -> Option<Ipv4Addr> {
    printed
        .lines()
        .find_map(|line| line.trim().parse::<Ipv4Addr>().ok())
}

/// The answer an exit and its output make.
fn answer_of(succeeded: bool, printed: &str) -> Tailnet {
    match printed_address(printed).filter(|_| succeeded) {
        Some(address) if in_tailnet(address) => Tailnet::Found(address),
        Some(address) => Tailnet::Outside(address),
        None => Tailnet::NotRunning,
    }
}

/// Tailscale's program: `tailscale` on the `PATH` of the user's shell, or the Mac app's.
fn tailscale_program() -> Option<PathBuf> {
    let path = crate::shellenv::path();
    let on_path = std::env::split_paths(&path)
        .map(|dir| dir.join("tailscale"))
        .find(|program| program.is_file());
    on_path.or_else(|| {
        let app = PathBuf::from(TAILSCALE_APP);
        app.is_file().then_some(app)
    })
}

/// Asks Tailscale's command line for this machine's IPv4 address, waiting at most
/// [`TAILSCALE_TIMEOUT`].
fn ask_tailscale() -> Tailnet {
    let Some(program) = tailscale_program() else {
        return Tailnet::NoCommand;
    };
    let child = Command::new(program)
        .args(["ip", "-4"])
        .env("PATH", crate::shellenv::path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return Tailnet::NotRunning;
    };
    let until = Instant::now() + TAILSCALE_TIMEOUT;
    while matches!(child.try_wait(), Ok(None)) {
        if Instant::now() >= until {
            child.kill().ok();
            child.wait().ok();
            return Tailnet::NotRunning;
        }
        std::thread::sleep(POLL);
    }
    match child.wait_with_output() {
        Ok(output) => answer_of(
            output.status.success(),
            &String::from_utf8_lossy(&output.stdout),
        ),
        Err(_) => Tailnet::NotRunning,
    }
}

/// What Tailscale said, asked again only once [`ASK_EVERY`] has passed since it last was.
/// Others asking meanwhile wait for the same answer rather than start a second process.
fn tailnet() -> Tailnet {
    let mut asked = lock(&ASKED);
    if let Some((at, answer)) = *asked
        && at.elapsed() < ASK_EVERY
    {
        return answer;
    }
    let answer = ask_tailscale();
    *asked = Some((Instant::now(), answer));
    answer
}

/// The Mac's Tailscale address, when it has one in `100.64.0.0/10`. Asks Tailscale at most once
/// a minute, and blocks while it does (see the module's doc).
#[must_use]
pub fn tailscale_address() -> Option<Ipv4Addr> {
    tailnet().address()
}

/// The addresses remote access listens on at `port`.
///
/// `127.0.0.1` always, then the Mac's Tailscale address when it has one. Never `0.0.0.0`, and
/// never another interface. Blocks while Tailscale is asked, at most once a minute (see the
/// module's doc).
#[must_use]
pub fn remote_bind_addresses(port: u16) -> Vec<SocketAddr> {
    bind_addresses(port, tailscale_address())
}

/// Loopback, then `tailscale` if there is one, at `port`.
fn bind_addresses(port: u16, tailscale: Option<Ipv4Addr>) -> Vec<SocketAddr> {
    std::iter::once(Ipv4Addr::LOCALHOST)
        .chain(tailscale)
        .map(|address| SocketAddr::new(IpAddr::V4(address), port))
        .collect()
}

/// Whether the remote access server serves, as it last said ([`Core::remote_serving`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteServing {
    /// It is not wanted here, or has not tried to listen since it was.
    Idle,
    /// It listens.
    Listening,
    /// It tried and could not listen: [`RemoteStatus::problem`] says why, and it tries again
    /// at its next look.
    CouldNot,
}

/// What the remote access server last said of itself, for the status to pass on.
#[derive(Debug, Default)]
pub(crate) struct RemoteServer {
    /// Why it could not listen, if it could not.
    problem: Mutex<Option<String>>,
    /// Whether it listens.
    listening: AtomicBool,
    /// Whether it listens on loopback alone and Tailscale is never asked, as a test has it.
    loopback_only: bool,
    /// How the way in for phones stands, which is another than the server's (`phone_app.rs`).
    pub(crate) phone: Mutex<PhoneConnection>,
    /// Whether phones are answered here, and whether that is about to end.
    phones: watch::Sender<Phones>,
}

/// Whether phones are answered here, as leaving has to know it.
#[derive(Debug, Clone, Copy, Default)]
struct Phones {
    /// The endpoint is open, or being opened, or its phones are not told yet that it closes.
    open: bool,
    /// This Swarmed is leaving.
    leaving: bool,
}

impl Core {
    /// Whether Swarmed can be reached from another device, at which addresses, and what is in
    /// the way. Never fails: settings that cannot be read count as off, and say so in
    /// [`RemoteStatus::problem`]. Blocks while Tailscale is asked, at most once a minute (see
    /// the module's doc).
    #[must_use]
    pub fn remote_status(&self) -> RemoteStatus {
        let (on, port, unread) = match self.settings() {
            Ok(settings) => (settings.remote_access, settings.remote_port, None),
            Err(error) => (
                false,
                REMOTE_PORT,
                Some(format!("The settings could not be read: {error}")),
            ),
        };
        // Pinned to loopback, it says what it would with no Tailscale on the machine.
        let tailnet = if self.remote_server.loopback_only {
            Tailnet::NoCommand
        } else {
            tailnet()
        };
        let addresses = bind_addresses(port, tailnet.address())
            .into_iter()
            .map(|address| format!("http://{address}"))
            .collect();
        let server = lock(&self.remote_server.problem).clone();
        RemoteStatus {
            on,
            port,
            views_port: remote_views_port(port),
            addresses,
            tailscale: tailnet.state(),
            elsewhere: !self.house_here() && self.house_kept(),
            problem: unread.or(server).or_else(|| tailnet.problem()),
        }
    }

    /// Says why the server could not listen, such as a port another program holds, or `None`
    /// once it listens again: [`Core::remote_status`] passes it on. For the server alone.
    ///
    /// A change is published as [`AgentEvent::ConfigChanged`] of kind `remote_access`, on
    /// session id 0, so that Settings reads the status again; the same problem said again
    /// publishes nothing, and the server says it at every look.
    pub fn remote_problem_set(&self, problem: Option<String>) {
        let mut held = lock(&self.remote_server.problem);
        if *held == problem {
            return;
        }
        *held = problem;
        drop(held);
        self.remote_access_changed();
    }

    /// Tells this process's front ends that how remote access stands changed.
    pub(crate) fn remote_access_changed(&self) {
        let kind = REMOTE_CHANGED.to_string();
        self.live.publish_apart(AgentEvent::ConfigChanged { kind });
    }

    /// Says whether the server listens, before it says its problem
    /// ([`Core::remote_problem_set`]). For the server alone; the status does not change, so
    /// nothing is published.
    pub fn remote_listening_set(&self, listening: bool) {
        self.remote_server
            .listening
            .store(listening, Ordering::Relaxed);
    }

    /// Whether the server serves, as it last said: listening, could not, or neither, as when
    /// it is not wanted here or has not tried since it was. `swarmed serve` says how it stands
    /// by it.
    #[must_use]
    pub fn remote_serving(&self) -> RemoteServing {
        if self.remote_server.listening.load(Ordering::Relaxed) {
            RemoteServing::Listening
        } else if lock(&self.remote_server.problem).is_some() {
            RemoteServing::CouldNot
        } else {
            RemoteServing::Idle
        }
    }

    /// Says that the endpoint for phones is about to open, for leaving to wait until its phones
    /// were told. For the endpoint alone, right before it opens one. Says `false` once this Swarmed
    /// is leaving: then it must not open one any more. [`Core::phones_told`] takes it back, also
    /// after one that could not be opened.
    #[must_use]
    pub fn phone_endpoint_opens(&self) -> bool {
        self.remote_server.phones.send_if_modified(|phones| {
            phones.open |= !phones.leaving;
            !phones.leaving
        })
    }

    /// Waits until this Swarmed is leaving, so that the endpoint can tell its phones. Done at once
    /// for one who asks after that began, and once the core is gone. It does not hold the core.
    pub fn phones_leaving(&self) -> impl Future<Output = ()> + Send + use<> {
        let mut phones = self.remote_server.phones.subscribe();
        async move { drop(phones.wait_for(|phones| phones.leaving).await) }
    }

    /// Says that the endpoint is closed and its phones were told, or that none was opened. For the
    /// endpoint alone, whenever it has closed one, whatever for.
    pub fn phones_told(&self) {
        let told = |phones: &mut Phones| std::mem::take(&mut phones.open);
        self.remote_server.phones.send_if_modified(told);
    }

    /// Has the endpoint tell the phones that this Swarmed quits, at once. What is given waits until
    /// they were told, for [`PHONES_TOLD_WITHIN`] from now at most.
    pub(crate) fn phones_leave(&self) -> impl Future<Output = ()> + Send + use<> {
        let until = tokio::time::Instant::now() + PHONES_TOLD_WITHIN;
        let mut phones = self.remote_server.phones.subscribe();
        self.remote_server
            .phones
            .send_modify(|phones| phones.leaving = true);
        async move {
            let told = phones.wait_for(|phones| !phones.open);
            drop(tokio::time::timeout_at(until, told).await);
        }
    }

    /// Whether this Swarmed is leaving, after which nothing opens for phones.
    pub(crate) fn phones_left(&self) -> bool {
        self.remote_server.phones.borrow().leaving
    }

    /// The addresses remote access listens on at `port`: [`remote_bind_addresses`]'s, or
    /// loopback alone, without asking Tailscale, once [`Core::set_remote_loopback_only`] was
    /// called. Blocks while Tailscale is asked, as that does.
    #[must_use]
    pub fn remote_addresses(&self, port: u16) -> Vec<SocketAddr> {
        if self.remote_server.loopback_only {
            return bind_addresses(port, None);
        }
        remote_bind_addresses(port)
    }

    /// Pins remote access to loopback: [`Core::remote_addresses`] and [`Core::remote_status`]
    /// never ask Tailscale, and nothing listens on a tailnet address. For tests, which must not
    /// reach the machine's tailnet.
    pub fn set_remote_loopback_only(&mut self) {
        self.remote_server.loopback_only = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addresses_in_100_64_0_0_slash_10_are_a_tailnets() {
        let address = |text: &str| text.parse::<Ipv4Addr>().expect("an address");
        for inside in [
            "100.64.0.0",
            "100.64.0.1",
            "100.101.102.103",
            "100.127.255.255",
        ] {
            assert!(in_tailnet(address(inside)), "{inside}");
        }
        for outside in [
            "100.63.255.255",
            "100.128.0.0",
            "100.0.0.1",
            "10.0.0.1",
            "192.168.1.20",
            "127.0.0.1",
            "0.0.0.0",
            "255.255.255.255",
        ] {
            assert!(!in_tailnet(address(outside)), "{outside}");
        }
    }

    #[test]
    fn the_address_is_read_from_what_tailscale_printed() {
        let found = Ipv4Addr::new(100, 101, 102, 103);
        assert_eq!(answer_of(true, "100.101.102.103\n"), Tailnet::Found(found));
        // Whatever is printed around it, as a warning of a newer version would be.
        let warned = "Warning: client version differs from tailscaled\n  100.101.102.103  \n";
        assert_eq!(answer_of(true, warned), Tailnet::Found(found));
        // Stopped or logged out: no address, or a failed run whatever it printed.
        assert_eq!(
            answer_of(false, "Tailscale is stopped.\n"),
            Tailnet::NotRunning
        );
        assert_eq!(answer_of(true, ""), Tailnet::NotRunning);
        assert_eq!(answer_of(false, "100.101.102.103\n"), Tailnet::NotRunning);
        // An IPv6 address is not taken for an IPv4 one.
        assert_eq!(answer_of(true, "fd7a:115c:a1e0::1\n"), Tailnet::NotRunning);
        // One outside the tailnet's range is seen but not used, and said.
        let outside = answer_of(true, "192.168.1.20\n");
        assert_eq!(outside, Tailnet::Outside(Ipv4Addr::new(192, 168, 1, 20)));
        assert_eq!(outside.address(), None);
        assert_eq!(outside.state(), TailscaleState::Found);
        let said = outside.problem().expect("says why");
        assert!(
            said.contains("192.168.1.20") && said.contains("100.64.0.0/10"),
            "{said}"
        );
        assert_eq!(Tailnet::Found(found).problem(), None);
    }

    #[test]
    fn loopback_is_always_listened_on_and_every_interface_never() {
        let tailscale = Ipv4Addr::new(100, 101, 102, 103);
        let written = |addresses: Vec<SocketAddr>| {
            addresses
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        };
        assert_eq!(written(bind_addresses(24_287, None)), ["127.0.0.1:24287"]);
        assert_eq!(
            written(bind_addresses(24_287, Some(tailscale))),
            ["127.0.0.1:24287", "100.101.102.103:24287"]
        );
        // Whatever Tailscale says now, as asked on this machine.
        let here = remote_bind_addresses(24_287);
        assert_eq!(here[0].ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert!(here.iter().all(|address| !address.ip().is_unspecified()));
    }

    #[test]
    fn views_are_served_at_the_next_port_and_the_last_port_has_none() {
        assert_eq!(remote_views_port(REMOTE_PORT), Some(24_288));
        assert_eq!(remote_views_port(65_534), Some(65_535));
        assert_eq!(remote_views_port(65_535), None);
    }

    #[test]
    fn the_states_are_written_in_snake_case() {
        let written = |state| serde_json::to_string(&state).expect("writes");
        assert_eq!(written(TailscaleState::Found), "\"found\"");
        assert_eq!(written(TailscaleState::NotRunning), "\"not_running\"");
        assert_eq!(written(TailscaleState::NoCommand), "\"no_command\"");
    }
}
