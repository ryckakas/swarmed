//! Git access by shelling out to the `git` binary.
//!
//! A list of unknown length, of paths or branches, is read NUL-separated (`-z`). A command on a
//! repository's worktree records goes through `on_worktrees` (`worktrees_lock` says why).

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::error::{Error, Result};
use crate::hooks::{Inherited, inherit};

/// `git <args>` to run in `dir`, with what every git Swarmed runs has: no asking for a password
/// that nobody would type.
fn command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0");
    command
}

/// Runs `git <args>` in `dir` and returns trimmed stdout.
pub(crate) async fn git(dir: &Path, args: &[&str]) -> Result<String> {
    git_inheriting(dir, args, &[]).await
}

/// Runs `git <args>` in `dir` as [`git`] does, with `changes` made to the environment it
/// inherits.
pub(crate) async fn git_inheriting(
    dir: &Path,
    args: &[&str],
    changes: &[Inherited],
) -> Result<String> {
    let mut command = command(dir, args);
    inherit(&mut command, changes);
    let output = command.output().await?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(failed(args, &output.stderr))
    }
}

/// Runs `git <args>` in `dir` as [`git`] does, and returns its output byte for byte, untrimmed:
/// a patch, or paths that need not be UTF-8. With `stdin`, git reads that.
pub(crate) async fn git_bytes(
    dir: &Path,
    args: &[&str],
    stdin: Option<Vec<u8>>,
) -> Result<Vec<u8>> {
    output_of(command(dir, args), args, stdin).await
}

/// Runs `git <args>` in `dir` as [`git`] does, with what it prints written straight into
/// `file` and never held in memory: a file's contents, however large.
pub(crate) async fn git_into(dir: &Path, args: &[&str], file: std::fs::File) -> Result<()> {
    let child = command(dir, args)
        .stdin(Stdio::null())
        .stdout(file)
        .stderr(Stdio::piped())
        .spawn()?;
    let output = child.wait_with_output().await?;
    if output.status.success() {
        return Ok(());
    }
    Err(failed(args, &output.stderr))
}

/// What `command`, which runs `git <args>`, printed. `stdin` is written to it meanwhile, so
/// that neither pipe fills up and holds the other.
async fn output_of(mut command: Command, args: &[&str], stdin: Option<Vec<u8>>) -> Result<Vec<u8>> {
    let input = if stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    };
    let mut child = command
        .stdin(input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let pipe = child.stdin.take();
    // The pipe closes once written, which tells git the input has ended. A git that stops
    // reading early says why itself.
    let writing = async move {
        if let (Some(mut pipe), Some(stdin)) = (pipe, stdin) {
            pipe.write_all(&stdin).await.ok();
        }
    };
    let ((), output) = tokio::join!(writing, child.wait_with_output());
    let output = output?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    Err(failed(args, &output.stderr))
}

/// Git's failure of `git <args>`, in its own words.
fn failed(args: &[&str], stderr: &[u8]) -> Error {
    Error::Git {
        args: args.join(" "),
        stderr: String::from_utf8_lossy(stderr).trim().to_string(),
    }
}

/// A path as git printed it, byte for byte.
fn path_from(bytes: &[u8]) -> PathBuf {
    PathBuf::from(OsStr::from_bytes(bytes))
}

/// The repository a folder is in, as git finds it from there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Repository {
    /// The top level of the folder's own worktree (`--show-toplevel`): the repository's
    /// checkout, or one of its linked worktrees.
    pub(crate) top: PathBuf,
    /// The repository's main worktree, the first `git worktree list` names: where a linked
    /// worktree, Claude Code's `.claude/worktrees/*` among them, belongs.
    pub(crate) main: PathBuf,
    /// Whether the main worktree is a bare repository, with no checkout of its own.
    pub(crate) bare: bool,
}

/// How git, in English, begins to say that a folder is in no repository, having looked in every
/// folder above it, or up to a filesystem's boundary.
const IN_NONE: &str = "not a git repository (or any";

