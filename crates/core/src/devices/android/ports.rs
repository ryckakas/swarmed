//! The ports of a task's emulator: its console's, even, `adb`'s, the next one up, and, for the
//! Device pane's, which draws it through its gRPC, the gRPC's, the console's plus 3000 (8554 to
//! 8682). One in a window of its own has no gRPC (`android.rs`).
//!
//! - **Up to 5584 first.** 5554 to 5584 are the console ports the emulator's help gives, and
//!   the ones `adb` looks through for emulators as its server starts (to 5585): 16 pairs. Past
//!   them, to 5682, emulators were seen to run, and are taken only when none of those will do.
//! - **Given, not held.** The task's pair is written in its `android/port`, and stays its own as
//!   long as no other task is given it and nothing else listens there. A pair for a task that
//!   has none, or must move, is one no task is given; where none of those is free in a range,
//!   the pair of a task whose emulator does not run, the one whose emulator ran longest ago (by
//!   what it last printed): that task's `android/port` is deleted, and its sessions are started
//!   again at once by the start that took it, as they name a serial that is another task's
//!   now; its next start takes another pair. Only running emulators hold their
//!   pairs, and no more run than `max_devices` allows: tasks without number never run out of
//!   ports, and seldom go past 5584.
//! - **Free** means that nothing listens on any of the start's ports, on `127.0.0.1`, where the
//!   emulator listens, nor where a bind of `127.0.0.1` passes beside a listener on macOS: on the
//!   wildcard address or on `::1`. So each port is bound, and a connection to it tried on both
//!   loopback addresses. The gRPC port counts only for a start that asks for a gRPC: where
//!   something holds it on `127.0.0.1`, the emulator listens on `[::1]` instead, and says
//!   nothing of it but its log line, so that what holds `127.0.0.1` would be handed the token;
//!   where both are held, it starts no gRPC, writes no discovery file, and hangs and ends by
//!   itself some 25 seconds later. A start that meets either as it starts moves to another pair
//!   (`android.rs`). A start in a window keeps a pair whose gRPC port is another's, as before
//!   the pane.

use std::hash::BuildHasher;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::ops::RangeInclusive;
use std::time::{Duration, Instant, SystemTime};

use tokio::net::TcpSocket;

use super::super::DevicePlatform;
use super::super::records;
use crate::Paths;

/// The ports an emulator's console may take; `adb`'s is the next one up. Past the 5584 the
/// emulator's help gives, 5682 and 5684 were seen to work.
pub(super) const PORTS: RangeInclusive<u16> = 5554..=5682;

/// The last console port the emulator's help gives, whose `adb` port is the last one `adb`
/// looks through as its server starts.
const DOCUMENTED_LAST: u16 = 5584;

/// How long a connection to a port is given, to see whether anything listens there: on the
/// loopback addresses, one is taken or refused at once.
const KNOCK: Duration = Duration::from_millis(200);

/// How far above its console's port an emulator's gRPC is.
const GRPC_ABOVE: u16 = 3000;

/// The port of the gRPC of the emulator whose console is on `console`.
pub(super) fn grpc_port(console: u16) -> u16 {
    console + GRPC_ABOVE
}

/// Another task's pair, as its `android/port` gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Given {
    task: i64,
    port: u16,
    /// Whether that task's emulator runs, or is being made, which holds the pair.
    runs: bool,
    /// When that task's emulator last printed anything, if it ever ran.
    used: Option<SystemTime>,
}

/// The port the task's emulator takes, written in its `android/port`: the one there, unless
/// another task is given it, it was `tried`, or it is not `free` (for a start, [`port_free`]:
/// nothing listens on its ports); else one picked ([`pick`]), each range gone round from
/// `seed`: 0 for a first try, a random place for another ([`scattered`]). With it, the task
/// whose pair it was, if it was another's.
pub(super) fn port_for(
    paths: &Paths,
    task: i64,
    tried: &[u16],
    seed: u64,
    free: impl Fn(u16) -> bool,
) -> Result<(u16, Option<i64>), String> {
    let file = records::port_file(paths, task);
    let given = given(paths, task);
    let given_another = |port: u16| given.iter().any(|one| one.port == port);
    let kept = records::read_port(&file)
        .filter(|port| !tried.contains(port) && !given_another(*port) && free(*port));
    if let Some(port) = kept {
        return Ok((port, None));
    }
    let (port, from) = pick(&given, tried, seed, free).ok_or_else(|| {
        format!(
            "every port an emulator can take ({} to {}) is in use",
            PORTS.start(),
            PORTS.end()
        )
    })?;
    if let Some(task) = from {
        records::forget_port(paths, task, port);
    }
    records::write_id(&file, &port.to_string()).map_err(|error| error.to_string())?;
    Ok((port, from))
}

