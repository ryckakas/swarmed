//! Clean-up: tasks put away, what removed tasks left behind, and the snapshots, listed and
//! deleted on request.
//!
//! Nine kinds of thing are listed:
//! - tasks put away (`put_away.rs`), which are removed as the user's forced Remove… with the
//!   branch removes them, and as `Settings::put_away_remove_days` does some days later: their
//!   worktree, browser, devices and checkpoints go, and their branch where nothing on it would
//!   be lost.
//!   One that work goes on in, as that setting counts it, or that a pin keeps (`pinned.rs`), is
//!   not listed;
//! - removed tasks' worktrees that are not deleted yet, in each project's [`REMOVED`] folder;
//! - the branches of removed tasks that Swarmed made for them and that are still there;
//! - stale worktrees: folders beside the tasks' own that no task owns, and git's records of
//!   worktrees whose folder is gone;
//! - snapshots, one per environment;
//! - the checkpoints of tasks that are gone, which their removal did not delete;
//! - the browsers of tasks that are gone: each one item, its profile's folder and its cache
//!   where Chrome keeps that apart (`Paths::browser_folders`), found by either;
//! - the devices of tasks that are gone (`devices.rs`): each one item, the task's folder with
//!   its Android virtual device, measured with its simulator's data in the default device set
//!   (`Paths::devices_kept`), found by its folder, which names the simulator. Deleting it stops
//!   them, deletes the simulator with `simctl delete`, then the folder, as a removal does; a
//!   removal whose `simctl delete` failed kept the folder for this;
//! - the images pasted for schedules that are gone (`Paths::schedule_images`): removing a
//!   schedule deletes its folder, but deleting its repository deletes the row alone.
//!
//! A group's task (`groups.rs`) is listed as one task put away, and its members are not listed
//! apart: they go with it. Its folder holds their worktrees, so its size covers theirs, and
//! what any of them would lose, or anything in the folder beside them, is what it would.
//! What removals left of a group's tasks is in the group's own [`REMOVED`] folder; its tasks'
//! folders, and its members' worktrees in them, are owned as any task's worktree is, also while
//! they are being made, so a group's task removed leaves nothing called stale.
//!
//! Nothing of a task that is not put away, no remote branch, no branch Swarmed did not make and
//! no repository's own checkout is ever listed. What would lose work found nowhere else is
//! listed as at risk, and deleted only when it is named on its own. Deleting lists again
//! first, and deletes only what is still listed: much can change while the user reads.
//!
//! One clean-up runs at a time in a process, and a second is refused while it does: two
//! removing tasks put away at once would tear down the same task twice, and race on `git
//! worktree prune`. How it goes is kept in [`CleanupRun`] and published as
//! [`AgentEvent::Cleanup`] as it begins, before and after each thing it deletes, and as it
//! ends, so a window shows it wherever it is looked at, and after the dialog that started it
//! was closed; [`Core::cleanup_run`] says the same to a window that opens meanwhile. The last
//! one stays, ended, until the next begins.
//!
//! Sizes are measured with `du` (`usage::folder_bytes`), a few folders at a time. A folder
//! that is there and could not be measured in time makes its item's size unknown, said as
//! [`CleanupItem::unmeasured`], never counted as nothing; one that is not there counts nothing.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::agent::AgentEvent;
use crate::error::{Error, Result};
use crate::paths::Paths;
use crate::put_away::DoneWhy;
use crate::setups::now_millis;
use crate::snapshots::SnapshotFolders;
use crate::store::{Project, RemovedBranch, Task};
use crate::tasks::REMOVED;
use crate::usage::{SIZE_TIMEOUT, folder_bytes_within};
use crate::{Core, git, lock};

/// A kind of thing a clean-up deletes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CleanupKind {
    /// Tasks put away, removed with their branch.
    PutAway,
    /// Removed tasks' worktrees that are not deleted yet, or could not be.
    Removed,
    /// Branches Swarmed made for tasks that are removed, kept when they were.
    Branches,
    /// Folders beside the tasks' worktrees that no task owns, and git's records of worktrees
    /// whose folder is gone.
    Stale,
    /// Snapshots: what new tasks of each environment start from.
    Snapshots,
    /// The checkpoints of tasks that are gone: their turns' trees (`checkpoints.rs`).
    Checkpoints,
    /// The browsers of tasks that are gone: their Chrome's profile and cache (`browser.rs`).
    Browsers,
    /// The devices of tasks that are gone: their simulator and their Android virtual device
    /// (`devices.rs`).
    Devices,
    /// The images pasted for schedules that are gone, kept for a new task they were to start
    /// (`schedules.rs`).
    ScheduleImages,
}

impl CleanupKind {
    /// Every kind, in the order they are shown.
    pub const ALL: [Self; 9] = [
        Self::PutAway,
        Self::Removed,
        Self::Branches,
        Self::Stale,
        Self::Snapshots,
        Self::Checkpoints,
        Self::Browsers,
        Self::Devices,
        Self::ScheduleImages,
    ];
}

/// One thing a clean-up can delete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CleanupItem {
    /// What names it to [`Core::cleanup_clean`]: unique within its kind.
    pub key: String,
    /// The project it belongs to.
    pub project: String,
    /// What it is: a folder's path, a branch, or an environment.
    pub name: String,
    /// The task it was, or for a snapshot the task it was taken from, where known.
    pub task: Option<String>,
    /// Why it is there, or what deleting it would lose, in words.
    pub reason: String,
    /// What it takes up on disk, if it is on disk and could be measured.
    pub bytes: Option<u64>,
    /// Since when it is there, in seconds since 1970, where known: when its task was removed,
    /// when a folder last changed, when a snapshot was taken.
    pub since: Option<u64>,
    /// Whether deleting it would lose work found nowhere else, or work that could not be
    /// checked. Such an item is deleted only when it is named on its own.
    pub at_risk: bool,
    /// Whether it is on disk but could not be measured in time: its size is not known, and
    /// `bytes` is `None`.
    pub unmeasured: bool,
    /// Where it is on disk, for a folder or a record of one.
    #[serde(skip)]
    path: Option<PathBuf>,
    /// Whether it is only git's record of a worktree, whose folder was gone when it was listed:
    /// no folder is ever deleted for one.
    #[serde(skip)]
    record: bool,
    /// For a task put away, its id: the task is read again by it just before it is removed.
    #[serde(skip)]
    task_id: Option<i64>,
}

/// What can be cleaned up, kind by kind, as of when it was asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cleanup {
    /// Tasks put away.
    pub put_away: Vec<CleanupItem>,
    /// Removed tasks' worktrees that are not deleted yet.
    pub removed: Vec<CleanupItem>,
    /// Branches of removed tasks.
    pub branches: Vec<CleanupItem>,
    /// Stale worktrees: folders no task owns, and records whose folder is gone.
    pub stale: Vec<CleanupItem>,
    /// Snapshots.
    pub snapshots: Vec<CleanupItem>,
    /// Checkpoints of tasks that are gone.
    pub checkpoints: Vec<CleanupItem>,
    /// Browsers of tasks that are gone.
    pub browsers: Vec<CleanupItem>,
    /// Devices of tasks that are gone.
    pub devices: Vec<CleanupItem>,
    /// Images pasted for schedules that are gone.
    pub schedule_images: Vec<CleanupItem>,
}

/// Something a clean-up was asked to delete and did not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotCleaned {
    /// Its key.
    pub key: String,
    /// What it is, as it was listed; the key itself when it is no longer listed.
    pub name: String,
    /// Why it is still there.
    pub reason: String,
}

/// What a clean-up did.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Cleaned {
    /// The keys of what was deleted.
    pub deleted: Vec<String>,
    /// What was not, each with why.
    pub kept: Vec<NotCleaned>,
    /// What did not go as set up on the way, each to be said: for a task put away, what its
    /// removal passed over or kept, such as its branch.
    pub notes: Vec<String>,
}

impl Cleaned {
    /// Notes what deleting `item` came to: deleted, with what is to be said of it, or kept,
    /// with why.
    fn took(&mut self, item: &CleanupItem, done: std::result::Result<Vec<String>, String>) {
        match done {
            Ok(notes) => {
                self.deleted.push(item.key.clone());
                self.notes.extend(notes);
            }
            Err(reason) => self.kept.push(NotCleaned {
                key: item.key.clone(),
                name: item.name.clone(),
                reason,
            }),
        }
    }
}