/// The repository `folder` is in, or `None` when git says it is in none. Any other failure,
/// such as a repository git will not read, is an error.
pub(crate) async fn repository_of(folder: &Path) -> Result<Option<Repository>> {
    let args = ["rev-parse", "--show-toplevel"];
    // In English, so that git's words for "in none" are known whatever language it speaks.
    let mut asked = command(folder, &args);
    asked.env("LC_ALL", "C");
    let top = match output_of(asked, &args, None).await {
        Ok(top) => path_from(top.strip_suffix(b"\n").unwrap_or(&top)),
        // Git looked in every folder above and found none. A `.git` file whose repository is
        // gone gets other words: `not a git repository: <gitdir>` from git 2.53, `gitfile does
        // not point to a valid repository: <path>` from git 2.56. Either is a repository git
        // cannot read now.
        Err(Error::Git { stderr, .. }) if stderr.contains(IN_NONE) => {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    // An older git says nothing from inside a repository's own git folder.
    if top.as_os_str().is_empty() {
        return Err(failed(&args, b"no worktree is here"));
    }
    let listed = worktrees_listed(&top).await?;
    let (main, bare) = main_worktree(&listed).unwrap_or_else(|| (top.clone(), false));
    Ok(Some(Repository { top, main, bare }))
}

/// Whether git ignores the file or folder `name` of the folder `dir`, as the repository `dir` is
/// in sees it: by its `.gitignore` files, its `info/exclude` and the user's own excludes. A
/// file git tracks is not ignored, and nothing is in a folder in no repository.
///
/// `name` may be a path below `dir`, of which nothing need be there any more: git goes by the
/// words of the path. Beyond a link, or in a submodule, it does not say, which is an error.
///
/// `check-ignore` takes no `--literal-pathspecs`, and matches a `*` or `?` in a name as the
/// character it is anyway. The name is asked as `./<name>`, so that one that starts with `:` is
/// not read as pathspec magic.
pub(crate) async fn check_ignore(dir: &Path, name: &str) -> Result<bool> {
    let named = format!("./{name}");
    let args = ["check-ignore", "--quiet", "--", named.as_str()];
    let mut asked = command(dir, &args);
    // In English, so that git's words for "in none" are known whatever language it speaks.
    asked.env("LC_ALL", "C").stdin(Stdio::null());
    let output = asked.output().await?;
    match output.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ if String::from_utf8_lossy(&output.stderr).contains(IN_NONE) => Ok(false),
        _ => Err(failed(&args, &output.stderr)),
    }
}

/// What `git worktree list --porcelain -z` prints in the repository at `repo`, byte for byte,
/// under the repository's lock as [`on_worktrees`] takes it.
async fn worktrees_listed(repo: &Path) -> Result<Vec<u8>> {
    let lock = worktrees_lock(repo);
    let _one_at_a_time = lock.lock().await;
    git_bytes(repo, &["worktree", "list", "--porcelain", "-z"], None).await
}

/// The first worktree `listed` names, the repository's main one, and whether it is bare.
fn main_worktree(listed: &[u8]) -> Option<(PathBuf, bool)> {
    let mut fields = listed.split(|byte| *byte == 0);
    let path = fields.next()?.strip_prefix(b"worktree ")?;
    let mut record = fields.take_while(|field| !field.is_empty());
    let bare = record.any(|field| field == b"bare");
    Some((path_from(path), bare))
}

/// Where a folder's `HEAD` is, as a new task copied from it needs to know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FolderHead {
    /// The commit it is on; `None` while its branch has none yet (an unborn `HEAD`).
    pub(crate) commit: Option<String>,
    /// The local branch it is on; `None` when it is on none (a detached `HEAD`).
    pub(crate) branch: Option<String>,
}

/// Where `HEAD` is in the worktree that holds `folder`.
pub(crate) async fn head_of(folder: &Path) -> Result<FolderHead> {
    let named = quietly(git(folder, &["symbolic-ref", "--quiet", "HEAD"]).await)?;
    let branch = named.and_then(|name| name.strip_prefix("refs/heads/").map(String::from));
    let commit = ["rev-parse", "--verify", "--quiet", "HEAD^{commit}"];
    let commit = quietly(git(folder, &commit).await)?;
    Ok(FolderHead { commit, branch })
}

/// What git printed, or `None` when it failed without a word, as `--quiet` makes it do for a
/// ref that is not there.
fn quietly(said: Result<String>) -> Result<Option<String>> {
    match said {
        Ok(printed) => Ok(Some(printed)),
        Err(Error::Git { stderr, .. }) if stderr.is_empty() => Ok(None),
        Err(error) => Err(error),
    }
}

/// What a `git diff` of a folder Swarmed only reads begins with, so that git writes nothing
/// there. A file touched but not changed has `git diff` refresh the index and write it, which
/// `diff.autoRefreshIndex` off stops; `--no-optional-locks` alone does not (git 2.53), but
/// stops what else may write when it can, such as an untracked cache.
const READ_ONLY: [&str; 3] = ["--no-optional-locks", "-c", "diff.autoRefreshIndex=false"];

