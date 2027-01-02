use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::accounts::Account;
use crate::agent::Auth;
use crate::error::{Error, Result};

/// Where Claude Code keeps what Swarmed reads of it, for one account (`accounts.rs`): its
/// config file and its folder. Only ever read.
///
/// For the main account, Claude Code's own sign-in, they are `~/.claude.json` and `~/.claude`
/// ([`Paths::claude_config`] and `.claude` beside it). For an account, both are in the
/// account's directory, as Claude Code keeps them under `CLAUDE_CONFIG_DIR`:
/// `<dir>/.claude.json` and `<dir>` itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClaudeDirs {
    /// Its config file, `.claude.json`: the user's MCP servers, what Claude Code knows of each
    /// folder, and when it last fetched the account's usage.
    pub(crate) config: PathBuf,
    /// Its folder: settings, skills, plugins, conversations and memories.
    pub(crate) home: PathBuf,
}

/// Where Swarmed keeps its own files. Nothing is ever written into a project's repo.
#[derive(Debug, Clone)]
pub struct Paths {
    /// Database and per-project config files.
    pub data_dir: PathBuf,
    /// Parent of all task worktrees: `<worktrees_root>/<project>/<task>`.
    pub worktrees_root: PathBuf,
    /// Claude Code's own config file, which is only ever read: it lists the user's MCP servers,
    /// and says when Claude Code last fetched the account's usage.
    pub claude_config: PathBuf,
    /// Codex's own config file, which is only ever read, to show the MCP servers it lists.
    pub codex_config: PathBuf,
    /// OpenCode's own configuration directory, which is only ever read, for the same reason
    /// and for the model it names as OpenCode's default, if any.
    pub opencode_config_dir: PathBuf,
    /// Grok Build's own config file, which is only ever read, to show the MCP servers it lists;
    /// its skills are in `skills` beside it.
    pub grok_config: PathBuf,
    /// Cursor's own `mcp.json`, which is only ever read, to show the MCP servers it lists; its
    /// skills are in `skills` beside it.
    pub cursor_mcp: PathBuf,
    /// Where Chrome keeps a profile's cache apart from the profile, on this platform; `None`
    /// where it keeps it inside.
    pub chrome_caches: Option<ChromeCaches>,
}

/// Chrome's rule for where a profile's cache goes.
///
/// A profile under `profiles` has it at the same path under `caches`, any other profile inside
/// itself. On macOS that is from
/// `~/Library/Application Support` to `~/Library/Caches`, on Linux from the XDG config home to
/// the XDG cache home, and on Windows never
/// (<https://chromium.googlesource.com/chromium/src/+/HEAD/docs/user_data_dir.md#user-cache-directory>).
/// Chromium, Edge and Brave follow the same rule.
///
/// The paths are compared by their parts, as Chrome compares them: a link is not followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChromeCaches {
    /// What a profile has to be under for its cache to be kept apart.
    pub profiles: PathBuf,
    /// Where those caches are kept instead.
    pub caches: PathBuf,
}

impl ChromeCaches {
    /// The rule on this platform, for the user whose home is `home`.
    fn for_platform(home: &Path) -> Option<Self> {
        if cfg!(windows) {
            return None;
        }
        if cfg!(target_os = "macos") {
            return Some(Self::macos(home));
        }
        // Chrome reads these as Swarmed does, from the environment it was started with.
        let (config, cache) = (
            std::env::var_os("XDG_CONFIG_HOME"),
            std::env::var_os("XDG_CACHE_HOME"),
        );
        Some(Self::xdg(home, config, cache))
    }

    /// The rule on macOS: from `~/Library/Application Support` to `~/Library/Caches`.
    fn macos(home: &Path) -> Self {
        let library = home.join("Library");
        Self {
            profiles: library.join("Application Support"),
            caches: library.join("Caches"),
        }
    }

    /// The rule on Linux, given `XDG_CONFIG_HOME` and `XDG_CACHE_HOME`: from the one to the
    /// other, `~/.config` and `~/.cache` for one that is unset or empty.
    fn xdg(home: &Path, config: Option<OsString>, cache: Option<OsString>) -> Self {
        let or_home = |value: Option<OsString>, otherwise: &str| {
            value
                .filter(|value| !value.is_empty())
                .map_or_else(|| home.join(otherwise), PathBuf::from)
        };
        Self {
            profiles: or_home(config, ".config"),
            caches: or_home(cache, ".cache"),
        }
    }