/// How a clean-up goes, or how it ended: what [`AgentEvent::Cleanup`] carries, and
/// [`Core::cleanup_run`] answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanupRun {
    /// The kind it cleans up.
    pub kind: CleanupKind,
    /// When it began, in milliseconds since 1970: it tells one run from the next.
    pub began: u64,
    /// How many things it deletes one after another: those asked for that were still listed
    /// when it listed again. Nought until it has.
    pub total: usize,
    /// How many of those it is done with, deleted or kept.
    pub finished: usize,
    /// The key of what it deletes now, while it does.
    pub current: Option<String>,
    /// What it did so far; once it has ended, everything it did.
    pub cleaned: Cleaned,
    /// Whether it is over.
    pub ended: bool,
    /// Why it ended before it was done, if it did: what was to be deleted could not be listed
    /// again, or what ran it was cut short.
    pub failed: Option<String>,
}

/// The clean-up under way in this process. Each change is kept and published as one, under
/// the lock, so that what a window hears comes in the order it happened. Dropped before it
/// ended, as when what awaited it was cut short, it ends, saying so: none other could ever
/// begin otherwise.
struct Running<'a> {
    core: &'a Core,
}

impl Running<'_> {
    /// Changes the run under way, and says so.
    fn change(&self, change: impl FnOnce(&mut CleanupRun)) {
        let mut cleaning = lock(&self.core.cleaning);
        let Some(run) = cleaning.as_mut() else {
            return;
        };
        change(run);
        let run = run.clone();
        self.core.live.publish_apart(AgentEvent::Cleanup { run });
    }

    /// Says what the run deletes now.
    fn on(&self, item: &CleanupItem) {
        self.change(|run| run.current = Some(item.key.clone()));
    }

    /// Notes what deleting `item` came to, and that the run is done with it.
    fn took(&self, item: &CleanupItem, done: std::result::Result<Vec<String>, String>) {
        self.change(|run| {
            run.cleaned.took(item, done);
            run.finished += 1;
            run.current = None;
        });
    }

    /// Ends the run, with why it stopped short if it did, and returns what it did.
    fn end(self, failed: Option<String>) -> Cleaned {
        let mut cleaned = Cleaned::default();
        self.change(|run| {
            run.ended = true;
            run.current = None;
            run.failed = failed;
            cleaned = run.cleaned.clone();
        });
        cleaned
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let ended = lock(&self.core.cleaning)
            .as_ref()
            .is_none_or(|run| run.ended);
        if !ended {
            self.change(cut_short);
        }
    }
}

/// Ends a run that what ran it gave up on before it was done.
fn cut_short(run: &mut CleanupRun) {
    run.ended = true;
    run.current = None;
    run.failed = Some("what ran it was cut short".to_string());
}

impl Core {
    /// What can be cleaned up, every kind of it. Measures folders, a few at a time, and asks
    /// git, so with many large worktrees this can take minutes.
    pub async fn cleanup(&self) -> Result<Cleanup> {
        // Each kind's listing on the heap: side by side in one future, they would make it too
        // large for the stack of whatever awaits it.
        let items = |kind| Box::pin(self.cleanup_items(kind));
        let listed = tokio::join!(
            items(CleanupKind::PutAway),
            items(CleanupKind::Removed),
            items(CleanupKind::Branches),
            items(CleanupKind::Stale),
            items(CleanupKind::Snapshots),
            items(CleanupKind::Checkpoints),
            items(CleanupKind::Browsers),
            items(CleanupKind::Devices),
            items(CleanupKind::ScheduleImages),
        );
        let (put_away, removed, branches, stale, snapshots, checkpoints, browsers, devices, images) =
            listed;
        Ok(Cleanup {
            put_away: put_away?,
            removed: removed?,
            branches: branches?,
            stale: stale?,
            snapshots: snapshots?,
            checkpoints: checkpoints?,
            browsers: browsers?,
            devices: devices?,
            schedule_images: images?,
        })
    }

    /// What of one kind can be cleaned up, with sizes.
    pub async fn cleanup_items(&self, kind: CleanupKind) -> Result<Vec<CleanupItem>> {
        let items = self.listed(kind).await?;
        Ok(with_sizes(items, SIZE_TIMEOUT).await)
    }

    /// Deletes things of one kind: those `keys` name, at risk or not, or without `keys` every
    /// one that is not at risk. What is deleted is listed again first, and only what is still
    /// listed goes; the rest is returned with why, as is what could not be deleted.
    ///
    /// A caller that showed the user a list says in `shown_at_risk` which of `keys` it showed
    /// as at risk. What is at risk now and was not shown so is kept: the list may be old, and
    /// the user agreed to lose nothing by it. Without it, naming a key is agreeing.
    ///
    /// Refused with [`Error::CleanupRunning`] while another clean-up runs in this process. How
    /// it goes is published as it goes ([`CleanupRun`]).
    pub async fn cleanup_clean(
        &self,
        kind: CleanupKind,
        keys: Option<&[String]>,
        shown_at_risk: Option<&[String]>,
    ) -> Result<Cleaned> {
        let running = self.cleanup_begin(kind)?;
        let listed = match self.listed(kind).await {
            Ok(listed) => listed,
            Err(error) => {
                running.end(Some(format!("it could not list them again: {error}")));
                return Err(error);
            }
        };
        let items: Vec<CleanupItem> = listed.into_iter().map(|(item, _)| item).collect();
        let (chosen, kept) = choose(&items, keys, shown_at_risk);
        running.change(|run| {
            run.total = chosen.len();
            run.cleaned.kept = kept;
        });
        for item in chosen {
            running.on(item);
            running.took(item, self.clean_one(kind, item).await);
        }
        Ok(running.end(None))
    }

    /// The clean-up under way in this process, or the last one it ran: how far it came, and
    /// what it did. `None` before the first.
    pub fn cleanup_run(&self) -> Option<CleanupRun> {
        lock(&self.cleaning).clone()
    }