/// What has `git diff` print a unified diff of its own, whatever the user's git is set up with: a
/// file's own lines, in no colours, its paths after `a/` and `b/`.
///
/// A branch's `.gitattributes` can name any diff driver the user has, and `diff.external` takes
/// every file. Without these, looking at a branch's changes would run that program, and what it
/// printed would be no diff whose lines can be counted.
pub(crate) const OWN_DIFF: [&str; 5] = [
    "--no-ext-diff",
    "--no-textconv",
    "--no-color",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

/// The changes of the worktree at `top` since `commit`, staged or not, as a patch that
/// [`apply_patch`] applies byte for byte: binary files whole, each blob by its full name, git's
/// own ([`OWN_DIFF`]) with three lines of context, whatever a user's `diff.context` says. The
/// worktree is only read ([`READ_ONLY`]).
pub(crate) async fn diff_binary(top: &Path, commit: &str) -> Result<Vec<u8>> {
    let patch = ["diff", "--binary", "-U3", "--full-index"];
    let args = [&READ_ONLY[..], &patch, &OWN_DIFF, &[commit, "--"]].concat();
    git_bytes(top, &args, None).await
}

/// Applies `patch`, as [`diff_binary`] made it, to the files of the worktree at `worktree`,
/// leaving it unstaged. An empty patch changes nothing, and git is not asked.
pub(crate) async fn apply_patch(worktree: &Path, patch: Vec<u8>) -> Result<()> {
    if patch.is_empty() {
        return Ok(());
    }
    let args = ["apply", "--binary", "--whitespace=nowarn"];
    git_bytes(worktree, &args, Some(patch)).await.map(drop)
}

/// The submodules of the worktree at `top` that differ from `commit`: moved to another commit,
/// or changed inside, which no patch carries. Files git does not track inside one do not
/// count. Only read ([`READ_ONLY`]).
pub(crate) async fn submodules_changed(top: &Path, commit: &str) -> Result<Vec<PathBuf>> {
    let args = [
        READ_ONLY[0],
        READ_ONLY[1],
        READ_ONLY[2],
        "diff",
        "--raw",
        "-z",
        "--no-renames",
        "--ignore-submodules=untracked",
        commit,
        "--",
    ];
    Ok(gitlinks(&git_bytes(top, &args, None).await?))
}

/// The paths of `listed`, as `git diff --raw -z --no-renames` prints it, that are a submodule
/// on either side: of mode `160000`.
fn gitlinks(listed: &[u8]) -> Vec<PathBuf> {
    let mut fields = listed.split(|byte| *byte == 0);
    let mut found = Vec::new();
    while let Some(record) = fields.next().filter(|record| !record.is_empty()) {
        let Some(path) = fields.next() else {
            break;
        };
        let record = record.strip_prefix(b":").unwrap_or(record);
        let mut modes = record.split(|byte| *byte == b' ').take(2);
        if modes.any(|mode| mode == b"160000") {
            found.push(path_from(path));
        }
    }
    found
}

/// The files of the worktree at `top` that git does not track and does not ignore, with the
/// tracked ones too if `with_cached`: each path relative to `top`, as it is, once, sorted. Only
/// read: git is told to write nothing it might, such as an untracked cache.
pub(crate) async fn untracked_z(top: &Path, with_cached: bool) -> Result<Vec<PathBuf>> {
    let mut args = vec![
        "--no-optional-locks",
        "ls-files",
        "-z",
        "--others",
        "--exclude-standard",
    ];
    if with_cached {
        args.push("--cached");
    }
    let listed = git_bytes(top, &args, None).await?;
    let fields = listed
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty());
    let mut paths: Vec<PathBuf> = fields.map(path_from).collect();
    paths.sort_unstable();
    paths.dedup();
    Ok(paths)
}

/// The lock that keeps a repository's worktree records to one git at a time in this process.
///
/// Git writes a new worktree's records under `.git/worktrees/<name>/` file by file, and a git
/// that reads them meanwhile, as another `worktree add` does to see which branches are checked
/// out, dies on one it finds still empty: "failed to read .git/worktrees/<name>/commondir".
/// Tasks created at once in one repository failed so.
fn worktrees_lock(repo: &Path) -> Arc<tokio::sync::Mutex<()>> {
    type Locks = Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>;
    static LOCKS: OnceLock<Locks> = OnceLock::new();
    let key = std::fs::canonicalize(repo).unwrap_or_else(|_| repo.to_path_buf());
    let mut locks = crate::lock(LOCKS.get_or_init(Locks::default));
    Arc::clone(locks.entry(key).or_default())
}

/// Runs `git <args>` in the repository at `repo` as [`git`] does, for a command that writes or
/// reads its worktrees' records: none other of those runs meanwhile in this process.
async fn on_worktrees(repo: &Path, args: &[&str]) -> Result<String> {
    let lock = worktrees_lock(repo);
    let _one_at_a_time = lock.lock().await;
    git(repo, args).await
}

/// Switches the worktree at `worktree`, of the repository at `repo`, to `branch`. Under the
/// repository's lock: git reads every worktree's records to refuse a branch that is checked
/// out in another, as `worktree add` does, and would die on one a task being created is
/// still writing.
pub(crate) async fn switch(repo: &Path, worktree: &Path, branch: &str) -> Result<()> {
    let lock = worktrees_lock(repo);
    let _one_at_a_time = lock.lock().await;
    git(worktree, &["switch", "--quiet", branch])
        .await
        .map(drop)
}

/// Where a worktree's `HEAD` is: on a branch, or on none (`None`, a detached `HEAD`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Head(pub(crate) Option<String>);

/// Where a worktree's `HEAD` is, asked of git without waiting on a runtime: for code that runs
/// after every tool call, where the answer is needed before anything else is done. `None`
/// when git cannot tell.
pub(crate) fn head_now(worktree: &Path) -> Option<Head> {
    // A folder that is no repository's top level, such as a chat's, is on no branch, even
    // inside a repository of the user's own (a home folder kept in git): git would answer for
    // that one.
    if !worktree.join(".git").exists() {
        return None;
    }
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(worktree)
        .args(["branch", "--show-current"])
        .output()
        .ok()?;
    let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();
    output
        .status
        .success()
        .then(|| Head((!branch.is_empty()).then_some(branch)))
}

/// What `git <args>` prints in `dir` to a program Swarmed starts with `env` on top of the `PATH`
/// it gives everything it starts and of what that inherits, `inherited` changed: the git is the
/// one that program finds. `None` if it fails. Asked without waiting on a runtime.
pub(crate) fn printed_to(
    (inherited, env): (&[Inherited], &[(String, String)]),
    dir: &Path,
    args: &[&str],
) -> Option<String> {
    let mut command = Command::new("git");
    command.env("PATH", crate::shellenv::path());
    inherit(&mut command, inherited);
    command
        .args(args)
        .current_dir(dir)
        .envs(env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::null());
    let output = command.as_std_mut().output().ok()?;
    let printed = output.status.success().then_some(output.stdout)?;
    Some(String::from_utf8_lossy(&printed).trim().to_string())
}

