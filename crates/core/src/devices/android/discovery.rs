//! Where a task's emulator says its gRPC listens, and the token every call to it needs: its
//! discovery file. What is said here was seen of emulator 37.3 (#716).
//!
//! - **The file.** Started with `-grpc <port> -grpc-use-token`, as Swarmed starts it for the
//!   Device pane alone, the emulator writes `pid_<pid>.ini`: not `pid_<pid>_info.ini`, the
//!   name its `-help-grpc-use-token` gives, which 37.3 does not write. `<pid>` is the process
//!   Swarmed started: the launcher becomes the emulator's process. It holds `key=value` lines:
//!   the emulator's build and version, the AVD's id, name and folder, its console and `adb`
//!   ports, its command line, `grpc.token`, `grpc.allowlist`, and last `grpc.port`. It is
//!   written within a second of the start, as the console first answers, readable by the user
//!   alone (0600) in a folder only the user can open (0700), and goes as the emulator ends by
//!   its console's `kill` or a SIGTERM; a SIGKILL leaves it behind. Started without `-grpc`, as
//!   in a window of its own, or with its gRPC port taken on both loopback addresses, it writes
//!   none.
//! - **One left behind is removed** once Swarmed has ended its emulator and the process is gone
//!   ([`Discovery::forget`]): stopped at last by a SIGKILL, it would otherwise keep the token
//!   of a device that no longer runs. Only the file of that process, and only the owner's.
//! - **Only one written since its process started is read**: one left behind by a killed
//!   emulator names that one's gRPC and token, and its process id comes round again sooner or
//!   later, perhaps to the next emulator, which writes its own over it only once it listens.
//!   The start is the one `ps` gives (`stacks::started_at`), to the second and rounded down,
//!   so a file written by the process itself is never older; the claim and the Device pane
//!   both read through it ([`Discovery::read`]).
//! - **The port it names is taken as its gRPC's**, never compared with the one Swarmed asked
//!   for: the emulator names the port it was started with, even where it fell back to `[::1]`,
//!   which the claim tells by what answers there instead (`android.rs`). The tests rely on
//!   it: the stand-in emulator names another port where a test asks it to
//!   (`fixtures/fake_emulator.py`), the one of a gRPC server of the test's own, and the Device
//!   pane goes there.
//! - **Where.** On macOS `~/Library/Caches/TemporaryItems/avd/running` (seen). On Linux, from
//!   the emulator's help and the tools that read it, not seen: `$XDG_RUNTIME_DIR/avd/running`,
//!   else `/run/user/<uid>/avd/running`, else `~/.android/avd/running`, else
//!   `<temp>/user/<uid>/avd/running`; the first that holds the file is read. Only a file owned
//!   by whoever owns Swarmed's data directory is read, as one in a shared temporary folder
//!   could be another user's. A test names a folder of its own (`Core::set_android_discovery_dir`).
//! - **The token is the user's.** Anyone holding it drives the device. It is never logged,
//!   never in [`Endpoint`]'s `Debug`, never written into Swarmed's files and never handed to an
//!   agent: it is read from the emulator's own file each time it is needed, and dropped after.
//!   A call with a wrong token is refused (`grpc-status` 16) with the token it was sent
//!   repeated in its `grpc-message`, so a refusal's words are never logged either.

use std::fmt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::stacks;

/// Where a running emulator's gRPC listens, on `127.0.0.1`, and the token it asks for.
pub(in crate::devices) struct Endpoint {
    /// The port, the console's plus 3000 as Swarmed starts it.
    pub(in crate::devices) port: u16,
    /// What every call sends as `authorization: Bearer <token>`. Never logged or shown.
    pub(in crate::devices) token: String,
}

impl fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The token is left out: see the module's doc.
        f.debug_struct("Endpoint")
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

/// Where discovery files are looked for, and whose they must be.
#[derive(Debug, Clone)]
pub(in crate::devices) struct Discovery {
    /// The folders, in the order they are looked through.
    pub(super) dirs: Vec<PathBuf>,
    /// The user a file must belong to, if known: whoever owns Swarmed's data directory.
    pub(super) owner: Option<u32>,
}

impl Discovery {
    /// The endpoint the emulator `pid` wrote down in the first of the folders that holds its
    /// discovery file, the owner's, if that file names a gRPC port and a token and was written
    /// since the process started: one older was left by an emulator killed before this one
    /// was given its process id, and names that one's gRPC.
    pub(in crate::devices) fn read(&self, pid: u32) -> Option<Endpoint> {
        let file = self.file_of(pid)?;
        let written = file.metadata().and_then(|meta| meta.modified()).ok()?;
        if written < started(pid)? {
            return None;
        }
        parse(&std::fs::read_to_string(file).ok()?)
    }

    /// Removes the discovery file of the emulator `pid`, whose process is gone, if it left one:
    /// one ended by a SIGKILL does. Only that process's file, and only the owner's.
    pub(in crate::devices) fn forget(&self, pid: u32) {
        if let Some(file) = self.file_of(pid) {
            std::fs::remove_file(file).ok();
        }
    }

