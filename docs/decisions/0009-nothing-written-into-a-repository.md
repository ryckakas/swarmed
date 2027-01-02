# 9. Nothing of Swarmed's is written into a user's repository

[← All decisions](README.md)

**Status:** accepted, 2026-11-19. **From:** the first plan.

## Context

A repository needs configuration for Swarmed: its hooks, ports and environments. Most repositories
are shared with people who do not use it.

## Decision

Swarmed's configuration and state are in its data directory, and worktrees are in a folder of their
own. Swarmed leaves no file, commit or setting of its own in a repository. All that is there of a
task is its branch and worktree, as git records them, and what an agent or the user commits.

## Rejected

- **A configuration file committed to the repository.** It would travel with the code, but put
  Swarmed into every colleague's checkout and history.

## Consequences

- Swarmed can be used on any repository without anybody else noticing.
- A repository's configuration is not shared between people or machines.
- Checkpoints and who wrote which line are kept outside too, and a test holds `.git` to the byte.
- There is one exception: a repository without a commit gets an empty first one
  ([#58](https://github.com/ryckakas/swarmed/pull/58)), since a worktree needs one to start from.

The rules: [Projects, tasks and the disk](../development/core.md#projects-tasks-and-the-disk).