/// The first two numbers of what `git version` printed.
pub(crate) fn version_in(printed: &str) -> Option<(u32, u32)> {
    let version = printed.strip_prefix("git version ")?;
    let mut numbers = version.split('.').map(|number| number.trim().parse().ok());
    Some((numbers.next()??, numbers.next()??))
}

/// Why git would not take `name` as a branch's name, by its own rules
/// (`git check-ref-format --branch`), or `None` when it would. Asked without waiting on a
/// runtime: it needs no repository, and settings are saved from threads that have none.
///
/// Run inside a repository, git reads `@{-1}` and the like as the branch they stand for there
/// and prints that one. A name it prints back as another is no name: the branch made under
/// it would not be the one recorded.
pub(crate) fn branch_name_problem(name: &str) -> Result<Option<String>> {
    let output = std::process::Command::new("git")
        .args(["check-ref-format", "--branch", name])
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()?;
    if output.status.success() {
        let printed = String::from_utf8_lossy(&output.stdout);
        let another = printed.trim() != name;
        return Ok(another.then(|| format!("'{name}' is not a valid branch name")));
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let said = said.trim();
    let reason = said.strip_prefix("fatal: ").unwrap_or(said);
    Ok(Some(reason.to_string()))
}

/// The branch a worktree is on, or none when it is on no branch (a detached `HEAD`).
pub(crate) async fn current_branch(worktree: &Path) -> Result<Option<String>> {
    let branch = git(worktree, &["branch", "--show-current"]).await?;
    Ok((!branch.is_empty()).then_some(branch))
}

/// The top-level directory of the repository containing `path`.
pub(crate) async fn repo_root(path: &Path) -> Result<PathBuf> {
    match git(path, &["rev-parse", "--show-toplevel"]).await {
        Ok(root) => Ok(root.into()),
        Err(Error::Git { .. } | Error::Io(_)) => Err(Error::NotARepo(path.to_path_buf())),
        Err(e) => Err(e),
    }
}

/// Whether the repository has any remote.
async fn has_remote(repo: &Path) -> Result<bool> {
    Ok(!git(repo, &["remote"]).await?.is_empty())
}

/// Fetches from the remote if there is one. A failed fetch (offline) is not an error:
/// the task then branches from whatever is known locally.
pub(crate) async fn fetch(repo: &Path) -> Result<bool> {
    if !has_remote(repo).await? {
        return Ok(false);
    }
    Ok(git(repo, &["fetch", "--quiet", "--prune"]).await.is_ok())
}

/// Fetches from `remote` alone, as [`fetch`] does from the default one: a failed fetch
/// (offline, or no such remote) is no error, and what is known locally is used.
pub(crate) async fn fetch_remote(repo: &Path, remote: &str) -> bool {
    git(repo, &["fetch", "--quiet", "--prune", remote])
        .await
        .is_ok()
}

/// The remotes of a repository, each with the address it fetches from.
pub(crate) async fn remotes(repo: &Path) -> Result<Vec<(String, String)>> {
    let names = git(repo, &["remote"]).await?;
    let mut remotes = Vec::new();
    for name in names.lines().map(str::trim).filter(|name| !name.is_empty()) {
        if let Ok(url) = git(repo, &["remote", "get-url", name]).await {
            remotes.push((name.to_string(), url));
        }
    }
    Ok(remotes)
}

/// The commit `name` resolves to.
pub(crate) async fn commit_of(repo: &Path, name: &str) -> Result<String> {
    git(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{name}^{{commit}}"),
        ],
    )
    .await
}

/// Whether commit `older` is an ancestor of `newer`, or the same commit.
pub(crate) async fn is_ancestor(repo: &Path, older: &str, newer: &str) -> bool {
    git(repo, &["merge-base", "--is-ancestor", older, newer])
        .await
        .is_ok()
}

/// Moves local branch `branch` to `to`. Under the repository's lock: git refuses a branch a
/// worktree has checked out, which it reads their records to tell.
pub(crate) async fn branch_move(repo: &Path, branch: &str, to: &str) -> Result<()> {
    on_worktrees(repo, &["branch", "--force", branch, to]).await?;
    Ok(())
}

/// Fetches `what` from `remote` into the new local branch `branch`
/// (`git fetch <remote> <what>:refs/heads/<branch>`): no remote is added, and the repository's
/// configuration stays as it is. Under the repository's lock, since git reads every worktree's
/// records to refuse a branch one of them has checked out.
pub(crate) async fn fetch_into(repo: &Path, remote: &str, what: &str, branch: &str) -> Result<()> {
    let refspec = format!("{what}:refs/heads/{branch}");
    on_worktrees(repo, &["fetch", "--quiet", "--no-tags", remote, &refspec]).await?;
    Ok(())
}