    /// Begins a clean-up of `kind`, and says so; refused while one runs.
    fn cleanup_begin(&self, kind: CleanupKind) -> Result<Running<'_>> {
        let mut cleaning = lock(&self.cleaning);
        if cleaning.as_ref().is_some_and(|run| !run.ended) {
            return Err(Error::CleanupRunning);
        }
        let run = CleanupRun {
            kind,
            began: now_millis(),
            total: 0,
            finished: 0,
            current: None,
            cleaned: Cleaned::default(),
            ended: false,
            failed: None,
        };
        *cleaning = Some(run.clone());
        self.live.publish_apart(AgentEvent::Cleanup { run });
        Ok(Running { core: self })
    }

    /// What of one kind can be cleaned up, each with the folders its size is the sum of.
    async fn listed(&self, kind: CleanupKind) -> Result<Vec<Measured>> {
        match kind {
            CleanupKind::PutAway => self.put_away_items().await,
            CleanupKind::Removed => Ok(self.removed_items()),
            CleanupKind::Branches => self.branch_items().await,
            CleanupKind::Stale => self.stale_items().await,
            CleanupKind::Snapshots => self.snapshot_items(),
            CleanupKind::Checkpoints => self.checkpoint_items(),
            CleanupKind::Browsers => self.browser_items(),
            CleanupKind::Devices => self.device_items(),
            CleanupKind::ScheduleImages => self.schedule_image_items(),
        }
    }

    /// Deletes one listed thing, and returns what is to be said of it; why not, when it could
    /// not be.
    async fn clean_one(
        &self,
        kind: CleanupKind,
        item: &CleanupItem,
    ) -> std::result::Result<Vec<String>, String> {
        let done = match kind {
            CleanupKind::PutAway => return self.remove_put_away(item).await,
            CleanupKind::Removed => delete_folder(item_path(item)?).await,
            CleanupKind::Branches => self.delete_branch(item).await,
            CleanupKind::Stale => self.delete_stale(item).await,
            CleanupKind::Snapshots => self.forget_snapshot(item),
            CleanupKind::Checkpoints => self.delete_checkpoints(item).await,
            CleanupKind::Browsers => self.delete_browser(item).await,
            CleanupKind::Devices => self.delete_devices(item).await,
            CleanupKind::ScheduleImages => self.delete_schedule_images(item).await,
        };
        done.map(|()| vec![])
    }

    /// Every task put away in a repository that no work goes on in, as the setting that
    /// removes them counts work, each with what its removal would lose and the folders that go
    /// with it: its worktree, its browser, its devices and its checkpoints. Chats are never put
    /// away. A
    /// group's task is one item, its members' with it: its folder holds their worktrees, and
    /// what any of them would lose is its.
    async fn put_away_items(&self) -> Result<Vec<Measured>> {
        let mut checking = vec![];
        for (project, task) in self.put_away_idle()? {
            checking.push(self.put_away_checking(project, task)?);
        }
        let mut items = Vec::with_capacity(checking.len());
        for (project, task, folders, fate) in checking {
            let fate = fate.await.unwrap_or_else(|_| Fate::unchecked());
            items.push((put_away_item(project, task, fate), folders));
        }
        Ok(items)
    }

    /// `task` of `project`, put away, being checked for what its removal would lose, with the
    /// folders that go with it: for a group's task, its members' too.
    fn put_away_checking(&self, project: Project, task: Task) -> Result<Checking> {
        let members = self.members_of(&task)?;
        let fate = if project.group {
            tokio::spawn(group_fate(task.worktree_path.clone(), members.clone()))
        } else {
            let repo = project.repo()?.to_path_buf();
            tokio::spawn(put_away_fate(repo, task.clone()))
        };
        let mut folders = vec![task.worktree_path.clone()];
        let kin = std::iter::once(task.id).chain(members.iter().map(|(_, member)| member.id));
        for id in kin {
            folders.push(self.paths.checkpoints(id));
            folders.extend(self.paths.browser_folders(id));
            folders.extend(self.paths.devices_kept(id).folders());
        }
        Ok((project.name, task, folders, fate))
    }

    /// The tasks put away in a repository that no work goes on in and no pin keeps, each with
    /// its repository.
    fn put_away_idle(&self) -> Result<Vec<(Project, Task)>> {
        let elsewhere = self.sessions_run_elsewhere();
        let mut idle = vec![];
        for (project, task) in self.repository_tasks(true)? {
            let kept = self.works_on(&task, &elsewhere)? || self.pin_keeps(&task)?;
            idle.extend((!kept).then_some((project, task)));
        }
        Ok(idle)
    }

    /// Removes a listed task put away as the setting that removes them does, with the same
    /// `remove_done`: forced, with its branch, which is kept where commits on it exist nowhere
    /// else. Kept if it changed since it was listed (`put_away_still`). Every front end hears
    /// of it, and what the removal passed over is returned with the task's name, to be said.
    async fn remove_put_away(
        &self,
        item: &CleanupItem,
    ) -> std::result::Result<Vec<String>, String> {
        let still = self
            .put_away_still(item)
            .map_err(|error| error.to_string())?;
        let Some((project, task)) = still else {
            return Err(
                "it was brought back, work went on in it, or one of its sessions was pinned, \
                 since it was listed"
                    .into(),
            );
        };
        let removed = self.remove_done(&project, &task).await;
        // Even one that failed may have gone part of the way.
        self.live.publish_apart(AgentEvent::TreeChanged);
        let said = |error: Error| error.to_string();
        let notes = removed.map_err(said)?.map_err(said)?;
        let said = |note: String| format!("{} / {}: {note}", project.name, task.name);
        Ok(notes.into_iter().map(said).collect())
    }

    /// The task put away that `item` was listed for, as it is now, with its repository; `None`
    /// once it is another task of that name, not put away, work goes on in it or a pin keeps
    /// it. Read just before it goes: the removals before it each run their `teardown`, which
    /// takes a while, and the task may be brought back, worked on or pinned meanwhile.
    fn put_away_still(&self, item: &CleanupItem) -> Result<Option<(Project, Task)>> {
        let (Some(id), Some(name)) = (item.task_id, item.task.as_deref()) else {
            return Ok(None);
        };
        let project = self.project(&item.project)?;
        let now = self.store().task_by_name(project.id, name)?;
        let Some(task) = now.filter(|task| task.id == id && task.done_at.is_some()) else {
            return Ok(None);
        };
        let kept =
            self.works_on(&task, &self.sessions_run_elsewhere())? || self.pin_keeps(&task)?;
        Ok((!kept).then_some((project, task)))
    }

    /// What every project's removals moved aside and is still there.
    fn removed_items(&self) -> Vec<Measured> {
        let Ok(projects) = std::fs::read_dir(&self.paths.worktrees_root) else {
            return vec![];
        };
        projects
            .flatten()
            .flat_map(|project| removed_in(&project.path()))
            .collect()
    }

    /// The branches of every project's removed tasks that can be deleted.
    async fn branch_items(&self) -> Result<Vec<Measured>> {
        let projects = self.projects()?;
        let mut items = vec![];
        // The chats and a group have no repository of their own, and no branch.
        for project in projects.iter().filter(|project| project.has_repository()) {
            items.extend(self.project_branch_items(project, &projects).await?);
        }
        Ok(items)
    }

    /// The branches Swarmed made for a project's removed tasks that are still there and that
    /// nothing current uses.
    async fn project_branch_items(
        &self,
        project: &Project,
        projects: &[Project],
    ) -> Result<Vec<Measured>> {
        let removed = made_by_swarmed(self.store().removed_branches(project.id)?);
        if removed.is_empty() {
            return Ok(vec![]);
        }
        // A repository that cannot be asked, one moved or on a disk that is away, has no
        // branch that could be checked: none is listed, and the other kinds still are.
        let Some(in_use) = self.branches_in_use(project, projects).await? else {
            return Ok(vec![]);
        };
        let mut items = vec![];
        for branch in removed {
            items.extend(removable_branch(project, &in_use, branch).await);
        }
        Ok(items)
    }

    /// The branches of the repository that something current uses, and which are never
    /// deleted: every current task's own, the others its worktree was seen on and its base;
    /// the project's configured base; and whatever any worktree of the repository has checked
    /// out, the repository's own checkout included. Over every project of the same repository.
    /// `None` when git cannot say what the repository's worktrees have checked out.
    async fn branches_in_use(
        &self,
        project: &Project,
        projects: &[Project],
    ) -> Result<Option<HashSet<String>>> {
        let mut in_use = HashSet::new();
        let here = resolved(&project.repo_path);
        let same = projects
            .iter()
            .filter(|other| resolved(&other.repo_path) == here);
        for other in same {
            in_use.extend(self.branches_used_by(other)?);
        }
        let Ok(worktrees) = git::worktree_list(&project.repo_path).await else {
            return Ok(None);
        };
        in_use.extend(worktrees.into_iter().filter_map(|record| record.branch));
        Ok(Some(in_use))
    }

    /// The branches one project's current tasks use, and the base it is configured with.
    fn branches_used_by(&self, project: &Project) -> Result<Vec<String>> {
        let tasks = self.store().tasks(project.id, false)?;
        let mut used = vec![];
        for task in tasks {
            used.extend(self.store().task_branches(task.id)?);
            used.push(local_name(&task.base_ref).to_string());
            used.push(task.branch);
        }
        // A configuration that cannot be read names no base, and costs this nothing.
        let config = self.project_config(&project.name).ok();
        used.extend(config.map(|config| local_name(&config.base_branch).to_string()));
        Ok(used)
    }

    /// Deletes a listed branch with `git branch -D`.
    async fn delete_branch(&self, item: &CleanupItem) -> std::result::Result<(), String> {
        let project = self
            .project(&item.project)
            .map_err(|error| error.to_string())?;
        let repo = project.repo().map_err(|error| error.to_string())?;
        git::branch_delete(repo, &item.name)
            .await
            .map_err(|error| format!("git would not delete it: {}", said(&error)))
    }

    /// Every project's stale worktrees: folders beside its tasks' that no task owns, and
    /// git's records of worktrees whose folder is gone.
    async fn stale_items(&self) -> Result<Vec<Measured>> {
        let projects = self.projects()?;
        let keep = self.kept_places(&projects)?;
        let mut seen = HashSet::new();
        let mut items = vec![];
        for project in &projects {
            let area = self.paths.worktrees_root.join(&project.name);
            items.extend(stale_folder_items(project, stale_folders(&area, &keep)).await);
            // Chats' folders are no worktrees: git has no records of them.
            let records = match project.repo() {
                Ok(repo) => gone_records(repo, &keep).await,
                Err(_) => vec![],
            };
            let new = records.into_iter().filter(|path| seen.insert(path.clone()));
            items.extend(new.map(|path| record_item(&project.name, path)));
        }
        Ok(items)
    }

    /// The places a stale worktree is never looked for in: current tasks' worktrees, those of
    /// tasks being made, and the repositories themselves.
    fn kept_places(&self, projects: &[Project]) -> Result<Kept> {
        let by_id: HashMap<i64, &str> = projects
            .iter()
            .map(|project| (project.id, project.name.as_str()))
            .collect();
        // The names claimed are read before the tasks: a task is written down and only then
        // lets go of its name, so one being made is in at least one of the two. Read under the
        // lock, resolved after it: tasks being made wait on it.
        let claimed: Vec<(i64, String)> = lock(&self.names_claimed).iter().cloned().collect();
        let groups = self.store().group_members_all()?;
        let none = Vec::new();
        let being_made: Vec<PathBuf> = claimed
            .iter()
            .filter_map(|(id, name)| Some((*by_id.get(id)?, name, groups.get(id).unwrap_or(&none))))
            .flat_map(|(project, name, members)| being_made_at(&self.paths, project, name, members))
            .collect();
        let tasks = self.store().tasks_all()?;
        let current = tasks.iter().filter(|task| !task.archived);
        let mut owned: HashSet<PathBuf> =
            current.map(|task| resolved(&task.worktree_path)).collect();
        owned.extend(being_made.iter().map(|path| resolved(path)));
        let repos = projects
            .iter()
            .filter_map(|project| project.repo().ok())
            .map(resolved)
            .collect();
        Ok(Kept { owned, repos })
    }

    /// Deletes a stale folder and git's record of it, or only the record for an item listed as
    /// one. A record's folder is never deleted: one that is there again is somebody's, made
    /// since, and nothing looked at what it holds.
    async fn delete_stale(&self, item: &CleanupItem) -> std::result::Result<(), String> {
        let path = item_path(item)?;
        let project = self
            .project(&item.project)
            .map_err(|error| error.to_string())?;
        // A chat's folder was never a worktree, and has no record.
        let repo = project.repo().ok();
        if item.record {
            let repo = repo.ok_or_else(|| Error::NoRepository.to_string())?;
            return forget_record(repo, path).await;
        }
        delete_folder(path).await?;
        // A folder that was a worktree of the repository leaves git's record of it, which
        // would keep its branch from being checked out anywhere else. One that was not has
        // no record to forget.
        if let Some(repo) = repo {
            git::worktree_remove(repo, path).await.ok();
        }
        Ok(())
    }

    /// Every project's snapshots, with what a taking that was cut short left.
    fn snapshot_items(&self) -> Result<Vec<Measured>> {
        let mut items = vec![];
        for project in self.projects()? {
            let found = self.snapshot_folders(&project.name);
            items.extend(
                found
                    .into_iter()
                    .map(|one| snapshot_item(&project.name, one)),
            );
        }
        Ok(items)
    }

    /// The checkpoint stores whose task is removed or unknown: a removal deletes its task's,
    /// but one cut short, or made by a Swarmed that did not know of them, leaves it.
    fn checkpoint_items(&self) -> Result<Vec<Measured>> {
        let Ok(stores) = std::fs::read_dir(self.paths.checkpoints_root()) else {
            return Ok(vec![]);
        };
        let mut items = vec![];
        for path in stores.flatten().map(|store| store.path()) {
            items.extend(self.checkpoint_item_of(path)?);
        }
        Ok(items)
    }

    /// The store at `path` as an item, if its task is removed or unknown; nothing for a
    /// current task's, or a folder that is no task's store.
    fn checkpoint_item_of(&self, path: PathBuf) -> Result<Option<Measured>> {
        let Some(id) = path
            .file_name()
            .and_then(|name| name.to_str()?.parse().ok())
        else {
            return Ok(None);
        };
        let task = self.store().task_by_id(id)?;
        if task.as_ref().is_some_and(|task| !task.archived) {
            return Ok(None);
        }
        let project = task
            .as_ref()
            .and_then(|task| self.store().project_by_id(task.project_id).ok().flatten());
        let name = project.map(|project| project.name);
        Ok(Some(checkpoint_item(name, task, path)))
    }

    /// Deletes a listed checkpoint store, and whatever rows of its task are left.
    async fn delete_checkpoints(&self, item: &CleanupItem) -> std::result::Result<(), String> {
        let path = item_path(item)?;
        let task = path
            .file_name()
            .and_then(|name| name.to_str()?.parse().ok());
        if let Some(task) = task {
            self.store()
                .checkpoints_forget_task(task)
                .map_err(|error| error.to_string())?;
        }
        delete_folder(path).await
    }

    /// The folders of images pasted for schedules whose row is gone: removing a schedule
    /// deletes its own, but deleting its repository deletes the row alone.
    fn schedule_image_items(&self) -> Result<Vec<Measured>> {
        let Ok(folders) = std::fs::read_dir(self.paths.schedules_root()) else {
            return Ok(vec![]);
        };
        let mut items = vec![];
        for path in folders.flatten().map(|folder| folder.path()) {
            items.extend(self.schedule_images_item_of(path)?);
        }
        Ok(items)
    }

    /// The folder at `path` as an item, if it is named by the id of a schedule that is gone;
    /// nothing for a schedule's that is there, or a folder that is no schedule's.
    fn schedule_images_item_of(&self, path: PathBuf) -> Result<Option<Measured>> {
        let Some(id) = task_id_of(&path) else {
            return Ok(None);
        };
        let gone = !self.store().schedule_there(id)?;
        Ok(gone.then(|| schedule_images_item(path)))
    }

    /// Deletes a listed folder of a gone schedule's images, unless a schedule has its id again
    /// by now, which none should: ids are never given twice.
    async fn delete_schedule_images(&self, item: &CleanupItem) -> std::result::Result<(), String> {
        let path = item_path(item)?;
        let id = task_id_of(path).ok_or("it is no schedule's folder")?;
        if self.store().schedule_there(id).unwrap_or(true) {
            return Err("its schedule is there".to_string());
        }
        delete_folder(path).await
    }

    /// The browser of every task that is removed or unknown, found by the id its folders are
    /// named by: in the data directory, and where Chrome keeps caches apart. A removal by a
    /// Swarmed that did not know of the cache left only that (#597).
    fn browser_items(&self) -> Result<Vec<Measured>> {
        let mut roots = vec![self.paths.browsers_root()];
        roots.extend(self.paths.browser_caches_root());
        let tasks: BTreeSet<i64> = roots
            .iter()
            .filter_map(|root| std::fs::read_dir(root).ok())
            .flat_map(|folders| folders.flatten().filter_map(|one| task_id_of(&one.path())))
            .collect();
        let mut items = vec![];
        for task in tasks {
            items.extend(self.browser_item_of(task)?);
        }
        Ok(items)
    }

    /// The browser of the task with id `id` as one item, with every folder of it that is there,
    /// if its task is removed or unknown: named by its profile's folder, or by its cache's when
    /// that is all that is left.
    fn browser_item_of(&self, id: i64) -> Result<Option<Measured>> {
        let task = self.store().task_by_id(id)?;
        if task.as_ref().is_some_and(|task| !task.archived) {
            return Ok(None);
        }
        let mut folders = self.paths.browser_folders(id);
        folders.retain(|folder| is_there(folder));
        let Some(path) = folders.first().cloned() else {
            return Ok(None);
        };
        let project = task
            .as_ref()
            .and_then(|task| self.store().project_by_id(task.project_id).ok().flatten());
        let item = CleanupItem {
            key: path.to_string_lossy().into_owned(),
            project: project.map_or_default(|project| project.name),
            name: path.to_string_lossy().into_owned(),
            task: task.map(|task| task.name),
            reason: browser_reason(&folders, &self.paths.browser(id)),
            bytes: None,
            since: changed_at(&path),
            at_risk: false,
            unmeasured: false,
            path: Some(path),
            record: false,
            task_id: None,
        };
        Ok(Some((item, folders)))
    }

    /// Deletes a listed browser, its Chrome stopped first if it still runs: its folder and its
    /// cache, whichever are there. Both are named by its task's id.
    async fn delete_browser(&self, item: &CleanupItem) -> std::result::Result<(), String> {
        let task = task_id_of(item_path(item)?).ok_or("it is no task's browser")?;
        if let Some(note) = self.stop_browser(task).await {
            return Err(note);
        }
        for folder in self.paths.browser_folders(task) {
            delete_folder(&folder).await?;
        }
        Ok(())
    }

    /// The devices of every task that is removed or unknown, found by the id their folder is
    /// named by. A removal deletes its task's; one whose simulator could not be deleted keeps
    /// the folder that names it, and one cut short leaves them all.
    fn device_items(&self) -> Result<Vec<Measured>> {
        let Ok(folders) = std::fs::read_dir(self.paths.devices_root()) else {
            return Ok(vec![]);
        };
        let tasks: BTreeSet<i64> = folders
            .flatten()
            .filter_map(|one| task_id_of(&one.path()))
            .collect();
        let mut items = vec![];
        for task in tasks {
            items.extend(self.device_item_of(task)?);
        }
        Ok(items)
    }

    /// The devices of the task with id `id` as one item, if its task is removed or unknown:
    /// named by its folder, and measured with its simulator's data in the default device set.
    fn device_item_of(&self, id: i64) -> Result<Option<Measured>> {
        let task = self.store().task_by_id(id)?;
        if task.as_ref().is_some_and(|task| !task.archived) {
            return Ok(None);
        }
        let kept = self.paths.devices_kept(id);
        let project = task
            .as_ref()
            .and_then(|task| self.store().project_by_id(task.project_id).ok().flatten());
        let simulator = kept.simulator.as_deref().filter(|data| is_there(data));
        let item = CleanupItem {
            key: kept.folder.to_string_lossy().into_owned(),
            project: project.map_or_default(|project| project.name),
            name: kept.folder.to_string_lossy().into_owned(),
            task: task.map(|task| task.name),
            reason: devices_reason(simulator, kept.avd),
            bytes: None,
            since: changed_at(&kept.folder),
            at_risk: false,
            unmeasured: false,
            path: Some(kept.folder.clone()),
            record: false,
            task_id: None,
        };
        Ok(Some((item, kept.folders())))
    }

    /// Deletes a listed task's devices as its removal does, each stopped first if it still
    /// runs: its simulator with `simctl delete`, then its folder. Kept, with why, when one
    /// would not stop, or its simulator or its folder could not be deleted.
    async fn delete_devices(&self, item: &CleanupItem) -> std::result::Result<(), String> {
        let task = task_id_of(item_path(item)?).ok_or("it is no task's devices")?;
        let running = self.stop_devices(task).await;
        if !running.is_empty() {
            return Err(running.join("; "));
        }
        let left = self.device_forget(task).await;
        if left.is_empty() {
            Ok(())
        } else {
            Err(left.join("; "))
        }
    }

    /// Forgets a listed snapshot, as the environments dialog does: refused while one is being
    /// taken.
    fn forget_snapshot(&self, item: &CleanupItem) -> std::result::Result<(), String> {
        let (project, environment) = item.key.split_once(':').unwrap_or((&item.key, ""));
        let environment = (!environment.is_empty()).then_some(environment);
        self.snapshot_remove(project, environment)
            .map_err(|error| error.to_string())
    }
}

