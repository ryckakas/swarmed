//! What an agent's git runs to have Swarmed run a repository's hooks: a few shell scripts in the
//! private folder of the agent's session, written anew at each start.
//!
//! - **`hold`** is asked with `commit` or `push`. Anywhere but in a worktree of the session's
//!   task it lets git go on, having started nothing. There it becomes Swarmed's client
//!   (`client.rs`).
//! - **`hooks/`** is for a git before 2.54, whose `core.hooksPath` it is: one file for every hook
//!   git has, since git looks for none in the repository any more. Each goes on to the
//!   repository's own hook of its name, wherever the repository keeps them, `core.hooksPath` of
//!   its own included. That hook gets its arguments and its input, and the configuration git
//!   would have without Swarmed's: a hook manager run by it so finds the repository's hooks and
//!   not these, and what it commits itself is not held.
//! - **Two of those are there only where they are needed.** Git runs `reference-transaction` and
//!   `post-index-change` several times for each commit, and a rebase for each of its steps: a
//!   stand-in that finds nothing to go on to made a rebase of ten commits take 1.7 seconds in
//!   place of 0.05. So they are written only when one of the task's worktrees has a hook of that
//!   name as the agent starts, and one left from an earlier start is taken away. One the
//!   repository gets later is not run by the agent's git until the agent starts again.
//! - **What is not kept from it.** A hook manager an agent installs into the repository under
//!   such a git sees these, as `git config core.hooksPath` would tell it: some refuse, and one
//!   that writes into the folder takes the place of Swarmed's hook until the agent's next start.

use std::fmt::Write as _;
use std::fs::Permissions;
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

use super::{GIT_HOOK_ENV, GIT_SOCKET_ENV};
use crate::error::Result;
use crate::helpers::shell_word;
use crate::publish_hooks::environment::CONFIG_BEFORE;
use crate::toolserver::{SESSION_ENV, TOOL_SERVER_ARG};

/// Every hook git runs from its hooks folder, but for the two whose being there alone changes
/// what git does when a push is received (`push-to-checkout`, `proc-receive`). Those of a
/// repository that receives a push are here for one an agent's own programs serve.
///
/// [`COSTLY`] are the rest.
const GITS_HOOKS: [&str; 23] = [
    "applypatch-msg",
    "pre-applypatch",
    "post-applypatch",
    "pre-commit",
    "pre-merge-commit",
    "prepare-commit-msg",
    "commit-msg",
    "post-commit",
    "pre-rebase",
    "post-checkout",
    "post-merge",
    "pre-push",
    "pre-receive",
    "update",
    "post-receive",
    "post-update",
    "pre-auto-gc",
    "post-rewrite",
    "sendemail-validate",
    "p4-changelist",
    "p4-prepare-changelist",
    "p4-post-changelist",
    "p4-pre-submit",
];

/// The hooks git runs so often that a stand-in is written only for one that is there.
pub(super) const COSTLY: [&str; 2] = ["reference-transaction", "post-index-change"];

/// How git is had to run Swarmed's hooks.
pub(super) enum Way {
    /// As hooks of its own in git's configuration, beside the repository's.
    Beside,
    /// In place of the repository's hooks, which these go on to: with those of [`COSTLY`] that
    /// some worktree has.
    InPlace(Vec<&'static str>),
}

/// What the scripts of a session are written from.
pub(super) struct Scripts<'a> {
    pub(super) session: i64,
    /// Swarmed's own executable, which becomes the client.
    pub(super) executable: &'a Path,
    /// Where the core answers it.
    pub(super) socket: &'a Path,
    /// The worktrees whose commits and pushes are held.
    pub(super) worktrees: Vec<&'a Path>,
}

fn word(path: &Path) -> String {
    shell_word(&path.to_string_lossy())
}