/// The ref new tasks branch from: `origin/<default>` when a remote exists, otherwise the
/// branch currently checked out in the main repo.
pub(crate) async fn default_base(repo: &Path) -> Result<String> {
    if let Ok(head) = git(
        repo,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .await
    {
        return Ok(head);
    }
    for candidate in ["origin/main", "origin/master"] {
        if ref_exists(repo, candidate).await {
            return Ok(candidate.to_string());
        }
    }
    git(repo, &["symbolic-ref", "--short", "HEAD"]).await
}

/// Gives a repository that has no commit yet a first, empty one on its current branch, so
/// that tasks have something in common to branch from. One that has commits is left alone.
///
/// The commit is made directly from an empty tree: whatever is in the working tree or staged
/// there stays exactly as it is, and is not swept into the commit.
pub(crate) async fn ensure_first_commit(repo: &Path) -> Result<()> {
    if ref_exists(repo, "HEAD").await {
        return Ok(());
    }
    let branch = git(repo, &["symbolic-ref", "HEAD"]).await?;
    let tree = git(repo, &["hash-object", "-t", "tree", "/dev/null"]).await?;
    let commit = git(repo, &["commit-tree", &tree, "-m", "Initial commit"]).await?;
    git(repo, &["update-ref", &branch, &commit]).await.map(drop)
}

/// Whether `name` resolves to a commit.
pub(crate) async fn ref_exists(repo: &Path, name: &str) -> bool {
    git(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{name}^{{commit}}"),
        ],
    )
    .await
    .is_ok()
}

/// Whether a local branch called `branch` exists.
pub(crate) async fn local_branch_exists(repo: &Path, branch: &str) -> bool {
    is_ref(repo, &format!("refs/heads/{branch}")).await
}

/// Whether `name` is a ref by exactly that name, `refs/heads/main`. Unlike [`ref_exists`],
/// which takes anything git reads as a commit, `refs/heads/main~1` is none.
pub(crate) async fn is_ref(repo: &Path, name: &str) -> bool {
    git(repo, &["show-ref", "--verify", "--quiet", name])
        .await
        .is_ok()
}

/// The short names of every branch here and on any remote, as last fetched: `main`, and
/// `feature` for `origin/feature`. A new branch would collide with any of them, with a
/// remote one as soon as it is pushed.
pub(crate) async fn branch_names(repo: &Path) -> Result<HashSet<String>> {
    let local = git(
        repo,
        &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
    )
    .await?;
    let remote = git(
        repo,
        &[
            "for-each-ref",
            "--format=%(refname:lstrip=3)",
            "refs/remotes",
        ],
    )
    .await?;
    let names = local.lines().chain(remote.lines()).map(str::trim);
    Ok(names
        .filter(|name| !name.is_empty())
        .map(String::from)
        .collect())
}

/// Whether `name` is the local branch `branch`, however it is worded.
pub(crate) async fn names_branch(repo: &Path, name: &str, branch: &str) -> Result<bool> {
    let full = git(repo, &["rev-parse", "--symbolic-full-name", name]).await?;
    Ok(full == format!("refs/heads/{branch}"))
}

/// How many commits of local branch `branch` exist nowhere else: on neither `base` nor any
/// remote branch, nor, for a task on a fork's pull request, the commit `fetched` into it and
/// those before it. None means deleting the branch loses nothing.
pub(crate) async fn commits_only_on(
    repo: &Path,
    branch: &str,
    base: &str,
    fetched: Option<&str>,
) -> Result<u32> {
    let local = format!("refs/heads/{branch}");
    let mut args = vec!["rev-list", "--count", &local, "--not", base, "--remotes"];
    args.extend(fetched);
    let count = git(repo, &args).await?;
    Ok(count.trim().parse().unwrap_or(0))
}

/// Creates a worktree at `path` on a new branch `branch` starting at `base`.
pub(crate) async fn worktree_add_new(
    repo: &Path,
    path: &Path,
    branch: &str,
    base: &str,
) -> Result<()> {
    let path = path.to_string_lossy();
    on_worktrees(
        repo,
        &[
            "worktree",
            "add",
            "--quiet",
            "--no-track",
            "-b",
            branch,
            &path,
            base,
        ],
    )
    .await?;
    Ok(())
}

/// Creates a worktree at `path` for a branch that already exists locally or on the remote.
pub(crate) async fn worktree_add_existing(repo: &Path, path: &Path, branch: &str) -> Result<()> {
    let path = path.to_string_lossy();
    on_worktrees(repo, &["worktree", "add", "--quiet", &path, branch]).await?;
    Ok(())
}

/// Creates a worktree at `path` on a new local branch `branch` that tracks `upstream`, a
/// remote branch: what `git worktree add <path> <branch>` does by itself when exactly one
/// remote has such a branch, here for the one named.
pub(crate) async fn worktree_add_tracking(
    repo: &Path,
    path: &Path,
    branch: &str,
    upstream: &str,
) -> Result<()> {
    let path = path.to_string_lossy();
    on_worktrees(
        repo,
        &[
            "worktree", "add", "--quiet", "--track", "-b", branch, &path, upstream,
        ],
    )
    .await?;
    Ok(())
}

/// Removes a worktree. Always forced: `teardown` may leave ignored files behind (dependencies,
/// build output), and the caller has already checked for real work.
pub(crate) async fn worktree_remove(repo: &Path, path: &Path) -> Result<()> {
    on_worktrees(
        repo,
        &["worktree", "remove", "--force", &path.to_string_lossy()],
    )
    .await?;
    Ok(())
}

/// Has git forget the worktrees whose folder is gone.
pub(crate) async fn worktree_prune(repo: &Path) -> Result<()> {
    on_worktrees(repo, &["worktree", "prune"]).await?;
    Ok(())
}

/// Whether git still knows `path` as a worktree. Not when the repository's record of it is
/// gone, as a removal that failed halfway leaves it, nor when what git finds is a repository
/// in a folder above it.
pub(crate) async fn worktree_known(path: &Path) -> bool {
    let Ok(top) = git(path, &["rev-parse", "--show-toplevel"]).await else {
        return false;
    };
    let real = |path: &Path| std::fs::canonicalize(path).ok();
    real(path).is_some_and(|path| real(Path::new(top.trim())) == Some(path))
}