/// An item, with the folders whose sizes add up to its own.
type Measured = (CleanupItem, Vec<PathBuf>);

/// The items, each with its size, all asked for at once: `folder_bytes` measures a few at a
/// time, each for `limit`. One with no folders, such as a branch, has no size.
async fn with_sizes(items: Vec<Measured>, limit: Duration) -> Vec<CleanupItem> {
    let measuring: Vec<_> = items
        .into_iter()
        .map(|(item, folders)| {
            let size = (!folders.is_empty()).then(|| tokio::spawn(folders_bytes(folders, limit)));
            (item, size)
        })
        .collect();
    let mut measured = Vec::with_capacity(measuring.len());
    for (mut item, size) in measuring {
        if let Some(size) = size {
            item.bytes = size.await.ok().flatten();
            item.unmeasured = item.bytes.is_none();
        }
        measured.push(item);
    }
    measured
}

/// What the folders take up together, one that is not there counting nothing; `None` when one
/// that is there could not be measured within `limit`, so that their size is not known.
async fn folders_bytes(folders: Vec<PathBuf>, limit: Duration) -> Option<u64> {
    let mut sum = 0;
    for folder in folders.iter().filter(|folder| is_there(folder)) {
        sum += folder_bytes_within(folder, limit).await?;
    }
    Some(sum)
}