    /// Where the caches of profiles in `folder` are, if Chrome keeps them apart: never within
    /// `folder`, nor around it, so that nothing is counted or deleted twice.
    fn of(&self, folder: &Path) -> Option<PathBuf> {
        let within = folder.strip_prefix(&self.profiles).ok()?;
        let caches = self.caches.join(within);
        let apart = !caches.starts_with(folder) && !folder.starts_with(&caches);
        apart.then_some(caches)
    }
}

impl Paths {
    /// The default locations, overridable with `SWARMED_DATA_DIR`, `SWARMED_WORKTREES_DIR`,
    /// `SWARMED_CLAUDE_CONFIG`, `SWARMED_CODEX_CONFIG`, `SWARMED_OPENCODE_CONFIG_DIR`,
    /// `SWARMED_GROK_CONFIG` and `SWARMED_CURSOR_MCP`.
    pub fn from_env() -> Result<Self> {
        let home = std::env::home_dir().ok_or(Error::NoHome)?;
        let data_dir = std::env::var_os("SWARMED_DATA_DIR")
            .map_or_else(|| default_data_dir(&home), PathBuf::from);
        let worktrees_root = std::env::var_os("SWARMED_WORKTREES_DIR")
            .map_or_else(|| home.join("swarmed"), PathBuf::from);
        let claude_config = std::env::var_os("SWARMED_CLAUDE_CONFIG")
            .map_or_else(|| home.join(".claude.json"), PathBuf::from);
        let codex_config = std::env::var_os("SWARMED_CODEX_CONFIG")
            .map_or_else(|| home.join(".codex/config.toml"), PathBuf::from);
        let opencode_config_dir = std::env::var_os("SWARMED_OPENCODE_CONFIG_DIR")
            .map_or_else(|| home.join(".config/opencode"), PathBuf::from);
        let grok_config = std::env::var_os("SWARMED_GROK_CONFIG")
            .map_or_else(|| home.join(".grok/config.toml"), PathBuf::from);
        let cursor_mcp = std::env::var_os("SWARMED_CURSOR_MCP")
            .map_or_else(|| home.join(".cursor/mcp.json"), PathBuf::from);
        Ok(Self {
            data_dir,
            worktrees_root,
            claude_config,
            codex_config,
            opencode_config_dir,
            grok_config,
            cursor_mcp,
            chrome_caches: ChromeCaches::for_platform(&home),
        })
    }

    /// Claude Code's own folder for the main account, `.claude` beside its config file: what
    /// it keeps of each project and its records of the processes it runs. Only ever read.
    #[must_use]
    pub(crate) fn claude_home(&self) -> PathBuf {
        let home = self.claude_config.parent().unwrap_or_else(|| Path::new(""));
        home.join(".claude")
    }

    /// Where Claude Code keeps its files for `account`, or for the main account with `None`.
    /// An account of another agent's is none of Claude Code's: the main account's are given.
    #[must_use]
    pub(crate) fn claude_dirs(&self, account: Option<&Account>) -> ClaudeDirs {
        let account = account.filter(|account| account.agent == crate::CLAUDE);
        self.claude_dirs_in(account.map(|account| account.dir.as_path()))
    }

    /// Where Claude Code started with `auth` keeps its files: in the account's directory for an
    /// account's login, else the main account's, its own sign-in's, an API key's and the
    /// inherited environment's alike. What a session's start reads, so that it reads the files
    /// of the Claude Code it starts.
    #[must_use]
    pub(crate) fn claude_dirs_started(&self, auth: &Auth) -> ClaudeDirs {
        self.claude_dirs_in(auth.config_dir())
    }

    /// Where Claude Code keeps its files with its `CLAUDE_CONFIG_DIR` at `dir`, or the main
    /// account's for none.
    fn claude_dirs_in(&self, dir: Option<&Path>) -> ClaudeDirs {
        match dir {
            Some(dir) => ClaudeDirs {
                config: dir.join(".claude.json"),
                home: dir.to_path_buf(),
            },
            None => ClaudeDirs {
                config: self.claude_config.clone(),
                home: self.claude_home(),
            },
        }
    }