impl Scripts<'_> {
    /// Writes them into `folder`, and returns the configuration that has git run them in the
    /// `way` it takes them.
    pub(super) fn write(&self, folder: &Path, way: &Way) -> Result<Vec<(&'static str, String)>> {
        let hold = folder.join("hold");
        written(folder, "hold", &self.hold())?;
        let Way::InPlace(costly) = way else {
            let hold = word(&hold);
            return Ok(vec![
                ("hook.swarmed-commit.command", format!("{hold} commit")),
                ("hook.swarmed-commit.event", "pre-commit".to_string()),
                ("hook.swarmed-push.command", format!("{hold} push")),
                ("hook.swarmed-push.event", "pre-push".to_string()),
            ]);
        };
        let hooks = folder.join("hooks");
        let stand_in = self.stand_in(&hold);
        for name in GITS_HOOKS.iter().chain(costly) {
            written(&hooks, name, &stand_in)?;
        }
        for name in COSTLY.iter().filter(|name| !costly.contains(name)) {
            gone(&hooks.join(name))?;
        }
        let hooks = hooks.to_string_lossy().into_owned();
        Ok(vec![("core.hooksPath", hooks)])
    }

    /// The line each script begins with after its first, for whoever finds one.
    fn heading(&self) -> String {
        format!(
            "# Written by Swarmed at each start of session {}'s agent, for the git it runs.",
            self.session
        )
    }

    fn hold(&self) -> String {
        let mut worktrees = String::new();
        for worktree in &self.worktrees {
            write!(worktrees, " {}", word(worktree)).ok();
        }
        let Self {
            session,
            executable,
            socket,
            ..
        } = self;
        let (heading, executable, socket) = (self.heading(), word(executable), word(socket));
        format!(
            "\
#!/bin/sh
{heading}
# Has Swarmed run the `commit` or `push` hook of the task's worktree. Anywhere else, git goes on.
for worktree in{worktrees}; do
    if [ . -ef \"$worktree\" ]; then
        export {GIT_HOOK_ENV}=\"$1\" {GIT_SOCKET_ENV}={socket} {SESSION_ENV}={session}
        exec {executable} {TOOL_SERVER_ARG}
    fi
done
"
        )
    }

    /// What stands in for each of the repository's own hooks, which it goes on to.
    fn stand_in(&self, hold: &Path) -> String {
        let (heading, hold) = (self.heading(), word(hold));
        format!(
            "\
#!/bin/sh
{heading}
# Stands in for the repository's own hook of this name, and goes on to it.
name=${{0##*/}}
export GIT_CONFIG_COUNT=\"${{{CONFIG_BEFORE}:-0}}\"
own=$(git rev-parse --git-path hooks)/$name
case $name in
pre-commit)
    {hold} commit || exit
    ;;
pre-push)
    # Both read what is pushed. The full stop keeps the end of its last line.
    refs=$(cat; echo .)
    refs=${{refs%.}}
    printf %s \"$refs\" 2>/dev/null | {hold} push || exit
    [ -x \"$own\" ] || exit 0
    printf %s \"$refs\" 2>/dev/null | \"$own\" \"$@\"
    exit
    ;;
esac
[ -x \"$own\" ] || exit 0
exec \"$own\" \"$@\"
"
        )
    }
}

/// Has no file at `path`.
fn gone(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// Has the file `name` in `folder` hold `text`, for only the user to read and run. One that does
/// already is not written again. Another is replaced whole: an agent on its way out may still
/// run it.
fn written(folder: &Path, name: &str, text: &str) -> Result<()> {
    let file = folder.join(name);
    if std::fs::read_to_string(&file).is_ok_and(|now| now == text) {
        // Git passes over a hook it may not run, which would let every commit through.
        std::fs::set_permissions(&file, Permissions::from_mode(0o700))?;
        return Ok(());
    }
    let mut private = std::fs::DirBuilder::new();
    private.recursive(true).mode(0o700).create(folder)?;
    let new = folder.join(format!(".{name}.new"));
    std::fs::remove_file(&new).ok();
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true).mode(0o700);
    options.open(&new)?.write_all(text.as_bytes())?;
    std::fs::rename(&new, &file)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn scripts<'a>(worktrees: &[&'a Path], executable: &'a Path) -> Scripts<'a> {
        Scripts {
            session: 12,
            executable,
            socket: Path::new("/tmp/it's here/hooks.sock"),
            worktrees: worktrees.to_vec(),
        }
    }

    #[test]
    fn what_holds_does_so_in_the_tasks_worktrees_alone_whatever_their_names() {
        let home = tempfile::tempdir().expect("temp dir");
        let folder = |name: &str| {
            let folder = home.path().join(name);
            std::fs::create_dir_all(&folder).expect("dir");
            // In place of Swarmed, a shell runs this for its first argument: it says what it
            // was handed.
            let said = "echo \"$SWARMED_GIT_HOOK $SWARMED_SESSION $SWARMED_GIT_SOCKET\"\nexit 3\n";
            std::fs::write(folder.join(TOOL_SERVER_ARG), said).expect("writes");
            folder
        };
        let [one, two, other] = ["one's $(echo no)", "two", "other"].map(folder);
        let private = home.path().join("run it's");
        scripts(&[&one, &two], Path::new("/bin/sh"))
            .write(&private, &Way::Beside)
            .expect("writes");
        // Read by a shell, not run: another test starting a process meanwhile can still have
        // it open for writing, and Linux then runs it for nobody.
        let hold = |cwd: &Path| {
            let ran = Command::new("/bin/sh")
                .arg(private.join("hold"))
                .arg("push")
                .current_dir(cwd)
                .output()
                .expect("runs");
            let said = String::from_utf8_lossy(&ran.stdout).into_owned();
            (ran.status.code(), said)
        };
        let asked = "push 12 /tmp/it's here/hooks.sock\n".to_string();
        assert_eq!(hold(&one), (Some(3), asked.clone()));
        assert_eq!(hold(&two), (Some(3), asked));
        assert_eq!(hold(&other), (Some(0), String::new()));
    }

    #[test]
    fn a_git_before_2_54_is_given_a_folder_in_place_of_the_usual_hooks() {
        let home = tempfile::tempdir().expect("temp dir");
        let private = home.path().join("run");
        let scripts = scripts(&[home.path()], Path::new("/usr/bin/swarmed"));
        let hold = private.join("hold");
        let hooks = private.join("hooks");
        let in_place = |costly: &[&'static str]| {
            let way = Way::InPlace(costly.to_vec());
            scripts.write(&private, &way).expect("writes")
        };
        let pairs = in_place(&[]);
        let hooks_path = hooks.to_string_lossy().into_owned();
        assert_eq!(pairs, [("core.hooksPath", hooks_path)]);
        for name in GITS_HOOKS {
            assert!(hooks.join(name).is_file(), "{name}");
        }
        // Written over by something of the agent's, or made no program any more, one is
        // Swarmed's again from the next start.
        std::fs::write(hooks.join("pre-push"), "#!/bin/sh\n").expect("writes");
        let unrunnable = Permissions::from_mode(0o600);
        std::fs::set_permissions(hooks.join("pre-commit"), unrunnable).expect("sets");
        in_place(&[]);
        for name in ["pre-push", "pre-commit"] {
            let kept = std::fs::read_to_string(hooks.join(name)).expect("reads");
            assert!(kept.contains(&*hold.to_string_lossy()), "{name}");
            let mode = std::fs::metadata(hooks.join(name)).expect("there");
            assert_eq!(mode.permissions().mode() & 0o777, 0o700, "{name}");
        }

        let pairs = scripts.write(&private, &Way::Beside).expect("writes");
        let hold = hold.to_string_lossy();
        assert_eq!(
            pairs,
            [
                ("hook.swarmed-commit.command", format!("'{hold}' commit")),
                ("hook.swarmed-commit.event", "pre-commit".to_string()),
                ("hook.swarmed-push.command", format!("'{hold}' push")),
                ("hook.swarmed-push.event", "pre-push".to_string()),
            ]
        );
    }

    #[test]
    fn a_costly_stand_in_is_there_only_while_a_worktree_has_a_hook_of_its_name() {
        let home = tempfile::tempdir().expect("temp dir");
        let scripts = scripts(&[home.path()], Path::new("/usr/bin/swarmed"));
        let there = |costly: &[&'static str]| {
            let way = Way::InPlace(costly.to_vec());
            scripts.write(home.path(), &way).expect("writes");
            COSTLY.map(|name| home.path().join("hooks").join(name).is_file())
        };
        assert_eq!(there(&[]), [false, false]);
        assert_eq!(there(&["reference-transaction"]), [true, false]);
        assert_eq!(there(&COSTLY), [true, true]);
        assert_eq!(there(&["post-index-change"]), [false, true]);
        assert_eq!(there(&[]), [false, false]);
    }
}