/// Which of `items` to delete: those `keys` names, or without them every one not at risk.
/// A key that names nothing listed is returned as kept: what it named is gone already, or is
/// in use again. So is one at risk now that the caller did not show as at risk
/// (`shown_at_risk`), with what it would lose.
fn choose<'a>(
    items: &'a [CleanupItem],
    keys: Option<&[String]>,
    shown_at_risk: Option<&[String]>,
) -> (Vec<&'a CleanupItem>, Vec<NotCleaned>) {
    let Some(keys) = keys else {
        return (items.iter().filter(|item| !item.at_risk).collect(), vec![]);
    };
    let risky_since = |item: &CleanupItem| {
        item.at_risk && shown_at_risk.is_some_and(|shown| !shown.contains(&item.key))
    };
    let named = || items.iter().filter(|item| keys.contains(&item.key));
    let chosen = named().filter(|item| !risky_since(item)).collect();
    let risky = named()
        .filter(|item| risky_since(item))
        .map(|item| NotCleaned {
            key: item.key.clone(),
            name: item.name.clone(),
            reason: format!("since it was listed, {}", item.reason),
        });
    let unlisted = keys
        .iter()
        .filter(|key| !items.iter().any(|item| &item.key == *key))
        .map(|key| NotCleaned {
            key: key.clone(),
            name: key.clone(),
            reason: "it is no longer listed: gone already, or in use again".to_string(),
        });
    (chosen, risky.chain(unlisted).collect())
}

/// What a project's removals moved aside and is still there, in the project's folder beside
/// its worktrees.
fn removed_in(project: &Path) -> Vec<Measured> {
    let name = project.file_name().unwrap_or_default().to_string_lossy();
    let Ok(left) = std::fs::read_dir(project.join(REMOVED)) else {
        return vec![];
    };
    let item = |entry: std::fs::DirEntry| removed_item(&name, entry.path());
    left.flatten().map(item).collect()
}

/// A removed task's worktree, from the name it was moved aside under:
/// `<task>-<id>-<nanoseconds>`, which says when.
fn removed_item(project: &str, path: PathBuf) -> Measured {
    let folder = path.file_name().unwrap_or_default().to_string_lossy();
    let (task, since) = removed_name(&folder);
    let item = CleanupItem {
        key: path.to_string_lossy().into_owned(),
        project: project.to_string(),
        name: path.to_string_lossy().into_owned(),
        task,
        reason: "its task was removed, and it was not deleted, or could not be".to_string(),
        bytes: None,
        since: since.or_else(|| changed_at(&path)),
        at_risk: false,
        unmeasured: false,
        path: Some(path.clone()),
        record: false,
        task_id: None,
    };
    (item, vec![path])
}

/// The task a folder moved aside was the worktree of, and when it was moved, read from its
/// name; nothing for a name of another form.
fn removed_name(folder: &str) -> (Option<String>, Option<u64>) {
    let mut parts = folder.rsplitn(3, '-');
    let (Some(nanos), Some(id), Some(task)) = (parts.next(), parts.next(), parts.next()) else {
        return (None, None);
    };
    let (Ok(nanos), Ok(_)) = (nanos.parse::<u128>(), id.parse::<i64>()) else {
        return (None, None);
    };
    let seconds = u64::try_from(nanos / 1_000_000_000).ok();
    (Some(task.to_string()), seconds)
}

/// When what is at `path` last changed, in seconds since 1970.
fn changed_at(path: &Path) -> Option<u64> {
    let changed = std::fs::symlink_metadata(path).ok()?.modified().ok()?;
    Some(changed.duration_since(UNIX_EPOCH).ok()?.as_secs())
}

/// What removing a task put away would lose, and what of it would stay.
struct Fate {
    /// Why it would lose work found nowhere else, if it would.
    lost: Option<String>,
    /// Why its branch would stay, if it would.
    kept: Option<String>,
}

impl Fate {
    /// What is said of a task whose checking ended before it said anything.
    fn unchecked() -> Self {
        Self {
            lost: Some("it could not be checked for work found nowhere else".to_string()),
            kept: None,
        }
    }
}

/// What removing `task`, put away, would lose: changes never committed or commits on no
/// branch in its worktree, or a worktree git no longer knows, whose work cannot be checked; and
/// whether its branch would stay, with commits on neither its base nor a remote. A worktree
/// that is gone loses nothing.
async fn put_away_fate(repo: PathBuf, task: Task) -> Fate {
    let worktree = &task.worktree_path;
    let lost = if !worktree.exists() {
        None
    } else if git::worktree_known(worktree).await {
        work_in(worktree).await
    } else {
        Some("git no longer knows its worktree, so what is in it cannot be checked".to_string())
    };
    let kept = branch_kept(&repo, &task).await;
    Fate { lost, kept }
}

