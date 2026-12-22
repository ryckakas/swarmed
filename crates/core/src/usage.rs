//! What Swarmed takes up: on disk, and in memory and processor time right now.
//!
//! Sizes on disk are read with `du`, and what is running with `ps`: both are on every Mac and
//! every Linux, and asking them is cheaper than carrying a library that does the same.
//!
//! What is running is Swarmed's own process with all it started, and beside it what it keeps
//! written down as running though it may have another parent: an emulator or a browser started
//! by the command line, which goes on under `launchd` once the command ends, or found again
//! after a restart; and each task's simulator, which runs under a `launchd_sim` of its own,
//! started by the system for whoever booted it. That one is found by its command, which names
//! the simulator's UDID (by the simulator's folder, `.../Devices/<UDID>/`, which its
//! bootstrap's path is in; read off no Xcode yet). A process met twice is counted once.
//!
//! A few folders are measured at a time ([`MEASURED_AT_ONCE`]), in the whole process. Dozens of
//! `du` at once, over large builds on one disk, share it until all of them end at about the
//! same late moment, past any limit on one, and nearly nothing was measured: dozens of tasks
//! put away, with hundreds of gigabytes between them, were counted as a fraction of that. A
//! folder that two ask for at once, as the storage overview and the clean-up do as they open
//! together, is measured once for both. A `du` that runs out of time is stopped.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use tokio::process::Command;
use tokio::sync::{OnceCell, Semaphore};
use tokio::task::JoinHandle;

use crate::error::Result;
use crate::store::Task;
use crate::tasks::REMOVED;
use crate::{Core, lock};

/// How long one folder's size is waited for once it is being measured. A worktree with a
/// large build can take a while.
pub(crate) const SIZE_TIMEOUT: Duration = Duration::from_secs(60);

/// How many folders are measured at once in this process.
const MEASURED_AT_ONCE: usize = 8;

/// What Swarmed takes up, as of when it was asked.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Usage {
    /// The database with everything written beside it, in bytes.
    pub database_bytes: u64,
    /// How many session events the database holds: nearly all of its size.
    pub events: u64,
    /// The user's notes, in bytes.
    pub notes_bytes: u64,
    /// The images kept for sessions, in bytes: pasted into messages, and returned by tools;
    /// with those pasted for schedules into a new task, kept until their run.
    pub images_bytes: u64,
    /// The checkpoints of every task's turns, in bytes: what of the worktrees' files their
    /// repositories have not got.
    pub checkpoints_bytes: u64,
    /// The tasks' browsers, in bytes: their profiles, what their pages downloaded, and their
    /// caches, also where Chrome keeps those apart (`Paths::browser_caches_root`).
    pub browsers_bytes: u64,
    /// The tasks' devices, in bytes: each task's folder (its Android virtual device, with what
    /// its emulator keeps and wrote, and which simulator is its own), and the data of each
    /// task's simulator, which the default device set keeps outside it
    /// (`~/Library/Developer/CoreSimulator/Devices/<udid>`, `devices.rs`).
    pub devices_bytes: u64,
    /// The built-in repolore's home, in bytes: its configuration, index and model.
    pub repolore_bytes: u64,
    /// Every task's worktree that is not removed, put away or not, largest first.
    pub worktrees: Vec<WorktreeUsage>,
    /// Removed tasks' worktrees that are not deleted yet, or could not be, in bytes.
    pub removed_bytes: u64,
    /// Swarmed's own process with everything it started (agents, their tools, terminals),
    /// with the tasks' devices and browsers that run, whoever started them.
    pub running: ProcessUsage,
    /// The share of that taken by each session whose agent is running.
    pub sessions: Vec<SessionUsage>,
}

/// One task's worktree on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorktreeUsage {
    /// The task's project.
    pub project: String,
    /// The task.
    pub task: String,
    /// Where the worktree is.
    pub path: PathBuf,
    /// Its size in bytes, or `None` if it could not be measured in time. For a group's task,
    /// what its folder holds beside its members' worktrees, which are listed with their
    /// repositories' tasks.
    pub bytes: Option<u64>,
    /// Whether its task is put away (`put_away.rs`): the clean-up lists it, to be removed.
    pub put_away: bool,
}

/// What a group of processes takes right now.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct ProcessUsage {
    /// How many processes are in the group.
    pub processes: usize,
    /// The memory they hold, in bytes.
    pub memory_bytes: u64,
    /// The processor time they are using, in percent of one core.
    pub cpu_percent: f64,
}