/// One worktree git keeps a record of, as `git worktree list` gives it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct WorktreeRecord {
    /// Where git has it.
    pub(crate) path: PathBuf,
    /// The local branch checked out in it; `None` when it is on none.
    pub(crate) branch: Option<String>,
    /// Whether its folder is gone, so that `git worktree prune` would forget it.
    pub(crate) prunable: bool,
    /// Whether it is locked, which keeps git from forgetting it even when its folder is gone.
    pub(crate) locked: bool,
}

/// Every worktree of the repository at `repo`, its own checkout first.
pub(crate) async fn worktree_list(repo: &Path) -> Result<Vec<WorktreeRecord>> {
    let listed = on_worktrees(repo, &["worktree", "list", "--porcelain", "-z"]).await?;
    Ok(worktree_records(&listed))
}

/// What `git worktree list --porcelain -z` printed, as records: each begins with its path,
/// and every line of it is a field of its own, so that a path may hold anything.
fn worktree_records(listed: &str) -> Vec<WorktreeRecord> {
    let mut records: Vec<WorktreeRecord> = Vec::new();
    for field in crate::changes::nul_separated(listed) {
        if let Some(path) = field.strip_prefix("worktree ") {
            records.push(WorktreeRecord {
                path: PathBuf::from(path),
                ..WorktreeRecord::default()
            });
            continue;
        }
        let Some(record) = records.last_mut() else {
            continue;
        };
        let (name, _) = field.split_once(' ').unwrap_or((field, ""));
        match name {
            "branch" => {
                let branch = field.trim_start_matches("branch ");
                record.branch = branch.strip_prefix("refs/heads/").map(String::from);
            }
            "prunable" => record.prunable = true,
            "locked" => record.locked = true,
            _ => {}
        }
    }
    records
}

/// How many commits of the worktree's `HEAD` are on no branch and no remote: what a worktree
/// on no branch would take with it. None for one on a branch, which keeps its commits.
pub(crate) async fn commits_on_no_branch(worktree: &Path) -> Result<u32> {
    let count = git(
        worktree,
        &[
            "rev-list",
            "--count",
            "HEAD",
            "--not",
            "--branches",
            "--remotes",
        ],
    )
    .await?;
    Ok(count.trim().parse().unwrap_or(0))
}

/// Deletes a local branch, merged or not. Git reads the worktrees' records first, to refuse a
/// branch one of them has checked out.
pub(crate) async fn branch_delete(repo: &Path, branch: &str) -> Result<()> {
    on_worktrees(repo, &["branch", "-D", branch]).await?;
    Ok(())
}

/// Whether the worktree has modified, staged or untracked files.
pub(crate) async fn is_dirty(worktree: &Path) -> Result<bool> {
    Ok(!git(worktree, &["status", "--porcelain"]).await?.is_empty())
}

/// Commits on the worktree's branch that exist nowhere else: not on its upstream if it has
/// one, otherwise not on `base`. For a task on a fork's pull request, whose branch has no
/// upstream, nor on the commit `fetched` into it, those before it, or a remote.
pub(crate) async fn unpushed_commits(
    worktree: &Path,
    base: &str,
    fetched: Option<&str>,
) -> Result<u32> {
    let upstream = git(
        worktree,
        &[
            "rev-parse",
            "--abbrev-ref",
            "--symbolic-full-name",
            "@{upstream}",
        ],
    )
    .await;
    let range = match (upstream, fetched) {
        (Ok(upstream), _) => vec![format!("{upstream}..HEAD")],
        // A fork's head fetched into a branch with no upstream: what the task added since,
        // unless a remote has it.
        (Err(_), Some(fetched)) => ["HEAD", "--not", fetched, base, "--remotes"]
            .map(String::from)
            .into(),
        (Err(_), None) => vec![format!("{base}..HEAD")],
    };
    let mut args = vec!["rev-list", "--count"];
    args.extend(range.iter().map(String::as_str));
    let count = git(worktree, &args).await?;
    Ok(count.parse().unwrap_or(0))
}