    /// Where Claude Code keeps its files for the main account, its own sign-in: what is read
    /// where no session or account asks.
    #[must_use]
    pub(crate) fn main_claude(&self) -> ClaudeDirs {
        self.claude_dirs(None)
    }

    /// The folder beside Claude Code's own config file, the user's home: where folders that
    /// several agents share are, such as `.agents/skills`, whatever account a session runs on.
    #[must_use]
    pub(crate) fn user_home(&self) -> &Path {
        self.claude_config.parent().unwrap_or_else(|| Path::new(""))
    }

    /// The SQLite database file.
    #[must_use]
    pub fn db_file(&self) -> PathBuf {
        self.data_dir.join("swarmed.db")
    }

    /// The file with the key phone apps know this data directory by (`phone_app.rs`).
    #[must_use]
    pub fn phone_host_key(&self) -> PathBuf {
        self.data_dir.join("phone-host.key")
    }

    /// The file with the key that pushes to phone apps are signed with (`phone_push.rs`).
    #[must_use]
    pub fn phone_push_key(&self) -> PathBuf {
        self.data_dir.join("phone-push.key")
    }

    /// The file with the name that agents other than Claude Code are given Swarmed's tool server
    /// under (`server_name.rs`).
    #[must_use]
    pub fn tool_server_name(&self) -> PathBuf {
        self.data_dir.join("tool-server.name")
    }

    /// The file that lists the ACP agents sessions can run on, besides Claude Code.
    #[must_use]
    pub fn agents_config(&self) -> PathBuf {
        self.data_dir.join("agents.toml")
    }

    /// The file that lists the MCP servers set up in Swarmed itself.
    #[must_use]
    pub fn mcp_config(&self) -> PathBuf {
        self.data_dir.join("mcp.toml")
    }

    /// The file with the prompts the user keeps to send again.
    #[must_use]
    pub fn templates(&self) -> PathBuf {
        self.data_dir.join("templates.toml")
    }

    /// The file with the user's own preferences, such as their editor.
    #[must_use]
    pub fn settings(&self) -> PathBuf {
        self.data_dir.join("settings.toml")
    }

    /// The file with the user's custom layout.
    #[must_use]
    pub fn custom_layout(&self) -> PathBuf {
        self.data_dir.join("layout.json")
    }

    /// The user's own stylesheet, which the window applies after its own (`stylesheet.rs`).
    #[must_use]
    pub fn stylesheet(&self) -> PathBuf {
        self.data_dir.join("style.css")
    }

    /// The home of the built-in repolore: its configuration, index and model
    /// (`builtin_mcp.rs`).
    #[must_use]
    pub fn repolore_home(&self) -> PathBuf {
        self.data_dir.join("repolore")
    }

    /// The file with the user's configuration of the terminal.
    #[must_use]
    pub fn terminal_config(&self) -> PathBuf {
        self.data_dir.join("terminal.json")
    }

    /// The local config file of `project`.
    #[must_use]
    pub fn project_config(&self, project: &str) -> PathBuf {
        self.data_dir
            .join("projects")
            .join(format!("{project}.toml"))
    }

    /// The file holding the environments of `project`, beside its config.
    #[must_use]
    pub fn project_environments(&self, project: &str) -> PathBuf {
        self.data_dir
            .join("projects")
            .join(format!("{project}.environments.toml"))
    }

    /// The file holding the actions that belong to `project` alone, beside its config.
    #[must_use]
    pub fn project_actions(&self, project: &str) -> PathBuf {
        self.data_dir
            .join("projects")
            .join(format!("{project}.actions.toml"))
    }

    /// The directory holding the notes on `project` and on its tasks.
    #[must_use]
    pub fn notes(&self, project: &str) -> PathBuf {
        self.data_dir.join("notes").join(project)
    }

    /// The text file holding the user's note on `project`, or on its `task` when one is named.
    #[must_use]
    pub fn note(&self, project: &str, task: Option<&str>) -> PathBuf {
        let notes = self.notes(project);
        match task {
            Some(task) => notes.join("tasks").join(format!("{task}.txt")),
            None => notes.join("note.txt"),
        }
    }