/// What one session's agent, with everything it started, takes right now.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionUsage {
    /// The session.
    pub session_id: i64,
    /// Its title.
    pub title: String,
    /// What its agent and the agent's own processes take.
    #[serde(flatten)]
    pub usage: ProcessUsage,
}

/// One line of `ps`: a process, its parent, its memory in kilobytes and its processor share.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Process {
    pid: u32,
    parent: u32,
    memory_kb: u64,
    cpu: f64,
}

fn parse_processes(listing: &str) -> Vec<Process> {
    let process = |line: &str| {
        let mut fields = line.split_whitespace();
        Some(Process {
            pid: fields.next()?.parse().ok()?,
            parent: fields.next()?.parse().ok()?,
            memory_kb: fields.next()?.parse().ok()?,
            // Some locales write the fraction with a comma.
            cpu: fields.next()?.replace(',', ".").parse().ok()?,
        })
    };
    listing.lines().filter_map(process).collect()
}

/// What `root` and every process started from it take together. Nothing, if `root` is not
/// among `processes`.
fn tree_usage(processes: &[Process], root: u32) -> ProcessUsage {
    trees_usage(processes, &[root])
}

/// What `roots` and every process started from them take together, each process counted once
/// however many of them it is under. A root not among `processes` takes nothing.
fn trees_usage(processes: &[Process], roots: &[u32]) -> ProcessUsage {
    let mut usage = ProcessUsage::default();
    let mut waiting = roots.to_vec();
    let mut seen = Vec::new();
    while let Some(pid) = waiting.pop() {
        let Some(process) = processes.iter().find(|process| process.pid == pid) else {
            continue;
        };
        // A parent that was reused as a child's id must not send this round in circles.
        if seen.contains(&pid) {
            continue;
        }
        seen.push(pid);
        usage.processes += 1;
        usage.memory_bytes += process.memory_kb * 1024;
        usage.cpu_percent += process.cpu;
        let children = processes.iter().filter(|child| child.parent == pid);
        waiting.extend(children.map(|child| child.pid));
    }
    usage
}

/// The `launchd_sim` of each simulator in `udids`, from what `ps -A -ww -o pid=,command=`
/// listed: the one whose command names the simulator's UDID.
fn simulator_roots(listing: &str, udids: &[String]) -> Vec<u32> {
    let launchd_sims: Vec<(u32, &str)> = listing
        .lines()
        .filter_map(pid_and_command)
        .filter(|(_, command)| command.contains("launchd_sim"))
        .collect();
    let of = |udid: &String| {
        let found = launchd_sims
            .iter()
            .find(|(_, command)| command.contains(udid.as_str()));
        found.map(|(pid, _)| *pid)
    };
    udids.iter().filter_map(of).collect()
}

/// A line of `ps -o pid=,command=`: the process, and its command.
fn pid_and_command(line: &str) -> Option<(u32, &str)> {
    let (pid, command) = line.trim().split_once(char::is_whitespace)?;
    Some((pid.parse().ok()?, command))
}

