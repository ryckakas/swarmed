# Lints, dependencies and CI

[← Back to README](../../README.md)

The commands themselves are in [Building, running and checking](commands.md).

## Lints

The policy is in `Cargo.toml` (`[workspace.lints]`), `clippy.toml`, `biome.json` and
`tsconfig.json`, with the thresholds. What those files do not say:

- **Complexity is denied, not warned of**, in Rust (`excessive_nesting`, `too_many_lines`,
  `cognitive_complexity`) and at the same bar in TypeScript (Biome and bonsai-lint): restructure
  the code instead of loosening a limit.
- **An `#[allow]` needs a `reason = "…"`.**
- **Public items are documented**, the first paragraph one short sentence. Private items get a
  comment only for the "why".
- **No `unwrap()`**; tests use `expect("…")`.
- **No `println!`**, which panics on a closed pipe: the CLI writes through its `say` helper.

## Dependencies

- They are declared once in `[workspace.dependencies]` and inherited by the crates.
- **A second version of a crate has to be chosen.** Tauri's dependency tree and cpal's Android
  backend are exempt as a whole: one `#![allow]` in the app crate, one in `crates/dictation`, and
  Tauri's in `deny.toml` too. Beyond them a duplicate is allowed only by name, in `clippy.toml`'s
  `allowed-duplicate-crates`, with where it comes from.

## Rust and versions

- Edition 2024, on the stable toolchain pinned exactly in `rust-toolchain.toml`, which every
  workflow installs from and Dependabot moves. `rust-version` in `Cargo.toml` is the oldest it
  builds with.
- `swarmed-core` and `swarmed-serve` make no promise about their API: they are on crates.io only
  for `swarmed`, which requires each at exactly the workspace's version (`=X.Y.Z`, moved by
  `release-prep.sh`). A version number follows what a release does to the `swarmed` command and the
  data directory alone.

## CI

- **Only GitHub's runners.** The repository is public, and a self-hosted one would run a stranger's
  pull request.
- **Everything the workflows run is pinned**, so a run uses only what a reviewed change chose: an
  action to a commit with its version in a comment, a downloaded binary to its version and SHA-256,
  an `install-action` tool to its version, Node to `.node-version`, pnpm to its version and hash in
  `packageManager`. Cargo runs `--locked` and `pnpm install` `--frozen-lockfile`. Dependabot moves
  the actions, crates, npm packages and Rust; tools, Node and pnpm move by hand.
- **A language new to the repository** goes into CodeQL's list in `codeql.yml`, with the patterns
  that name its files; a language listed there keeps at least one file.