/// The branches a new worktree could check out: local branches and remote branches by their
/// short name, without the ones another worktree already has checked out. Sorted.
pub(crate) async fn available_branches(repo: &Path) -> Result<Vec<String>> {
    let local = git(
        repo,
        &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
    )
    .await?;
    // `lstrip=3` drops `refs/remotes/<remote>/`, which leaves the name `git worktree add`
    // resolves to a new tracking branch.
    let remote = git(
        repo,
        &[
            "for-each-ref",
            "--format=%(refname:lstrip=3)",
            "refs/remotes",
        ],
    )
    .await?;
    let worktrees = on_worktrees(repo, &["worktree", "list", "--porcelain"]).await?;
    let taken: Vec<&str> = worktrees
        .lines()
        .filter_map(|line| line.strip_prefix("branch refs/heads/"))
        .collect();
    let mut branches: Vec<String> = local
        .lines()
        .chain(remote.lines())
        .filter(|name| !name.is_empty() && *name != "HEAD" && !taken.contains(name))
        .map(String::from)
        .collect();
    branches.sort_unstable();
    branches.dedup();
    Ok(branches)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_read_from_what_every_git_prints() {
        assert_eq!(version_in("git version 2.53.0\n"), Some((2, 53)));
        assert_eq!(
            version_in("git version 2.39.5 (Apple Git-154)\n"),
            Some((2, 39))
        );
        assert_eq!(version_in("git version 2.54\n"), Some((2, 54)));
        assert_eq!(version_in("git version unknown\n"), None);
        assert_eq!(version_in(""), None);
    }

    #[test]
    fn worktree_records_are_read_field_by_field() {
        let listed = "worktree /r\0HEAD abc\0branch refs/heads/main\0\0\
                      worktree /w/a b\nc\0HEAD def\0detached\0\0\
                      worktree /w/gone\0HEAD 123\0branch refs/heads/feature/x\0\
                      prunable gitdir file points to non-existent location\0\0\
                      worktree /w/away\0HEAD 456\0branch refs/heads/b\0locked\0prunable\0\0";
        let records = worktree_records(listed);
        let path = |at: usize| records[at].path.to_string_lossy().into_owned();
        assert_eq!(records.len(), 4);
        assert_eq!(records[0].branch.as_deref(), Some("main"));
        // A path is taken whole, a line break in it included.
        assert_eq!(path(1), "/w/a b\nc");
        assert_eq!(records[1].branch, None);
        assert!(!records[1].prunable);
        assert_eq!(records[2].branch.as_deref(), Some("feature/x"));
        assert!(records[2].prunable && !records[2].locked);
        assert!(records[3].prunable && records[3].locked);
    }

    #[test]
    fn a_folder_inside_a_repository_is_on_no_branch_of_its_own() {
        let home = tempfile::tempdir().expect("test setup");
        let made = std::process::Command::new("git")
            .arg("-C")
            .arg(home.path())
            .args(["init", "--quiet", "--initial-branch", "main"])
            .status()
            .expect("git runs");
        assert!(made.success());
        let chat = home.path().join("swarmed/.chats/question");
        std::fs::create_dir_all(&chat).expect("test setup");

        // The repository's own top level is on its branch; a folder in it answers nothing.
        assert_eq!(head_now(home.path()), Some(Head(Some("main".to_string()))));
        assert_eq!(head_now(&chat), None);
    }

    /// Runs `git <args>` in `dir` as a user with a name would, and says what it printed.
    fn run(dir: &Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .output()
            .expect("git runs");
        assert!(output.status.success(), "git {args:?} failed");
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    #[tokio::test]
    async fn a_head_is_told_on_a_branch_detached_and_before_any_commit() {
        let dir = tempfile::tempdir().expect("test setup");
        let repo = dir.path();
        run(repo, &["init", "--quiet", "--initial-branch", "main"]);

        let unborn = head_of(repo).await.expect("reads");
        let main = Some("main".to_string());
        assert_eq!((unborn.commit, unborn.branch), (None, main.clone()));

        run(repo, &["commit", "--quiet", "--allow-empty", "-m", "first"]);
        let commit = Some(run(repo, &["rev-parse", "HEAD"]));
        let on_main = head_of(repo).await.expect("reads");
        assert_eq!((on_main.commit, on_main.branch), (commit.clone(), main));

        run(repo, &["switch", "--quiet", "--detach"]);
        let detached = head_of(repo).await.expect("reads");
        assert_eq!((detached.commit, detached.branch), (commit, None));
    }

    #[tokio::test]
    async fn git_bytes_reads_its_input_and_keeps_its_output_whole() {
        let dir = tempfile::tempdir().expect("test setup");
        let input = Some(b"hello\n".to_vec());
        let hashed = git_bytes(dir.path(), &["hash-object", "--stdin"], input)
            .await
            .expect("hashes");
        assert_eq!(hashed, b"ce013625030ba8dba906f756967f9e9ca394464a\n");

        let refused = git_bytes(dir.path(), &["no-such-command"], None).await;
        assert!(matches!(refused, Err(Error::Git { .. })), "{refused:?}");
    }

    /// Those of `names` that git ignores in the folder `dir`, as [`check_ignore`] says.
    async fn ignored_of<'a>(dir: &Path, names: &[&'a str]) -> Vec<&'a str> {
        let mut said = Vec::new();
        for name in names {
            said.push((*name, check_ignore(dir, name).await.expect("asks")));
        }
        said.into_iter()
            .filter_map(|(name, ignored)| ignored.then_some(name))
            .collect()
    }

    #[tokio::test]
    async fn whether_a_file_is_ignored_is_asked_by_its_name_as_it_is() {
        let dir = tempfile::tempdir().expect("test setup");
        let repo = dir.path();
        run(repo, &["init", "--quiet", "--initial-branch", "main"]);
        let ignore = ".env\na\\*b\n:secret\nbuild/\nkept.log\n";
        std::fs::write(repo.join(".gitignore"), ignore).expect("test setup");
        std::fs::create_dir_all(repo.join("build/out")).expect("test setup");
        let files = [
            ".env",
            "a*b",
            "acb",
            ":secret",
            "kept.log",
            "build/out/a.txt",
        ];
        let written = files.map(|file| std::fs::write(repo.join(file), "x"));
        assert!(written.iter().all(std::io::Result::is_ok), "{written:?}");
        run(repo, &["add", ".gitignore"]);
        run(repo, &["add", "--force", "kept.log"]);

        // A name's `*` is the character it is, and its `:` no pathspec magic. Not ignored: a
        // file git tracks, one nothing names, and a name that as a pattern would match some.
        let asked = [
            ".env",
            "a*b",
            ":secret",
            "build",
            "kept.log",
            "acb",
            "README.md",
            "*",
        ];
        let ignored = ignored_of(repo, &asked).await;
        assert_eq!(ignored, [".env", "a*b", ":secret", "build"]);
        // Asked in its own folder, of a file in a folder git ignores.
        assert_eq!(
            ignored_of(&repo.join("build/out"), &["a.txt"]).await,
            ["a.txt"]
        );
        // A folder in no repository has nothing ignored.
        let none = tempfile::tempdir().expect("test setup");
        let in_none = ignored_of(none.path(), &[".env"]).await;
        assert_eq!(in_none, Vec::<&str>::new());
        // What git cannot answer is an error: a folder that is not there.
        let gone = check_ignore(&repo.join("gone"), "x").await;
        assert!(matches!(gone, Err(Error::Git { .. })), "{gone:?}");
    }

    #[tokio::test]
    async fn whether_a_path_that_is_gone_is_ignored_is_asked_from_above_it() {
        let dir = tempfile::tempdir().expect("test setup");
        let repo = dir.path();
        run(repo, &["init", "--quiet", "--initial-branch", "main"]);
        std::fs::write(repo.join(".gitignore"), ".env\nbuild/\n").expect("test setup");

        // Nothing of these is on the disk, nor their folders.
        let asked = ["config/.env", "build/out/a.txt", "config/a.txt"];
        let ignored = ignored_of(repo, &asked).await;
        assert_eq!(ignored, ["config/.env", "build/out/a.txt"]);
        // Beyond a link git does not say, ignored or not.
        std::os::unix::fs::symlink(repo, repo.join("link")).expect("links");
        let beyond = check_ignore(repo, "link/a.txt").await;
        assert!(matches!(beyond, Err(Error::Git { .. })), "{beyond:?}");
    }

    #[tokio::test]
    async fn untracked_paths_are_read_whole_and_ignored_ones_left_out() {
        let dir = tempfile::tempdir().expect("test setup");
        let repo = dir.path();
        run(repo, &["init", "--quiet", "--initial-branch", "main"]);
        std::fs::write(repo.join(".gitignore"), "*.log\n").expect("test setup");
        run(repo, &["add", ".gitignore"]);
        std::fs::create_dir(repo.join("deep")).expect("test setup");
        let files = ["a b\nc.txt", "deep/x", "noise.log"];
        let written = files.map(|file| std::fs::write(repo.join(file), "x"));
        assert!(written.iter().all(std::io::Result::is_ok), "{written:?}");

        let untracked = untracked_z(repo, false).await.expect("lists");
        assert_eq!(untracked, [PathBuf::from("a b\nc.txt"), "deep/x".into()]);
        let all = untracked_z(repo, true).await.expect("lists");
        let with_tracked = [".gitignore", "a b\nc.txt", "deep/x"].map(PathBuf::from);
        assert_eq!(all, with_tracked);
    }

    #[tokio::test]
    async fn a_folder_in_no_repository_is_in_none() {
        let dir = tempfile::tempdir().expect("test setup");
        let found = repository_of(dir.path()).await.expect("asks");
        assert_eq!(found, None);
    }

    /// Whether `found` is git's failure to read a repository, not that there is none: in
    /// whatever words this git says it, but those of finding none.
    fn unread(found: &Result<Option<Repository>>) -> bool {
        let Err(Error::Git { stderr, .. }) = found else {
            return false;
        };
        !stderr.contains(IN_NONE)
    }

    #[tokio::test]
    async fn a_git_file_whose_repository_is_gone_is_a_repository_git_cannot_read() {
        let dir = tempfile::tempdir().expect("test setup");
        let gone = dir.path().join("gone/.git/worktrees/x");
        let worktree = dir.path().join("worktree");
        std::fs::create_dir_all(worktree.join("src")).expect("test setup");
        let link = format!("gitdir: {}\n", gone.display());
        std::fs::write(worktree.join(".git"), link).expect("test setup");
        let at_top = repository_of(&worktree).await;
        assert!(unread(&at_top), "{at_top:?}");
        let inside = repository_of(&worktree.join("src")).await;
        assert!(unread(&inside), "{inside:?}");
    }

    #[test]
    fn a_submodule_is_told_by_its_mode_on_either_side() {
        let listed = b":160000 160000 aaa bbb M\0lib\0:100644 100644 ccc 000 M\0r\0\
                       :000000 160000 000 ddd A\0new sub\0:160000 000000 eee 000 D\0old\0";
        let found = gitlinks(listed);
        assert_eq!(found, ["lib", "new sub", "old"].map(PathBuf::from));
        assert_eq!(gitlinks(b""), Vec::<PathBuf>::new());
    }

    #[test]
    fn the_main_worktree_is_the_first_listed_and_may_be_bare() {
        let listed = b"worktree /r/x.git\0bare\0\0worktree /w/a\0HEAD abc\0branch b\0\0";
        assert_eq!(main_worktree(listed), Some(("/r/x.git".into(), true)));
        let listed = b"worktree /r\0HEAD abc\0branch refs/heads/main\0\0worktree /w\0bare\0\0";
        assert_eq!(main_worktree(listed), Some(("/r".into(), false)));
        assert_eq!(main_worktree(b""), None);
    }
}