/// Every process by its id with its command, as one long line each: only asked for where a
/// task has a simulator.
async fn commands() -> String {
    let listing = Command::new("ps")
        .args(["-A", "-ww", "-o", "pid=,command="])
        .output()
        .await;
    listing.map_or_else(
        |_| String::new(),
        |output| String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

async fn processes() -> Vec<Process> {
    let listing = Command::new("ps")
        .args(["-axo", "pid=,ppid=,rss=,%cpu="])
        .output()
        .await;
    listing.map_or_else(
        |_| Vec::new(),
        |output| parse_processes(&String::from_utf8_lossy(&output.stdout)),
    )
}

/// The size of everything under `path`, or `None` if it is not there or took too long. Waits
/// for its turn among [`MEASURED_AT_ONCE`], and shares a measurement of the same folder that
/// is under way.
pub(crate) async fn folder_bytes(path: &Path) -> Option<u64> {
    folder_bytes_within(path, SIZE_TIMEOUT).await
}

/// [`folder_bytes`], with `du` given `limit` once it runs. A measurement of the folder that is
/// under way already is shared, whatever its own limit.
pub(crate) async fn folder_bytes_within(path: &Path, limit: Duration) -> Option<u64> {
    let shared = measurement_of(path);
    let bytes = *shared.get_or_init(|| measure(path, limit)).await;
    measured(path, &shared);
    bytes
}

/// One folder's size, as it is being measured for whoever asks meanwhile.
type Measurement = Arc<OnceCell<Option<u64>>>;

/// The folders being measured now, each with its measurement.
fn measurements() -> &'static Mutex<HashMap<PathBuf, Measurement>> {
    static MEASURING: OnceLock<Mutex<HashMap<PathBuf, Measurement>>> = OnceLock::new();
    MEASURING.get_or_init(Mutex::default)
}

/// The measurement of `path` under way, or a new one.
fn measurement_of(path: &Path) -> Measurement {
    let mut measuring = lock(measurements());
    Arc::clone(measuring.entry(path.to_path_buf()).or_default())
}

/// Forgets the measurement of `path` once it is over, so that the next asking measures again.
/// One that took its place meanwhile stays.
fn measured(path: &Path, measurement: &Measurement) {
    let mut measuring = lock(measurements());
    if measuring
        .get(path)
        .is_some_and(|now| Arc::ptr_eq(now, measurement))
    {
        measuring.remove(path);
    }
}

/// Measures `path` with `du` once its turn comes, for `limit` at most; `du` is stopped if it
/// takes longer.
async fn measure(path: &Path, limit: Duration) -> Option<u64> {
    static TURNS: Semaphore = Semaphore::const_new(MEASURED_AT_ONCE);
    let _turn = TURNS.acquire().await.ok()?;
    let measuring = Command::new("du")
        .arg("-sk")
        .arg(path)
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(limit, measuring).await.ok()?.ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let kilobytes: u64 = text.split_whitespace().next()?.parse().ok()?;
    Some(kilobytes * 1024)
}

/// [`folder_bytes`] for a path of its own, to measure on a task of its own.
async fn owned_folder_bytes(path: PathBuf) -> Option<u64> {
    folder_bytes(&path).await
}

/// What a group task's `folder` takes up beside its members' worktrees `members`, each of
/// which is measured as its own task's: everything else in it, each measured in turn. `None`
/// for a folder that is not there, or a part of it not measured in time.
async fn bytes_beside(folder: PathBuf, members: Vec<PathBuf>) -> Option<u64> {
    let entries = std::fs::read_dir(&folder).ok()?;
    let beside: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| !members.contains(path))
        .collect();
    let mut bytes = 0;
    for path in &beside {
        bytes += folder_bytes(path).await?;
    }
    Some(bytes)
}

/// What the folders take up together, each measured in turn: one that is not there, or not
/// measured in time, counts nothing.
async fn total_bytes(folders: &[PathBuf]) -> u64 {
    let mut bytes = 0;
    for folder in folders {
        bytes += folder_bytes(folder).await.unwrap_or(0);
    }
    bytes
}

/// The processes of the browsers written down in `records` as running, of any task.
fn browser_pids(records: &Path) -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir(records) else {
        return vec![];
    };
    let browsers = entries.flatten().map(|entry| entry.path());
    let written = browsers.filter(|path| path.extension().is_some_and(|ending| ending == "pid"));
    written
        .filter_map(|path| crate::browser::process::kept(&path))
        .collect()
}

/// The size of the file at `path`; nothing if it is not there.
fn file_bytes(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |file| file.len())
}

impl Core {
    /// What Swarmed takes up on disk and what it is using right now. Measuring the worktrees
    /// reads through them, a few at a time, so with many large builds this can take minutes.
    pub async fn usage(&self) -> Result<Usage> {
        let database = self.paths.db_file();
        let beside = |suffix: &str| PathBuf::from(format!("{}{suffix}", database.display()));
        let database_bytes =
            file_bytes(&database) + file_bytes(&beside("-wal")) + file_bytes(&beside("-shm"));
        let events = self.store().event_count()?;
        let notes = self.paths.data_dir.join("notes");
        let checkpoints = self.paths.checkpoints_root();
        let images = [self.paths.attachments_root(), self.paths.schedules_root()];
        let mut browsers = vec![self.paths.browsers_root()];
        browsers.extend(self.paths.browser_caches_root());
        let devices = self.paths.devices_folders();
        let repolore = self.paths.repolore_home();
        let kept = async {
            tokio::join!(
                folder_bytes(&notes),
                total_bytes(&images),
                folder_bytes(&checkpoints),
                total_bytes(&browsers),
                total_bytes(&devices),
                folder_bytes(&repolore)
            )
        };
        let (kept, worktrees, removed_bytes, processes, roots) = tokio::join!(
            kept,
            self.worktree_sizes(),
            self.removed_bytes(),
            processes(),
            self.running_roots()
        );
        let (notes_bytes, images_bytes, checkpoints_bytes, browsers_bytes, devices_bytes, repolore) =
            kept;
        Ok(Usage {
            database_bytes,
            events,
            notes_bytes: notes_bytes.unwrap_or(0),
            images_bytes,
            checkpoints_bytes: checkpoints_bytes.unwrap_or(0),
            browsers_bytes,
            devices_bytes,
            repolore_bytes: repolore.unwrap_or(0),
            worktrees: worktrees?,
            removed_bytes,
            running: trees_usage(&processes, &roots),
            sessions: self.session_usage(&processes)?,
        })
    }