    /// The folder that holds every repository's guided readings of pull requests, one folder
    /// per repository (`guides.rs`).
    #[must_use]
    pub fn guides_root(&self) -> PathBuf {
        self.data_dir.join("guides")
    }

    /// The folder `project`'s guided readings of pull requests are kept in, one file per pull
    /// request, `<number>.json`.
    #[must_use]
    pub fn guides(&self, project: &str) -> PathBuf {
        self.guides_root().join(project)
    }

    /// The folder a session's tool server leaves the views it is given in.
    #[must_use]
    pub fn view_spool(&self, session: i64) -> PathBuf {
        self.data_dir.join("spool").join(session.to_string())
    }

    /// The folder that holds every session's images, pasted or returned by its tools, one
    /// folder per session.
    #[must_use]
    pub fn attachments_root(&self) -> PathBuf {
        self.data_dir.join("attachments")
    }

    /// The folder the images pasted into session `session`'s messages are kept in, and those
    /// its tools returned.
    #[must_use]
    pub fn attachments(&self, session: i64) -> PathBuf {
        self.attachments_root().join(session.to_string())
    }

    /// The folder that holds the images pasted for schedules into a new task, one folder per
    /// schedule (`schedules.rs`).
    #[must_use]
    pub fn schedules_root(&self) -> PathBuf {
        self.data_dir.join("schedules")
    }

    /// The folder the images pasted for schedule `schedule` are kept in until its run starts
    /// its task.
    #[must_use]
    pub fn schedule_images(&self, schedule: i64) -> PathBuf {
        self.schedules_root().join(schedule.to_string())
    }

    /// The folder that holds every task's checkpoints, one store each.
    #[must_use]
    pub fn checkpoints_root(&self) -> PathBuf {
        self.data_dir.join("checkpoints")
    }

    /// The store of the task with id `task`'s checkpoints: a bare git repository of
    /// Swarmed's own, which holds the trees of its worktree before and after each turn, and
    /// whatever of their files the task's repository has not got.
    #[must_use]
    pub fn checkpoints(&self, task: i64) -> PathBuf {
        self.checkpoints_root().join(task.to_string())
    }

    /// The store of the checkpoints group task `group_task`'s sessions take of member task
    /// `member_task`'s worktree: one of the group's task's own, inside its folder of
    /// [`Paths::checkpoints`], so that it goes with that task. Never the member's own store,
    /// which a Swarmed that knows nothing of these checkpoints would prune.
    #[must_use]
    pub fn group_checkpoints(&self, group_task: i64, member_task: i64) -> PathBuf {
        self.checkpoints(group_task).join(member_task.to_string())
    }

    /// The folder that holds every task's browser, one each.
    #[must_use]
    pub fn browsers_root(&self) -> PathBuf {
        self.data_dir.join("browsers")
    }

    /// The folder of the browser of the task with id `task`: its Chrome's profile, which holds
    /// what was signed in to there, and what its pages downloaded. The user's alone.
    #[must_use]
    pub fn browser(&self, task: i64) -> PathBuf {
        self.browsers_root().join(task.to_string())
    }

    /// The folder that holds the cache of every task's browser, one each, where Chrome keeps
    /// them apart from the profiles: under `~/Library/Caches` on macOS, with the default data
    /// directory. `None` where it keeps each inside its profile, in [`Paths::browser`].
    #[must_use]
    pub fn browser_caches_root(&self) -> Option<PathBuf> {
        self.chrome_caches.as_ref()?.of(&self.browsers_root())
    }

    /// The folder of the cache of the task with id `task`'s browser, where Chrome keeps it apart
    /// from the profile ([`Paths::browser_caches_root`]).
    #[must_use]
    pub fn browser_cache(&self, task: i64) -> Option<PathBuf> {
        Some(self.browser_caches_root()?.join(task.to_string()))
    }

    /// Every folder of the task with id `task`'s browser: its own, then its cache's if Chrome
    /// keeps that apart. What goes with the task.
    #[must_use]
    pub fn browser_folders(&self, task: i64) -> Vec<PathBuf> {
        let mut folders = vec![self.browser(task)];
        folders.extend(self.browser_cache(task));
        folders
    }

    /// The folder that holds every task's devices, one each (`devices.rs`).
    #[must_use]
    pub fn devices_root(&self) -> PathBuf {
        self.data_dir.join("devices")
    }