    /// The discovery file of the process `pid` in the first of the folders that holds one, if
    /// it is the owner's.
    fn file_of(&self, pid: u32) -> Option<PathBuf> {
        let name = format!("pid_{pid}.ini");
        let owned = |file: &PathBuf| {
            let meta = file.metadata().ok();
            meta.is_some_and(|meta| self.owner.is_none_or(|owner| owner == meta.uid()))
        };
        self.dirs.iter().map(|dir| dir.join(&name)).find(owned)
    }
}

/// When the process `pid` started, if it runs, as `ps` words it (`stacks::started_at`): to
/// the second, rounded down.
fn started(pid: u32) -> Option<SystemTime> {
    started_from(&stacks::started_at(pid)?)
}

/// The time `ps`'s `lstart` words in the C locale and UTC, as `Wed Dec  2 11:38:07 2026`.
fn started_from(words: &str) -> Option<SystemTime> {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let parsed = jiff::fmt::strtime::parse("%a %b %d %H:%M:%S %Y %z", format!("{words} +0000"));
    let seconds = parsed.ok()?.to_timestamp().ok()?.as_second();
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(u64::try_from(seconds).ok()?))
}

/// The owner of `path`, if it can be read.
pub(super) fn owner_of(path: &Path) -> Option<u32> {
    path.metadata().ok().map(|meta| meta.uid())
}

/// What a discovery file says of the gRPC: its port and token, if it names both.
fn parse(written: &str) -> Option<Endpoint> {
    let value = |key: &str| {
        written.lines().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == key).then(|| value.trim())
        })
    };
    let port = value("grpc.port")?.parse().ok().filter(|port| *port > 0)?;
    let token = value("grpc.token").filter(|token| !token.is_empty())?;
    Some(Endpoint {
        port,
        token: token.to_string(),
    })
}

/// Where emulators write their discovery files, in the order they are looked through.
pub(super) fn dirs() -> Vec<PathBuf> {
    let home = std::env::home_dir();
    if cfg!(target_os = "macos") {
        let caches = home.map(|home| home.join("Library").join("Caches"));
        return caches
            .map(|caches| running_in(&caches.join("TemporaryItems")))
            .into_iter()
            .collect();
    }
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    let uid = std::fs::metadata("/proc/self").ok().map(|own| own.uid());
    linux_dirs(
        var("XDG_RUNTIME_DIR"),
        uid,
        home.as_deref(),
        &std::env::temp_dir(),
    )
}

/// Where the emulator writes them on Linux: in `runtime` (`XDG_RUNTIME_DIR`) if it is set, else
/// in the user's runtime folder `/run/user/<uid>`, else in `.android` in `home`, else in a
/// folder of the user's in `temp`.
fn linux_dirs(
    runtime: Option<std::ffi::OsString>,
    uid: Option<u32>,
    home: Option<&Path>,
    temp: &Path,
) -> Vec<PathBuf> {
    let user = uid.map(|uid| uid.to_string());
    let roots = runtime
        .map(PathBuf::from)
        .into_iter()
        .chain(user.as_ref().map(|user| Path::new("/run/user").join(user)));
    let mut dirs: Vec<PathBuf> = roots.map(|root| running_in(&root)).collect();
    dirs.extend(home.map(|home| running_in(&home.join(".android"))));
    dirs.extend(user.map(|user| running_in(&temp.join("user").join(user))));
    dirs
}