/// A task put away being checked: its project's name, the task, the folders that go with it,
/// and what its removal would lose, as it is found.
type Checking = (String, Task, Vec<PathBuf>, tokio::task::JoinHandle<Fate>);

/// What removing a group's task, put away, would lose, its folder at `folder`: what each of
/// `members` would, as [`put_away_fate`] says it, after its repository's name, and anything in
/// the folder beside their worktrees, which exists nowhere else. Each member's branch that
/// would stay is said the same way.
async fn group_fate(folder: PathBuf, members: Vec<(Project, Task)>) -> Fate {
    let mut lost = vec![];
    let mut kept = vec![];
    for (project, task) in members.iter().cloned() {
        let name = project.name.clone();
        let fate = match project.repo() {
            Ok(repo) => put_away_fate(repo.to_path_buf(), task).await,
            Err(_) => Fate::unchecked(),
        };
        lost.extend(fate.lost.map(|lost| format!("{name}: {lost}")));
        kept.extend(fate.kept.map(|kept| format!("{name}: {kept}")));
    }
    let worktrees: Vec<&Path> = members
        .iter()
        .map(|(_, task)| task.worktree_path.as_path())
        .collect();
    lost.extend(files_beside(&folder, &worktrees));
    let joined = |said: Vec<String>| (!said.is_empty()).then(|| said.join("; "));
    Fate {
        lost: joined(lost),
        kept: joined(kept),
    }
}

/// Why deleting a group task's `folder` would lose something beside its members'
/// `worktrees`, if it would: anything else in it, which exists nowhere else, or a folder that
/// cannot be read to tell. One that is not there loses nothing.
fn files_beside(folder: &Path, worktrees: &[&Path]) -> Option<String> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => {
            return Some(format!(
                "its folder could not be read to tell what it holds: {error}"
            ));
        }
    };
    let beside = entries
        .flatten()
        .any(|entry| !worktrees.contains(&entry.path().as_path()));
    beside.then(|| "its folder holds files that exist nowhere else".to_string())
}

/// Why the removal would keep `task`'s branch: commits on it are on neither its base nor a
/// remote. Nothing for one that is gone, or that could not be compared, which the removal
/// says once it has looked again.
async fn branch_kept(repo: &Path, task: &Task) -> Option<String> {
    if !git::local_branch_exists(repo, &task.branch).await {
        return None;
    }
    let fetched = task.fetched_head.as_deref();
    let count = git::commits_only_on(repo, &task.branch, &task.base_ref, fetched)
        .await
        .ok()
        .filter(|count| *count > 0)?;
    let commits = if count == 1 {
        "1 commit".to_string()
    } else {
        format!("{count} commits")
    };
    let on = if count == 1 { "is" } else { "are" };
    Some(format!(
        "its branch {} stays: {commits} on it {on} on neither {} nor a remote",
        task.branch, task.base_ref
    ))
}

/// A task put away, as an item: at risk where its removal would lose work, and saying why it
/// was put away and whether its branch stays.
fn put_away_item(project: String, task: Task, fate: Fate) -> CleanupItem {
    let why = match task.done_why.unwrap_or(DoneWhy::Hand) {
        DoneWhy::Hand => "you put it away",
        DoneWhy::Merged => "put away once its pull request merged",
        DoneWhy::Idle => "put away when nothing happened in it for long",
    };
    let at_risk = fate.lost.is_some();
    let reason = fate.lost.unwrap_or_else(|| why.to_string());
    let reason = match fate.kept {
        Some(kept) => format!("{reason}; {kept}"),
        None => reason,
    };
    CleanupItem {
        key: format!("{project}:{}", task.name),
        project,
        name: task.worktree_path.to_string_lossy().into_owned(),
        task: Some(task.name),
        reason,
        bytes: None,
        since: task.done_at.and_then(|done_at| u64::try_from(done_at).ok()),
        at_risk,
        unmeasured: false,
        path: Some(task.worktree_path),
        record: false,
        task_id: Some(task.id),
    }
}

/// The removed tasks' branches that Swarmed made, once each, the latest removed first. A
/// branch a task checked out as it was is not Swarmed's to delete, even if a task made a
/// branch of that name before. A task made before that was kept counts as removal counts
/// it: its branch, unless it started from it, which is checked against git.
fn made_by_swarmed(removed: Vec<RemovedBranch>) -> Vec<RemovedBranch> {
    let not_made: HashSet<String> = removed
        .iter()
        .filter(|branch| branch.made == Some(false))
        .map(|branch| branch.branch.clone())
        .collect();
    let mut seen = HashSet::new();
    removed
        .into_iter()
        .filter(|branch| !not_made.contains(&branch.branch))
        .filter(|branch| seen.insert(branch.branch.clone()))
        .collect()
}

/// A ref as the name of a local branch, if it is written as one.
fn local_name(name: &str) -> &str {
    let name = name.strip_prefix("refs/").unwrap_or(name);
    name.strip_prefix("heads/").unwrap_or(name)
}

/// Whether the task started from its branch rather than making it: its base names it.
async fn started_from(repo: &Path, branch: &RemovedBranch) -> bool {
    local_name(&branch.base_ref) == branch.branch
        || git::names_branch(repo, &branch.base_ref, &branch.branch)
            .await
            .unwrap_or(false)
}

/// A removed task's branch as an item, unless something current uses it, it is gone, or the
/// task started from it.
async fn removable_branch(
    project: &Project,
    in_use: &HashSet<String>,
    branch: RemovedBranch,
) -> Option<Measured> {
    let repo = project.repo().ok()?;
    if in_use.contains(&branch.branch)
        || !git::local_branch_exists(repo, &branch.branch).await
        || started_from(repo, &branch).await
    {
        return None;
    }
    let fetched = branch.fetched_head.as_deref();
    let only_here = git::commits_only_on(repo, &branch.branch, &branch.base_ref, fetched).await;
    Some((branch_item(&project.name, &branch, only_here), vec![]))
}

/// A removed task's branch, with what deleting it would lose.
fn branch_item(project: &str, branch: &RemovedBranch, only_here: Result<u32>) -> CleanupItem {
    let base = &branch.base_ref;
    let (reason, at_risk) = match only_here {
        Ok(0) => (
            format!("everything on it is also on {base} or a remote"),
            false,
        ),
        Ok(1) => (
            format!("1 commit on it is on neither {base} nor a remote"),
            true,
        ),
        Ok(count) => (
            format!("{count} commits on it are on neither {base} nor a remote"),
            true,
        ),
        Err(error) => (
            format!(
                "it could not be compared with {base}, so it may hold work found nowhere else: {}",
                said(&error)
            ),
            true,
        ),
    };
    CleanupItem {
        key: format!("{project}:{}", branch.branch),
        project: project.to_string(),
        name: branch.branch.clone(),
        task: Some(branch.task.clone()),
        reason,
        bytes: None,
        since: branch.removed_at,
        at_risk,
        unmeasured: false,
        path: None,
        record: false,
        task_id: None,
    }
}

/// Where task `name` of project `project`, being made, is: its worktree, or for a group's
/// task, whose repositories are `members`, its folder and its members' worktrees in it.
fn being_made_at(paths: &Paths, project: &str, name: &str, members: &[String]) -> Vec<PathBuf> {
    let folder = paths.worktree(project, name);
    let mut places: Vec<PathBuf> = members.iter().map(|member| folder.join(member)).collect();
    places.push(folder);
    places
}

/// Where a stale worktree is never looked for.
struct Kept {
    /// Current tasks' worktrees and those of tasks being made, resolved.
    owned: HashSet<PathBuf>,
    /// The repositories' own folders, resolved.
    repos: Vec<PathBuf>,
}

impl Kept {
    /// Whether `path` is a current task's worktree, or one being made.
    fn owns(&self, path: &Path) -> bool {
        self.owned.contains(&resolved(path))
    }

    /// Whether the folder at `path` is to be left alone: what a current task owns, a
    /// repository, in one or holding one, or a repository of its own, which may be anybody's
    /// checkout or clone.
    fn keeps(&self, path: &Path) -> bool {
        let place = resolved(path);
        let repository = |repo: &PathBuf| repo.starts_with(&place) || place.starts_with(repo);
        self.owned.contains(&place)
            || self.repos.iter().any(repository)
            || path.join(".git").is_dir()
    }
}

