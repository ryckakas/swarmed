# 3. The `git` and `gh` programs, not libraries

[← All decisions](README.md)

**Status:** accepted, 2026-11-19. **From:** the first plan.

## Context

Swarmed makes worktrees, reads changes, commits, pushes and opens pull requests, in repositories
whose hooks, signing, credentials and configuration are the user's.

## Decision

Git is the user's own `git` program, and GitHub is their own `gh`. Swarmed links no git library and
holds no GitHub token.

## Rejected

- **`gix`:** its support for worktrees was weeks old and partly unverified, and it runs no hooks.
- **`git2` (libgit2):** it runs no hooks, and its status is slow in large repositories.
- **GitHub's API with a token of Swarmed's own:** one more secret to hold, where `gh` is signed in
  already ([12](0012-sign-ins-stay-with-their-programs.md)).

## Consequences

- Everything behaves as it does in the user's terminal, hooks and signing included.
- Each question costs a process, and its answer is text to be read, NUL-separated where a list has
  no limit.
- The programs have to be found, so whatever Swarmed starts gets the `PATH` of the user's shell.
- No `gh`, or one that is signed out, is a normal state that is said in words, never an error.

The rules: [Git, GitHub and publishing](../development/git-and-github.md).