fn running_in(root: &Path) -> PathBuf {
    root.join("avd").join("running")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A discovery file as emulator 37.3 writes it, with a made-up token.
    const WRITTEN: &str = "emulator.build=16970787\navd.id=swarmed_1\n\
        emulator.version=37.3.10.0\nport.serial=5554\nport.adb=5555\navd.name=swarmed_1\n\
        avd.dir=/data/devices/1/android/avd/swarmed_1.avd\n\
        cmdline=\"/sdk/emulator/qemu/darwin-aarch64/qemu-system-aarch64-headless\" \"-avd\" \
        \"swarmed_1\"\ngrpc.token=made-up-token-of-a-test\nlauncher.dir=/sdk/emulator\n\
        grpc.allowlist=/sdk/emulator/lib/emulator_access.json\ngrpc.port=8554\n";

    #[test]
    fn a_discovery_file_gives_the_grpc_port_and_token_and_debug_leaves_the_token_out() {
        let endpoint = parse(WRITTEN).expect("names both");
        assert_eq!(endpoint.port, 8554);
        assert_eq!(endpoint.token, "made-up-token-of-a-test");
        let shown = format!("{endpoint:?}");
        assert!(shown.contains("8554"), "{shown}");
        assert!(!shown.contains("made-up"), "{shown}");
        // Written as the gRPC is starting, or without it: no endpoint yet.
        let without_port = WRITTEN.replace("grpc.port=8554\n", "");
        assert!(parse(&without_port).is_none());
        let without_token = WRITTEN.replace("grpc.token=made-up-token-of-a-test\n", "");
        assert!(parse(&without_token).is_none());
        assert!(parse(&WRITTEN.replace("grpc.port=8554", "grpc.port=")).is_none());
        assert!(parse(&WRITTEN.replace("grpc.port=8554", "grpc.port=0")).is_none());
        assert!(parse("").is_none());
    }

    #[test]
    fn the_file_of_the_emulators_own_process_is_read_from_the_first_folder_holding_it() {
        let root = tempfile::tempdir().expect("a folder");
        let (first, second) = (root.path().join("one"), root.path().join("two"));
        std::fs::create_dir_all(&first).expect("makes");
        std::fs::create_dir_all(&second).expect("makes");
        // A process that runs, for its start to be asked: this one.
        let me = std::process::id();
        let file = format!("pid_{me}.ini");
        std::fs::write(second.join(&file), WRITTEN).expect("writes");
        let mut discovery = Discovery {
            dirs: vec![first.clone(), second],
            owner: owner_of(root.path()),
        };
        assert_eq!(discovery.read(me).map(|found| found.port), Some(8554));
        assert!(discovery.read(me + 1).is_none(), "another process's");
        discovery.owner = owner_of(root.path()).map(|own| own + 1);
        assert!(discovery.read(me).is_none(), "another user's");
        discovery.owner = None;
        assert!(
            discovery.read(me).is_some(),
            "anyone's where the owner is not known"
        );
        std::fs::write(first.join(&file), "grpc.port=8556\n").expect("writes");
        assert!(
            discovery.read(me).is_none(),
            "the first that holds it is read"
        );
    }

    #[test]
    fn a_file_older_than_its_process_was_left_by_another_with_its_id_and_is_not_read() {
        let root = tempfile::tempdir().expect("a folder");
        let me = std::process::id();
        let file = root.path().join(format!("pid_{me}.ini"));
        std::fs::write(&file, WRITTEN).expect("writes");
        let discovery = Discovery {
            dirs: vec![root.path().to_path_buf()],
            owner: owner_of(root.path()),
        };
        assert!(discovery.read(me).is_some(), "written since it started");
        let started = started(me).expect("this process runs");
        let opened = std::fs::File::options()
            .write(true)
            .open(&file)
            .expect("opens");
        let before = started - Duration::from_secs(1);
        opened.set_modified(before).expect("dates it");
        assert!(discovery.read(me).is_none(), "left by one killed before");
        opened.set_modified(started).expect("dates it");
        assert!(discovery.read(me).is_some(), "in the second it started");
        assert!(started <= SystemTime::now());
    }

    #[test]
    fn a_file_left_behind_is_removed_only_for_its_own_process_and_only_the_owners() {
        let root = tempfile::tempdir().expect("a folder");
        let (one, two) = (
            root.path().join("pid_41.ini"),
            root.path().join("pid_42.ini"),
        );
        std::fs::write(&one, WRITTEN).expect("writes");
        std::fs::write(&two, WRITTEN).expect("writes");
        let mut discovery = Discovery {
            dirs: vec![root.path().to_path_buf()],
            owner: owner_of(root.path()).map(|own| own + 1),
        };
        discovery.forget(41);
        assert!(one.exists(), "another user's is left");
        discovery.owner = owner_of(root.path());
        discovery.forget(41);
        assert!(!one.exists());
        assert!(two.exists(), "another process's is left");
        discovery.forget(41);
    }

    #[test]
    fn a_start_is_read_from_ps_words_as_utc() {
        let at = |rfc: &str| {
            let seconds = rfc.parse::<jiff::Timestamp>().expect("a time").as_second();
            SystemTime::UNIX_EPOCH
                + Duration::from_secs(u64::try_from(seconds).expect("after 1970"))
        };
        let read = started_from("Wed Dec  2 11:38:07 2026");
        assert_eq!(read, Some(at("2026-12-02T11:38:07Z")));
        let read = started_from("Tue Dec 22 09:05:00 2026\n");
        assert_eq!(read, Some(at("2026-12-22T09:05:00Z")));
        assert_eq!(started_from("22.12.2026 09:05"), None, "other words");
        assert_eq!(started_from(""), None);
    }

    #[test]
    fn on_linux_the_runtime_folder_comes_first_then_the_users_then_android_then_temp() {
        let home = Path::new("/home/a");
        let temp = Path::new("/tmp");
        let all = linux_dirs(Some("/xdg".into()), Some(1000), Some(home), temp);
        assert_eq!(
            all,
            [
                PathBuf::from("/xdg/avd/running"),
                PathBuf::from("/run/user/1000/avd/running"),
                PathBuf::from("/home/a/.android/avd/running"),
                PathBuf::from("/tmp/user/1000/avd/running"),
            ]
        );
        assert_eq!(
            linux_dirs(None, None, Some(home), temp),
            [PathBuf::from("/home/a/.android/avd/running")]
        );
    }

    #[test]
    fn on_macos_they_are_in_the_users_temporary_items() {
        let dirs = dirs();
        let home = std::env::home_dir().expect("a home");
        if cfg!(target_os = "macos") {
            let seen = home.join("Library/Caches/TemporaryItems/avd/running");
            assert_eq!(dirs, [seen]);
        } else {
            let android = home.join(".android/avd/running");
            assert!(dirs.contains(&android), "{dirs:?}");
        }
    }
}