    /// Every task's worktree that is not removed, with its size, largest first: all asked for
    /// at once, and measured a few at a time (`folder_bytes`). A group's task is measured
    /// without its members' worktrees in its folder, each listed with its own repository's
    /// tasks: nothing is counted twice.
    async fn worktree_sizes(&self) -> Result<Vec<WorktreeUsage>> {
        let mut tasks = Vec::new();
        for project in self.projects()? {
            let own = self.tasks(&project.name, false)?;
            tasks.extend(own.into_iter().map(|task| (project.name.clone(), task)));
        }
        let mut measuring = Vec::with_capacity(tasks.len());
        for (project, task) in tasks {
            let size = self.worktree_measured(&task)?;
            measuring.push((project, task, size));
        }
        let mut worktrees = Vec::new();
        for (project, task, size) in measuring {
            worktrees.push(WorktreeUsage {
                project,
                task: task.name,
                path: task.worktree_path,
                bytes: size.await.ok().flatten(),
                put_away: task.done_at.is_some(),
            });
        }
        worktrees.sort_by_key(|worktree| std::cmp::Reverse(worktree.bytes));
        Ok(worktrees)
    }

    /// `task`'s worktree being measured: for a group's task, what its folder holds beside its
    /// members' worktrees, which are measured as their own tasks'.
    fn worktree_measured(&self, task: &Task) -> Result<JoinHandle<Option<u64>>> {
        let path = task.worktree_path.clone();
        let members = self.members_of(task)?;
        if members.is_empty() {
            return Ok(tokio::spawn(owned_folder_bytes(path)));
        }
        let worktrees = members.into_iter().map(|(_, member)| member.worktree_path);
        Ok(tokio::spawn(bytes_beside(path, worktrees.collect())))
    }

    /// The size of what removals moved aside, in every project, and is still there. Each thing
    /// left is measured, not the folder holding them: an empty folder takes a block of its own
    /// on some file systems (4 KB on ext4), and would be counted for good once all is deleted.
    async fn removed_bytes(&self) -> u64 {
        let Ok(projects) = std::fs::read_dir(&self.paths.worktrees_root) else {
            return 0;
        };
        let left: Vec<PathBuf> = projects
            .flatten()
            .filter_map(|project| std::fs::read_dir(project.path().join(REMOVED)).ok())
            .flat_map(|entries| entries.flatten().map(|entry| entry.path()))
            .collect();
        total_bytes(&left).await
    }

    /// Where what Swarmed runs is: its own process, then the emulators and browsers written
    /// down as running, and each task's simulator's `launchd_sim` (the module's doc says why).
    async fn running_roots(&self) -> Vec<u32> {
        let data = &self.paths.data_dir;
        let mut roots = vec![std::process::id()];
        roots.extend(crate::devices::emulator_pids(data));
        roots.extend(browser_pids(&crate::browser::records(data)));
        let udids: Vec<String> = crate::devices::simulators_named(&self.paths)
            .into_iter()
            .map(|(_, udid)| udid)
            .collect();
        if !udids.is_empty() {
            roots.extend(simulator_roots(&commands().await, &udids));
        }
        roots
    }