/// The pairs other tasks than `except` are given, with whether each one's emulator runs.
fn given(paths: &Paths, except: i64) -> Vec<Given> {
    let given = records::ports_given(paths, except);
    let given = given.into_iter().map(|(task, port)| {
        let record = records::record(&paths.data_dir, task, DevicePlatform::Android);
        let runs = records::is_making(&record)
            || records::running(&paths.data_dir, task, DevicePlatform::Android).is_some();
        let printed = std::fs::metadata(records::emulator_output(paths, task));
        let used = printed.and_then(|printed| printed.modified()).ok();
        Given {
            task,
            port,
            runs,
            used,
        }
    });
    given.collect()
}

/// A free pair that was not `tried`, as `free` has it, and the task it is taken from if it was
/// another's: of those up to [`DOCUMENTED_LAST`] first, then of those above. In each, one no
/// task is given, gone round from `seed`; else the one given to the task whose emulator ran
/// longest ago, of those whose emulators do not run.
fn pick(
    given: &[Given],
    tried: &[u16],
    seed: u64,
    free: impl Fn(u16) -> bool,
) -> Option<(u16, Option<i64>)> {
    let (low, high): (Vec<u16>, Vec<u16>) =
        PORTS.step_by(2).partition(|port| *port <= DOCUMENTED_LAST);
    [low, high]
        .into_iter()
        .find_map(|range| pick_in(&round_from(range, seed), given, tried, &free))
}

/// [`pick`] in one range.
fn pick_in(
    range: &[u16],
    given: &[Given],
    tried: &[u16],
    free: &impl Fn(u16) -> bool,
) -> Option<(u16, Option<i64>)> {
    let open = |port: u16| !tried.contains(&port) && free(port);
    let to = |port: u16| given.iter().filter(move |one| one.port == port);
    let unheld = range
        .iter()
        .copied()
        .find(|port| to(*port).next().is_none() && open(*port));
    if let Some(port) = unheld {
        return Some((port, None));
    }
    let mut idle: Vec<&Given> = given
        .iter()
        .filter(|one| range.contains(&one.port) && !to(one.port).any(|one| one.runs))
        .filter(|one| open(one.port))
        .collect();
    idle.sort_by_key(|one| (one.used, one.port));
    idle.first().map(|one| (one.port, Some(one.task)))
}

/// The pairs of `range`, gone round from the place `seed` gives in it.
fn round_from(mut range: Vec<u16>, seed: u64) -> Vec<u16> {
    let pairs = u64::try_from(range.len()).unwrap_or(u64::MAX).max(1);
    let at = usize::try_from(seed % pairs).unwrap_or_default();
    range.rotate_left(at);
    range
}

/// A place picked at random, for a start tried again: one that lost its port to another
/// starting at the same moment (another Swarmed on other data, which no lock of these keeps
/// apart) would otherwise go for the same next one as that other's next start. Each range is
/// gone round from it by its own number of pairs ([`round_from`]).
pub(super) fn scattered() -> u64 {
    std::collections::hash_map::RandomState::new().hash_one(Instant::now())
}

/// Whether nothing listens on any of the ports of the pair on `port` ([`ports_of`]).
pub(super) fn port_free(port: u16, grpc: bool) -> bool {
    ports_of(port, grpc).all(|port| bound(port).is_ok() && !answers(port))
}

/// A socket bound to `port` of `127.0.0.1`, or why there is none: something else is there.
///
/// It never listens. A process started at that moment, on any thread, inherits it until its own
/// program is loaded: a listener would live on in it, answer the connection tried next
/// ([`answers`]) in place of an emulator, and have a free port count as taken.
fn bound(port: u16) -> std::io::Result<TcpSocket> {
    let socket = TcpSocket::new_v4()?;
    // As std's listener has it: a port whose last connections are still closing is free.
    socket.set_reuseaddr(true)?;
    socket.bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))?;
    Ok(socket)
}

/// The ports a start on the console port `port` takes: that one, the one after it, which `adb`
/// takes, and, for a start with a `grpc`, its gRPC's ([`grpc_port`]).
fn ports_of(port: u16, grpc: bool) -> impl Iterator<Item = u16> {
    [port, port + 1]
        .into_iter()
        .chain(grpc.then(|| grpc_port(port)))
}