/// The folders in a project's place beside its worktrees that no task owns. Only folders: a
/// link is not followed, and is not one.
fn stale_folders(area: &Path, keep: &Kept) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(area) else {
        return vec![];
    };
    entries
        .flatten()
        .filter(|entry| entry.file_name() != REMOVED)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .filter(|path| !keep.keeps(path))
        .collect()
}

/// The folders no task owns, as items.
async fn stale_folder_items(project: &Project, folders: Vec<PathBuf>) -> Vec<Measured> {
    let mut items = Vec::with_capacity(folders.len());
    for folder in folders {
        // A chat's folder is no worktree, nor is a group task's: what it holds is in no
        // repository to look in.
        let risk = if project.has_repository() {
            work_in(&folder).await
        } else {
            files_in(&folder)
        };
        items.push(stale_folder_item(&project.name, folder, risk));
    }
    items
}

/// Why deleting a folder of the chats or of a group that no task owns would lose something,
/// if it would: it holds anything at all, or cannot be read to tell. An agent's files there
/// exist nowhere else.
fn files_in(folder: &Path) -> Option<String> {
    match std::fs::read_dir(folder).map(|mut entries| entries.next().is_some()) {
        Ok(false) => None,
        Ok(true) => Some("it holds files that exist nowhere else".to_string()),
        Err(error) => Some(format!(
            "it could not be read to tell what it holds: {error}"
        )),
    }
}

/// The worktrees of the repository at `repo` whose folder is gone, which no current task owns.
/// Locked ones are left alone, as git leaves them: their folder may only be out of reach. A
/// repository that cannot be asked, one deleted by hand say, has none to clean up here.
///
/// Git calls a record prunable when the folder's `.git` file is missing, which a folder made
/// again in its place, with anything in it, also is. So the folder itself is looked for.
async fn gone_records(repo: &Path, keep: &Kept) -> Vec<PathBuf> {
    let records = git::worktree_list(repo).await.unwrap_or_default();
    records
        .into_iter()
        .filter(|record| record.prunable && !record.locked && !keep.owns(&record.path))
        .filter(|record| !is_there(&record.path))
        .map(|record| record.path)
        .collect()
}

/// Has git forget its record of the worktree at `path`, whose folder was gone when it was
/// listed. Refused if something is there again, which is left alone.
async fn forget_record(repo: &Path, path: &Path) -> std::result::Result<(), String> {
    if is_there(path) {
        return Err("a folder is there again, which is left alone".to_string());
    }
    git::worktree_remove(repo, path)
        .await
        .map_err(|error| format!("git would not forget it: {}", said(&error)))
}