    /// What each running session's agent takes, the hungriest for memory first.
    fn session_usage(&self, processes: &[Process]) -> Result<Vec<SessionUsage>> {
        let running = self.running_sessions();
        let pids = lock(&self.live.pids).clone();
        let mut sessions = Vec::new();
        for (session_id, pid) in pids.into_iter().filter(|(id, _)| running.contains(id)) {
            sessions.push(SessionUsage {
                session_id,
                title: self.session(session_id)?.title,
                usage: tree_usage(processes, pid),
            });
        }
        sessions.sort_by_key(|session| std::cmp::Reverse(session.usage.memory_bytes));
        Ok(sessions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = "    1     0   9000   0.0\n  100     1  20000   1.5\n  101   100  \
                           30000  12,5\n  102   101   1000   0.0\n  200     1  50000   3.0\n\
                           garbage line\n";

    #[test]
    fn a_process_listing_is_read_whatever_its_spacing_and_decimal_mark() {
        let processes = parse_processes(LISTING);
        assert_eq!(processes.len(), 5);
        assert_eq!(processes[2].pid, 101);
        assert!((processes[2].cpu - 12.5).abs() < f64::EPSILON);
    }

    #[test]
    fn a_process_is_counted_with_everything_started_from_it() {
        let processes = parse_processes(LISTING);
        let app = tree_usage(&processes, 100);
        assert_eq!(app.processes, 3);
        assert_eq!(app.memory_bytes, 51_000 * 1024);
        assert!((app.cpu_percent - 14.0).abs() < 1e-9);
        // Its neighbour is not part of it, and a process that is gone takes nothing.
        assert_eq!(tree_usage(&processes, 200).processes, 1);
        assert_eq!(tree_usage(&processes, 999), ProcessUsage::default());
    }

    #[test]
    fn processes_under_several_roots_are_counted_once() {
        let processes = parse_processes(LISTING);
        // 101 is under 100 already, and 999 is gone.
        let both = trees_usage(&processes, &[100, 101, 200, 999]);
        assert_eq!(both.processes, 4);
        assert_eq!(both.memory_bytes, 101_000 * 1024);
    }

    #[test]
    fn a_simulators_launchd_sim_is_found_by_its_udid() {
        let udid = "1A2B3C4D-0000-4E5F-8A9B-0123456789AB";
        let listing = format!(
            "  310 /Library/Developer/PrivateFrameworks/CoreSimulator.framework/Resources/bin/\
             launchd_sim /Users/a/Library/Developer/CoreSimulator/Devices/{udid}/data/var/run/\
             launchd_bootstrap.plist\n  311 /usr/bin/vim {udid}.txt\n  312 \
             /Library/Developer/PrivateFrameworks/CoreSimulator.framework/Resources/bin/\
             launchd_sim /Users/a/Library/Developer/CoreSimulator/Devices/OTHER/x.plist\n"
        );
        let udids = [udid.to_string(), "NOT-BOOTED".to_string()];
        assert_eq!(simulator_roots(&listing, &udids), [310]);
        assert_eq!(simulator_roots("", &udids), Vec::<u32>::new());
    }

    #[test]
    fn the_browsers_written_down_are_the_processes_they_still_are() {
        let dir = tempfile::tempdir().expect("temp dir");
        crate::browser::process::keep(&dir.path().join("7.pid"), std::process::id());
        std::fs::write(
            dir.path().join("8.pid"),
            "999999\nMon Jan  1 00:00:00 2001\n",
        )
        .expect("writes");
        std::fs::write(dir.path().join("notes"), "1\n").expect("writes");
        assert_eq!(browser_pids(dir.path()), [std::process::id()]);
        assert_eq!(browser_pids(&dir.path().join("none")), Vec::<u32>::new());
    }

    #[tokio::test]
    async fn a_folders_size_is_measured_and_a_missing_one_is_not() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join("file"), vec![0_u8; 300_000]).expect("writes");
        let bytes = folder_bytes(dir.path()).await.expect("measures");
        assert!(bytes >= 300_000, "{bytes}");
        assert_eq!(folder_bytes(&dir.path().join("nothing")).await, None);
    }

    #[tokio::test]
    async fn a_folder_not_measured_in_time_has_no_size() {
        // A folder `du` cannot read through within the first tick of the clock, on any system.
        assert_eq!(
            folder_bytes_within(Path::new("/usr"), Duration::ZERO).await,
            None
        );
    }

    #[test]
    fn one_measurement_of_a_folder_is_shared_until_it_is_over() {
        let dir = tempfile::tempdir().expect("temp dir");
        let first = measurement_of(dir.path());
        let meanwhile = measurement_of(dir.path());
        assert!(Arc::ptr_eq(&first, &meanwhile));
        measured(dir.path(), &first);
        assert!(!Arc::ptr_eq(&first, &measurement_of(dir.path())));
    }
}