    /// The folder of the devices of the task with id `task`: which simulator is its own, and
    /// its Android virtual device with what the emulator writes of it. What goes with the task.
    #[must_use]
    pub fn device(&self, task: i64) -> PathBuf {
        self.devices_root().join(task.to_string())
    }

    /// The worktree directory of `task` in `project`.
    #[must_use]
    pub fn worktree(&self, project: &str, task: &str) -> PathBuf {
        self.worktrees_root.join(project).join(task)
    }

    /// The worktree of `repository`'s member task in group `group`'s task `task`: beside its
    /// siblings' in the group task's folder.
    #[must_use]
    pub fn group_member(&self, group: &str, task: &str, repository: &str) -> PathBuf {
        self.worktree(group, task).join(repository)
    }
}

/// The platform's place for application data: `~/Library/Application Support` on macOS,
/// `$XDG_DATA_HOME` or `~/.local/share` elsewhere.
fn default_data_dir(home: &Path) -> PathBuf {
    let base = if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support")
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map_or_else(|| home.join(".local").join("share"), PathBuf::from)
    };
    base.join("swarmed")
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.')
}

/// Project and task names become directory names, branch parts and Compose project names,
/// so they are restricted to a safe subset.
pub(crate) fn validate_name(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && name.chars().all(is_name_char)
        && !name.ends_with('.')
        && !name.contains("..");
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidName(name.to_string()))
    }
}

/// What a project's own files end in, before `.toml`, beside its config `<project>.toml`.
const PROJECT_FILES: [&str; 2] = [".actions", ".environments"];

/// A name a new project can have: a valid one that is not the name of another project's
/// file. Names may hold dots, and a project called `app.actions` would keep its config in
/// `app.actions.toml`, which is where the project `app` keeps its actions.
pub(crate) fn validate_project_name(name: &str) -> Result<()> {
    validate_name(name)?;
    if PROJECT_FILES.iter().any(|end| name.ends_with(end)) {
        return Err(Error::ReservedName(name.to_string()));
    }
    Ok(())
}