/// Whether anything is at `path`: a folder, a file, or a link, wherever it leads.
fn is_there(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// A folder no task owns, with what deleting it would lose, if anything.
fn stale_folder_item(project: &str, folder: PathBuf, risk: Option<String>) -> Measured {
    let item = CleanupItem {
        key: folder.to_string_lossy().into_owned(),
        project: project.to_string(),
        name: folder.to_string_lossy().into_owned(),
        task: None,
        at_risk: risk.is_some(),
        unmeasured: false,
        reason: risk.unwrap_or_else(|| "no task owns this folder".to_string()),
        bytes: None,
        since: changed_at(&folder),
        path: Some(folder.clone()),
        record: false,
        task_id: None,
    };
    (item, vec![folder])
}

/// A record git keeps of a worktree whose folder is gone.
fn record_item(project: &str, path: PathBuf) -> Measured {
    let item = CleanupItem {
        key: path.to_string_lossy().into_owned(),
        project: project.to_string(),
        name: path.to_string_lossy().into_owned(),
        task: None,
        reason: "git still keeps a record of this worktree, whose folder is gone".to_string(),
        bytes: None,
        since: None,
        at_risk: false,
        unmeasured: false,
        path: Some(path),
        record: true,
        task_id: None,
    };
    (item, vec![])
}

/// What deleting a git worktree's folder would lose that is found nowhere else: changes never
/// committed, or commits on no branch. `None` for one that holds no such work, and for a
/// folder that is no worktree.
async fn work_in(folder: &Path) -> Option<String> {
    if !folder.join(".git").is_file() {
        return None;
    }
    let unsure =
        |error: &Error| format!("git could not tell whether it holds work: {}", said(error));
    match git::is_dirty(folder).await {
        Ok(true) => return Some("it holds changes that were never committed".to_string()),
        Ok(false) => {}
        Err(error) => return Some(unsure(&error)),
    }
    match git::commits_on_no_branch(folder).await {
        Ok(0) => None,
        Ok(1) => Some("1 commit in it is on no branch and no remote".to_string()),
        Ok(count) => Some(format!(
            "{count} commits in it are on no branch and no remote"
        )),
        Err(error) => Some(unsure(&error)),
    }
}

/// An environment's snapshot, or what a taking of one that was cut short left.
fn snapshot_item(project: &str, found: SnapshotFolders) -> Measured {
    let environment = found.environment.clone().unwrap_or_default();
    let name = found
        .environment
        .unwrap_or_else(|| "tasks without an environment".to_string());
    let (task, since, reason) = match found.snapshot {
        Some(snapshot) => (
            Some(snapshot.task),
            Some(snapshot.taken_at),
            "new tasks start from it; without it, their setup does all the work again".to_string(),
        ),
        None => (
            None,
            found.folders.first().and_then(|folder| changed_at(folder)),
            "the taking of a snapshot was cut short and left this".to_string(),
        ),
    };
    let item = CleanupItem {
        key: format!("{project}:{environment}"),
        project: project.to_string(),
        name,
        task,
        reason,
        bytes: None,
        since,
        at_risk: false,
        unmeasured: false,
        path: None,
        record: false,
        task_id: None,
    };
    (item, found.folders)
}

/// A checkpoint store of a task that is gone, by its project's and its own name where they
/// are still known.
fn checkpoint_item(project: Option<String>, task: Option<Task>, path: PathBuf) -> Measured {
    let item = CleanupItem {
        key: path.to_string_lossy().into_owned(),
        project: project.unwrap_or_default(),
        name: path.to_string_lossy().into_owned(),
        task: task.map(|task| task.name),
        reason: "its task is gone, and nothing reads what its turns changed".to_string(),
        bytes: None,
        since: changed_at(&path),
        at_risk: false,
        unmeasured: false,
        path: Some(path.clone()),
        record: false,
        task_id: None,
    };
    (item, vec![path])
}

/// The folder of a gone schedule's images.
fn schedule_images_item(path: PathBuf) -> Measured {
    let item = CleanupItem {
        key: path.to_string_lossy().into_owned(),
        project: String::new(),
        name: path.to_string_lossy().into_owned(),
        task: None,
        reason: "its schedule is gone, and nothing will send the images pasted for it".to_string(),
        bytes: None,
        since: changed_at(&path),
        at_risk: false,
        unmeasured: false,
        path: Some(path.clone()),
        record: false,
        task_id: None,
    };
    (item, vec![path])
}

/// Why the browser of a task that is gone is listed, by which of its folders are there:
/// `folders` begins with `profile`, its own, when that is there.
fn browser_reason(folders: &[PathBuf], profile: &Path) -> String {
    const SIGNED_IN: &str = "its task is gone; it holds what was signed in to in its browser";
    match folders {
        [own] if own == profile => SIGNED_IN.to_string(),
        [own, cache] if own == profile => {
            format!(
                "{SIGNED_IN}, and its cache in {} goes with it",
                cache.display()
            )
        }
        _ => "its task is gone, and so is its browser's profile; this is the cache Chrome kept \
              apart from it"
            .to_string(),
    }
}

/// Why the devices of a task that is gone are listed, by what of them is left: its
/// simulator's data, at `simulator` when it is there, and its Android virtual device, if
/// `avd`.
fn devices_reason(simulator: Option<&Path>, avd: bool) -> String {
    const GONE: &str = "its task is gone";
    match (simulator, avd) {
        (Some(simulator), true) => format!(
            "{GONE}; its iOS Simulator and its Android virtual device go with it, with what was \
             installed on them; the simulator's data is in {}",
            simulator.display()
        ),
        (Some(simulator), false) => format!(
            "{GONE}; its iOS Simulator goes with it, with what was installed on it; its data \
             is in {}",
            simulator.display()
        ),
        (None, true) => {
            format!(
                "{GONE}; its Android virtual device goes with it, with what was installed on it"
            )
        }
        (None, false) => {
            format!("{GONE}, and so are its devices; this is what was written of them")
        }
    }
}

/// The task, or the schedule, a folder named by its id belongs to.
fn task_id_of(path: &Path) -> Option<i64> {
    path.file_name()?.to_str()?.parse().ok()
}

/// The folder or record an item of a kind on disk stands for.
fn item_path(item: &CleanupItem) -> std::result::Result<&Path, String> {
    item.path
        .as_deref()
        .ok_or_else(|| "it is not on disk".to_string())
}

/// Deletes a folder and everything in it. A folder some tool left without write permission,
/// such as Go's module cache, is made writable and deleted again.
async fn delete_folder(folder: &Path) -> std::result::Result<(), String> {
    let mut said = rm(folder).await;
    if std::fs::symlink_metadata(folder).is_ok() {
        // Symbolic links inside are neither followed nor changed.
        let writable = Command::new("chmod")
            .args(["-R", "u+w", "--"])
            .arg(folder)
            .output()
            .await;
        drop(writable);
        said = rm(folder).await;
    }
    match std::fs::symlink_metadata(folder) {
        Ok(_) => Err(format!("it could not be deleted: {said}")),
        Err(_) => Ok(()),
    }
}

/// Runs `rm -rf` on `folder`; the first thing it complained of, if anything.
async fn rm(folder: &Path) -> String {
    let deleting = Command::new("rm")
        .args(["-rf", "--"])
        .arg(folder)
        .output()
        .await;
    match deleting {
        Ok(output) => {
            let said = String::from_utf8_lossy(&output.stderr);
            said.lines().next().unwrap_or("rm failed").to_string()
        }
        Err(error) => error.to_string(),
    }
}

/// What git said when it refused, without the command it was given; other errors as they are.
fn said(error: &Error) -> String {
    match error {
        Error::Git { stderr, .. } => {
            let first = stderr.lines().next().unwrap_or("it gave no reason");
            first.strip_prefix("error: ").unwrap_or(first).to_string()
        }
        other => other.to_string(),
    }
}

/// `path` with its links resolved, so that two ways of writing one place compare equal. A
/// path that is not there is resolved as far as its folder is.
fn resolved(path: &Path) -> PathBuf {
    if let Ok(real) = std::fs::canonicalize(path) {
        return real;
    }
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return path.to_path_buf();
    };
    std::fs::canonicalize(parent).map_or_else(|_| path.to_path_buf(), |real| real.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(key: &str, at_risk: bool) -> CleanupItem {
        CleanupItem {
            key: key.to_string(),
            project: "demo".to_string(),
            name: key.to_string(),
            task: None,
            reason: String::new(),
            bytes: None,
            since: None,
            at_risk,
            unmeasured: false,
            path: None,
            record: false,
            task_id: None,
        }
    }

    #[test]
    fn what_is_at_risk_goes_only_when_it_is_named() {
        let items = [item("a", false), item("b", true), item("c", false)];
        let keys = |chosen: Vec<&CleanupItem>| -> Vec<String> {
            chosen.into_iter().map(|item| item.key.clone()).collect()
        };
        let (all, kept) = choose(&items, None, None);
        assert_eq!(keys(all), ["a", "c"]);
        assert_eq!(kept, []);
        let named = ["b".to_string(), "gone".to_string()];
        let (chosen, kept) = choose(&items, Some(&named), None);
        assert_eq!(keys(chosen), ["b"]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].key, "gone");
    }

    #[test]
    fn what_became_at_risk_since_it_was_shown_is_kept() {
        let items = [item("a", false), item("b", true), item("c", true)];
        let named = ["a".to_string(), "b".to_string(), "c".to_string()];
        // The user was shown `c` as at risk and ticked it; `b` looked safe then.
        let shown = ["c".to_string()];
        let (chosen, kept) = choose(&items, Some(&named), Some(&shown));
        let chosen: Vec<&str> = chosen.iter().map(|item| item.key.as_str()).collect();
        assert_eq!(chosen, ["a", "c"]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].key, "b");
        assert!(kept[0].reason.starts_with("since it was listed"));
    }

    #[tokio::test]
    async fn a_folder_not_measured_in_time_leaves_its_item_unmeasured_never_empty() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join("build"), vec![0_u8; 300_000]).expect("writes");
        let gone = dir.path().join("gone");
        // A folder `du` cannot read through within the first tick of the clock, on any system.
        let slow = PathBuf::from("/usr");
        let items = vec![
            (item("slow", false), vec![slow, gone.clone()]),
            (item("gone", false), vec![gone]),
            (item("branch", false), vec![]),
        ];
        let listed = with_sizes(items, Duration::ZERO).await;
        let sizes: Vec<(Option<u64>, bool)> = listed
            .iter()
            .map(|item| (item.bytes, item.unmeasured))
            .collect();
        assert_eq!(sizes, [(None, true), (Some(0), false), (None, false)]);
        let there = vec![(item("there", false), vec![dir.path().to_path_buf()])];
        let measured = with_sizes(there, SIZE_TIMEOUT).await;
        assert!(!measured[0].unmeasured);
        assert!(measured[0].bytes.is_some_and(|bytes| bytes >= 300_000));
    }

    #[test]
    fn a_folder_moved_aside_says_its_task_and_when() {
        assert_eq!(
            removed_name("fix-login-12-1700000000123456789"),
            (Some("fix-login".to_string()), Some(1_700_000_000))
        );
        assert_eq!(removed_name("leftover"), (None, None));
        assert_eq!(removed_name("a-b-c"), (None, None));
    }

    fn removed(task: &str, branch: &str, made: Option<bool>) -> RemovedBranch {
        RemovedBranch {
            task: task.to_string(),
            branch: branch.to_string(),
            base_ref: "main".to_string(),
            made,
            removed_at: None,
            fetched_head: None,
        }
    }

    #[test]
    fn only_branches_swarmed_made_are_listed_and_each_once() {
        let listed = made_by_swarmed(vec![
            removed("two", "jd/one", Some(true)),
            removed("one", "jd/one", Some(true)),
            removed("old", "jd/old", None),
            removed("theirs", "release", Some(false)),
            // Made once, and later checked out as it was by another task.
            removed("again", "jd/again", Some(false)),
            removed("first", "jd/again", Some(true)),
        ]);
        let names: Vec<(&str, &str)> = listed
            .iter()
            .map(|branch| (branch.task.as_str(), branch.branch.as_str()))
            .collect();
        assert_eq!(names, [("two", "jd/one"), ("old", "jd/old")]);
    }

    #[test]
    fn a_ref_is_read_as_a_local_branch_where_it_names_one() {
        assert_eq!(local_name("refs/heads/main"), "main");
        assert_eq!(local_name("heads/main"), "main");
        assert_eq!(local_name("main"), "main");
        assert_eq!(local_name("origin/main"), "origin/main");
    }

    #[test]
    fn gone_devices_say_what_of_them_is_left() {
        let data = PathBuf::from("/home/Library/Developer/CoreSimulator/Devices/AAAA");
        let both = devices_reason(Some(&data), true);
        assert!(
            both.contains("Android") && both.contains("iOS Simulator") && both.contains("/AAAA"),
            "{both}"
        );
        let simulator = devices_reason(Some(&data), false);
        assert!(
            !simulator.contains("Android") && simulator.contains("/AAAA"),
            "{simulator}"
        );
        let avd = devices_reason(None, true);
        assert!(avd.contains("Android") && !avd.contains("iOS"), "{avd}");
        let none = devices_reason(None, false);
        assert!(none.contains("written"), "{none}");
    }

    #[test]
    fn a_gone_browser_says_which_of_its_folders_are_left() {
        let profile = PathBuf::from("/data/browsers/7");
        let cache = PathBuf::from("/caches/browsers/7");
        let alone = browser_reason(std::slice::from_ref(&profile), &profile);
        assert!(alone.contains("signed in"), "{alone}");
        assert!(!alone.contains("cache"), "{alone}");
        let both = browser_reason(&[profile.clone(), cache.clone()], &profile);
        assert!(
            both.contains("signed in") && both.contains("/caches/browsers/7"),
            "{both}"
        );
        let left = browser_reason(&[cache], &profile);
        assert!(left.contains("cache") && !left.contains("holds"), "{left}");
    }
}
