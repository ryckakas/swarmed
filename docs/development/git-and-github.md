# Git, GitHub and publishing

[← Back to README](../../README.md)

These are the rules for how Swarmed itself uses git and GitHub in a user's tasks. How this
repository's own commits and pull requests are written is in [AGENTS.md](../../AGENTS.md).

- **Git by shelling out** (`git.rs`), never a library. A command on a repository's worktree
  records (`worktree add`, `remove`, `prune`, `list`, `branch -D`, `switch`) goes through
  `on_worktrees`. A list of unknown length is read NUL-separated (`-z`).
- **A hook's command takes each value as one word** (`Vars::render_for_shell`): a value a shell
  would read goes in as its `SWARMED_*` variable, never as text.
- **The user's own `gh`, no token.** Pull requests, checks, merges and GitHub's issues are asked
  of the user's `gh`; Swarmed holds no GitHub token, its one token being a tracker's sign-in
  (`trackers.rs`). No `gh`, not on GitHub or signed out means none, said why, never an error
  (`pulls.rs`, `issues.rs`). Nothing asks `gh` on a timer but the house's followers
  (`following.rs`, and `watches.rs` for repositories with a watch). Every reading of a task's
  pull request goes through `pull_take_in`, so a change is said once; a watch's readings do not,
  and move its `seen` on by compare-and-set instead, and `reviews.rs`, which reads anyone's for
  review, records nothing.
- **Work leaves the worktree only when asked** (`publish.rs`): commit, push and pull request are
  each a step the user takes, by their own git and `gh`, as them. Nothing is added to either.
  With `push_pull_request_fixes` on, the messages about a pull request's failed checks, conflict
  and reviews ask the agent to push its fix; `pull_fixes::push_asked` alone decides when.
- **Whatever commits or pushes in a task's worktree goes through its `commit` and `push` hooks**
  (`publish_hooks.rs`; an agent's own git through `git_hooks.rs`), a new way to do either too.
  Only the user goes past one.
- **Follow the branch the worktree is on** (`git::current_branch`): what is shown, pushed and
  opened is that branch's, never `task.branch` in its place, which never changes. A task's name
  is its folder and branch, never changed (`naming.rs`). A remote branch is never deleted or
  touched.