/// Whether anything takes a connection on `port` of `[::1]`: where an emulator's gRPC listens
/// when something else holds it on `127.0.0.1`.
pub(super) fn answers_on_ipv6(port: u16) -> bool {
    let address = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), port);
    TcpStream::connect_timeout(&address, KNOCK).is_ok()
}

/// Whether anything takes a connection on `port`, on either loopback address.
fn answers(port: u16) -> bool {
    [
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
    ]
    .into_iter()
    .any(|address| TcpStream::connect_timeout(&SocketAddr::new(address, port), KNOCK).is_ok())
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::net::TcpListener;
    use std::sync::{Mutex, MutexGuard, PoisonError};
    use std::time::UNIX_EPOCH;

    use super::*;

    fn given(task: i64, port: u16, runs: bool, used: Option<u64>) -> Given {
        Given {
            task,
            port,
            runs,
            used: used.map(|seconds| UNIX_EPOCH + Duration::from_secs(seconds)),
        }
    }

    fn low() -> Vec<u16> {
        PORTS
            .step_by(2)
            .filter(|port| *port <= DOCUMENTED_LAST)
            .collect()
    }

    #[test]
    fn a_pair_no_task_is_given_is_taken_first_and_up_to_5584_before_any_above() {
        let free = |_| true;
        assert_eq!(pick(&[], &[], 0, free), Some((5554, None)));
        let mut held = vec![given(1, 5554, true, None), given(2, 5556, false, None)];
        assert_eq!(pick(&held, &[5558], 0, free), Some((5560, None)));
        // Every pair up to 5584 given: an idle task's is taken before one above.
        held = (1..)
            .zip(low())
            .map(|(task, port)| given(task, port, true, None))
            .collect();
        assert_eq!(low().len(), 16);
        assert_eq!(pick(&held, &[], 0, free), Some((5586, None)), "all run");
        held[3].runs = false;
        assert_eq!(pick(&held, &[], 0, free), Some((5560, Some(4))));
        assert_eq!(pick(&held, &[5560], 0, free), Some((5586, None)), "tried");
        let not_5560 = |port| port != 5560;
        assert_eq!(pick(&held, &[], 0, not_5560), Some((5586, None)), "taken");
    }

    #[test]
    fn of_idle_tasks_pairs_the_one_whose_emulator_ran_longest_ago_is_taken() {
        let mut held: Vec<Given> = (1..)
            .zip(low())
            .map(|(task, port)| given(task, port, false, Some(1_000)))
            .collect();
        held[5].used = Some(UNIX_EPOCH + Duration::from_secs(10));
        assert_eq!(pick(&held, &[], 0, |_| true), Some((5564, Some(6))));
        held[9].used = None;
        assert_eq!(
            pick(&held, &[], 0, |_| true),
            Some((5572, Some(10))),
            "one that never ran first"
        );
        // Given to two tasks, one of which runs: the pair is held.
        held[9].port = 5556;
        held[1].runs = true;
        assert_eq!(pick(&held, &[], 0, |_| true), Some((5572, None)));
    }

    #[test]
    fn a_start_tried_again_goes_round_each_range_from_a_scattered_place() {
        let free = |_| true;
        let place = |seed| pick(&[], &[], seed, free).map(|(port, _)| port);
        assert_eq!(place(1), Some(5556));
        assert_eq!(place(16), Some(5554), "round the 16 pairs up to 5584");
        assert_eq!(place(17), Some(5556));
        let only_high = |port| port > DOCUMENTED_LAST;
        let high = PORTS
            .step_by(2)
            .filter(|port| *port > DOCUMENTED_LAST)
            .count();
        let seed = u64::try_from(high).expect("a count") + 2;
        assert_eq!(
            pick(&[], &[], seed, only_high),
            Some((5590, None)),
            "round the pairs above by their own number"
        );
        let scattered: Vec<u64> = (0..20).map(|_| scattered()).collect();
        assert!(scattered.iter().any(|seed| *seed != scattered[0]));
    }

    /// The real ports of the range, for one test at a time to listen on or pick from: one would
    /// find another's listener on the pair it took.
    struct RealPorts {
        /// Locked for as long as it is open: runs of the tests side by side, as in two worktrees,
        /// share the ports too.
        _on_this_computer: File,
        _in_this_run: MutexGuard<'static, ()>,
    }

    static REAL_PORTS: Mutex<()> = Mutex::new(());

    fn real_ports() -> RealPorts {
        let in_this_run = REAL_PORTS.lock().unwrap_or_else(PoisonError::into_inner);
        let path = std::env::temp_dir().join("swarmed-tests-real-ports.lock");
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .expect("opens the lock");
        file.lock().expect("locks");
        RealPorts {
            _on_this_computer: file,
            _in_this_run: in_this_run,
        }
    }

    /// A listener on `address`, on a port that was free.
    fn listening_on(address: IpAddr) -> Option<(u16, TcpListener)> {
        let free = PORTS.step_by(2).filter(|port| port_free(*port, true));
        free.into_iter()
            .find_map(|port| Some((port, TcpListener::bind((address, port)).ok()?)))
    }

    #[test]
    fn a_port_is_not_free_where_anything_listens_on_a_loopback_or_the_wildcard_address() {
        let addresses = [
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            IpAddr::V6(Ipv6Addr::LOCALHOST),
            IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        ];
        let _one_at_a_time = real_ports();
        // A machine without IPv6 has nothing to listen there.
        for (port, listener) in addresses.into_iter().filter_map(listening_on) {
            assert!(!port_free(port, false), "{listener:?}");
        }
    }

    #[test]
    fn a_port_does_not_answer_while_the_look_at_it_holds_it() {
        let _one_at_a_time = real_ports();
        let mut free = PORTS.step_by(2).rev().filter(|port| port_free(*port, true));
        let held = free.find_map(|port| Some((port, bound(port).ok()?)));
        let (port, socket) = held.expect("a free port");
        // As a process holds it that was started during the look and inherited it.
        assert!(!answers(port), "{socket:?}");
    }

    #[test]
    fn a_pair_is_not_free_for_the_panes_start_where_its_grpc_port_is_taken() {
        assert_eq!(grpc_port(5554), 8554);
        assert_eq!(grpc_port(*PORTS.end()), 8682);
        let pane: Vec<u16> = ports_of(5554, true).collect();
        assert_eq!(pane, [5554, 5555, 8554]);
        let window: Vec<u16> = ports_of(5554, false).collect();
        assert_eq!(window, [5554, 5555], "a start in a window asks for no gRPC");

        let _one_at_a_time = real_ports();
        // From the top of the range, away from the pairs emulators on this machine take first,
        // as other tests' stand-ins do while these run.
        let free = PORTS.step_by(2).rev().filter(|port| port_free(*port, true));
        let held = free.into_iter().find_map(|port| {
            Some((
                port,
                TcpListener::bind(("127.0.0.1", grpc_port(port))).ok()?,
            ))
        });
        let (port, listener) = held.expect("a free pair");
        assert!(!port_free(port, true), "{listener:?}");
        assert!(!answers_on_ipv6(grpc_port(port)), "held on 127.0.0.1 alone");
        drop(listener);
        let on_ipv6 = TcpListener::bind(("::1", grpc_port(port)));
        // A machine without IPv6 has nothing to listen there.
        if let Ok(listener) = on_ipv6 {
            assert!(answers_on_ipv6(grpc_port(port)), "{listener:?}");
            assert!(!port_free(port, true));
        }
    }

    #[test]
    fn a_task_is_given_an_idle_tasks_pair_which_that_task_then_has_no_more() {
        let folder = tempfile::tempdir().expect("a folder");
        let paths = records::paths_in(folder.path());
        for (task, port) in (1..).zip(low()) {
            let file = records::port_file(&paths, task);
            records::write_id(&file, &port.to_string()).expect("writes");
        }
        // Every pair up to 5584 given, none running, none ever run: the lowest is taken. Free
        // as far as the test says, never meeting this machine's ports, which other emulators
        // and tests hold.
        let free = |_| true;
        let (port, from) = port_for(&paths, 99, &[], 0, free).expect("a port");
        assert_eq!((port, from), (5554, Some(1)), "says whose it was");
        assert_eq!(records::read_port(&records::port_file(&paths, 1)), None);
        let own = records::read_port(&records::port_file(&paths, 99));
        assert_eq!(own, Some(5554));
        assert_eq!(port_for(&paths, 99, &[], 0, free), Ok((5554, None)), "kept");
        let taken = |port| port != 5554;
        let (port, from) = port_for(&paths, 99, &[], 0, taken).expect("a port");
        assert_eq!(
            (port, from),
            (5556, Some(2)),
            "moved once something else listens on it"
        );
        assert_eq!(
            port_for(&paths, 99, &[5556], 0, free),
            Ok((5554, None)),
            "tried"
        );
    }
}