/// Turns a directory name into a valid project name, for the default of `project add`.
pub(crate) fn name_from_path(path: &Path) -> String {
    let raw = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().to_lowercase());
    let cleaned: String = raw
        .chars()
        .map(|c| if is_name_char(c) { c } else { '-' })
        .collect();
    cleaned
        .trim_matches(|c| matches!(c, '-' | '_' | '.'))
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_restricted_to_a_safe_subset() {
        for good in ["a", "fix-login", "pm-123", "v1.2", "a_b"] {
            assert!(validate_name(good).is_ok(), "{good:?} should be accepted");
        }
        for bad in [
            "",
            "Has Space",
            "../up",
            "UPPER",
            "-lead",
            "a/b",
            "end.",
            "a..b",
        ] {
            assert!(validate_name(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn a_project_cannot_be_named_like_another_projects_file() {
        for good in ["app", "app.web", "actions", "my.environments.app"] {
            assert!(validate_project_name(good).is_ok(), "{good:?}");
        }
        for bad in ["app.actions", "app.environments"] {
            assert!(
                matches!(validate_project_name(bad), Err(Error::ReservedName(_))),
                "{bad:?}"
            );
        }
        assert!(matches!(
            validate_project_name("Has Space"),
            Err(Error::InvalidName(_))
        ));
    }

    /// Paths with the data directory at `data_dir`, and Chrome's caches kept apart by `rule`:
    /// from the folder it names first to the one it names second.
    fn paths_in(data_dir: &str, rule: Option<(&str, &str)>) -> Paths {
        let elsewhere = PathBuf::from("/elsewhere");
        Paths {
            data_dir: PathBuf::from(data_dir),
            worktrees_root: elsewhere.join("worktrees"),
            claude_config: elsewhere.join("claude.json"),
            codex_config: elsewhere.join("codex.toml"),
            opencode_config_dir: elsewhere.join("opencode"),
            grok_config: elsewhere.join("grok.toml"),
            cursor_mcp: elsewhere.join("cursor.json"),
            chrome_caches: rule.map(rule_of),
        }
    }

    /// The rule that keeps the caches of profiles under the first folder in the second.
    fn rule_of((profiles, caches): (&str, &str)) -> ChromeCaches {
        ChromeCaches {
            profiles: PathBuf::from(profiles),
            caches: PathBuf::from(caches),
        }
    }

    const LINUX: (&str, &str) = ("/home/a/.config", "/home/a/.cache");

    const MAC: (&str, &str) = (
        "/Users/a/Library/Application Support",
        "/Users/a/Library/Caches",
    );

    #[test]
    fn chromes_rule_on_macos_is_from_application_support_to_caches() {
        assert_eq!(ChromeCaches::macos(Path::new("/Users/a")), rule_of(MAC));
    }

    #[test]
    fn chromes_rule_on_linux_follows_the_xdg_homes_and_the_home_when_one_is_unset_or_empty() {
        let rule = |config: Option<&str>, cache: Option<&str>| {
            let home = Path::new("/home/a");
            ChromeCaches::xdg(home, config.map(OsString::from), cache.map(OsString::from))
        };
        assert_eq!(rule(None, None), rule_of(LINUX));
        assert_eq!(rule(Some(""), Some("")), rule_of(LINUX));
        let set = rule(Some("/xdg/config"), Some("/xdg/cache"));
        assert_eq!(set, rule_of(("/xdg/config", "/xdg/cache")));
        let one = rule(Some("/xdg/config"), None);
        assert_eq!(one, rule_of(("/xdg/config", "/home/a/.cache")));
    }

    #[test]
    fn the_rule_swarmed_takes_is_this_platforms() {
        let home = Path::new("/Users/a");
        let taken = ChromeCaches::for_platform(home);
        if cfg!(target_os = "macos") {
            assert_eq!(taken, Some(rule_of(MAC)));
        } else {
            let config = std::env::var_os("XDG_CONFIG_HOME");
            let cache = std::env::var_os("XDG_CACHE_HOME");
            assert_eq!(taken, Some(ChromeCaches::xdg(home, config, cache)));
        }
    }

    #[test]
    fn a_browsers_cache_is_where_chrome_keeps_it_apart_from_the_profile() {
        let paths = paths_in("/Users/a/Library/Application Support/swarmed", Some(MAC));
        let root = PathBuf::from("/Users/a/Library/Caches/swarmed/browsers");
        assert_eq!(paths.browser_caches_root(), Some(root.clone()));
        assert_eq!(paths.browser_cache(7), Some(root.join("7")));
        assert_eq!(paths.browser_folders(7), [paths.browser(7), root.join("7")]);
        // Chrome on Linux, with the data directory in the XDG config home.
        let paths = paths_in("/home/a/.config/swarmed", Some(LINUX));
        let root = PathBuf::from("/home/a/.cache/swarmed/browsers");
        assert_eq!(paths.browser_caches_root(), Some(root));
    }

    #[test]
    fn a_browser_elsewhere_keeps_its_cache_in_its_profile() {
        // The default data directory on Linux, a data directory of the user's own, one whose
        // name only begins like the folder Chrome looks for, and no rule at all.
        for (data_dir, rule) in [
            ("/home/a/.local/share/swarmed", Some(LINUX)),
            ("/data/swarmed", Some(MAC)),
            ("/Users/a/Library/Application Supportive/swarmed", Some(MAC)),
            ("/Users/a/Library/Application Support/swarmed", None),
        ] {
            let paths = paths_in(data_dir, rule);
            assert_eq!(paths.browser_caches_root(), None, "{data_dir}");
            assert_eq!(paths.browser_folders(7), [paths.browser(7)], "{data_dir}");
        }
    }

    #[test]
    fn a_cache_that_would_be_the_profiles_own_folder_is_not_apart() {
        // XDG_CACHE_HOME set to the XDG config home: Chrome's cache is the profile's folder.
        let paths = paths_in(
            "/home/a/.config/swarmed",
            Some(("/home/a/.config", "/home/a/.config")),
        );
        assert_eq!(paths.browser_caches_root(), None);
    }

    #[test]
    fn project_name_is_derived_from_the_directory() {
        assert_eq!(name_from_path(Path::new("/code/My Repo")), "my-repo");
        assert_eq!(name_from_path(Path::new("/code/.dotfiles")), "dotfiles");
    }
}
