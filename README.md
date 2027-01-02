# Swarmed

![Swarmed, get swarmed by agents: a bear and a bunny in power armour facing a swarm, the bear with a rifle and the bunny with a slingshot](docs/cover.jpg)

**A team of coding agents on your Mac, from issue to merged pull request.**

- **Agents:** Claude Code, Codex, OpenCode, Antigravity, Grok Build, Cursor and any agent that
  speaks the Agent Client Protocol.
- **Each task has its own:** branch, git worktree, ports, dev stack, Chrome profile, iOS Simulator
  and Android emulator.
- **Runs as:** a desktop app and a `swarmed` command, over one Rust core. No telemetry, and no
  files of its own in your repository.

[![Latest release](https://img.shields.io/github/v/release/ryckakas/swarmed)](https://github.com/ryckakas/swarmed/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/ryckakas/swarmed/ci.yml?branch=main&label=CI)](https://github.com/ryckakas/swarmed/actions/workflows/ci.yml?query=branch%3Amain)
[![CodeQL](https://img.shields.io/github/actions/workflow/status/ryckakas/swarmed/codeql.yml?branch=main&label=CodeQL)](https://github.com/ryckakas/swarmed/actions/workflows/codeql.yml?query=branch%3Amain)
[![crates.io](https://img.shields.io/crates/v/swarmed?label=crates.io)](https://crates.io/crates/swarmed)
![Rust 1.100+](https://img.shields.io/badge/rust-1.100%2B-CE422B)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

<img src="docs/images/demo.gif" alt="A new task started in plan mode and its plan approved; the agent answering with a chart shown inline, whose buttons redraw it; a diff in the task's panel; a permission request allowed; and the colour palettes switched in Settings">

## Why this one

### Agents that work together

- **Roles.** Make a session an architect or a planner, and it splits the work, hands it on and
  checks what comes back. An architect also approves their plans and answers what they ask, so
  you talk to one session.
- **Any agent, one pool.** Each agent runs on its own login, and all of them share one pool of
  MCP servers and skills.
- **One task, several repositories.** One agent works across an API and its web app, and their
  pull requests link each other.

### From issue to merged pull request

- **All in one window.** Start from a GitHub, Linear or Jira issue, review the diff, commit,
  push, open the pull request and merge it.
- **Failures go back to the agent.** Send it a failed check or a conflict with one press, or
  have those and new reviews sent by themselves.
- **Other people's pull requests too.** Review them with a guide an agent writes to the large
  ones, and turn the comments you pick into a task.

### See what they did

- **A browser per task.** Agents' Playwright and DevTools tools act in a live Chrome beside the
  conversation, and a mobile app gets an iOS Simulator and an Android emulator per task.
- **A diff and a way back for every turn.** See what a turn changed and which session wrote each
  line, and take the conversation and its files back to before a message.
- **Answers you can see.** Charts, tables, mock-ups and MCP servers' apps are drawn in a sandbox
  in the conversation.

### Keeps going while you are away

- **From your phone.** Read and answer any agent's sessions, permission requests included, over
  your Tailscale tailnet, even from a machine with no window open (`swarmed serve`).
- **Schedules and watches.** Send a prompt at a set time, on a repeat, or when a workflow fails
  or an issue or pull request is opened on GitHub.
- **Through restarts and limits.** Sessions survive a reboot, and one a usage limit stopped can
  go on by itself when the limit resets.

There is more: snapshots that copy even a large `node_modules` into a new task in seconds, chats
with no repository, cloud agents, voice input, palettes and layouts of your own, and a command
that scripts it all. See **[Features](docs/features.md)**.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/app-dark.png">
  <img src="docs/images/app-light.png" alt="Swarmed with a session open: projects, tasks and sessions in the sidebar, a conversation in which Claude Code asks to push, and the task's panel with its pull request and checks">
</picture>

## Install

The app needs macOS 11 (Big Sur) or later.

```sh
curl -fsSL https://raw.githubusercontent.com/ryckakas/swarmed/main/install.sh | sh
```

puts Swarmed.app in `/Applications` (`~/Applications` when that cannot be written to) and links
the `swarmed` command into `~/.local/bin`. Or with Homebrew, which puts `swarmed` on the PATH as
well:

```sh
brew install --cask ryckakas/tap/swarmed
```

Swarmed then updates itself: it installs a new version when you quit, or from About at once
(Settings → About turns that off). Running the install script again updates it too.

`cargo install swarmed` builds the command alone, which is how to get it outside macOS. On Linux
that needs Zig 0.17: see [Building from source](docs/development/commands.md#building-from-source).

Swarmed is not signed with an Apple Developer ID yet. Installed with Homebrew or downloaded by
hand, macOS stops it the first time it opens: allow it under System Settings → Privacy & Security
→ Open Anyway.

## Get started

Swarmed runs agents you have installed and signed in to yourself; Claude Code is the default.
Open the app, add a repository, start a task and say what the agent should do. Or press New task
with no repository picked, which starts a chat. The app speaks
in swarm words, unless Icons and words in Settings → Appearance is set to Boring: adding a
repository is **Found a colony**, a new task **New brood**.

Or from a terminal:

```sh
swarmed project add ~/code/shop
swarmed task new shop fix-login
swarmed session run shop fix-login "Fix the login form's error message"
```

## Documentation

The documentation site is at **[swarmed.kauneckas.dev](https://swarmed.kauneckas.dev)**. It is
written from the files below, which can also be read here:

- [Features](docs/features.md): everything Swarmed does, in short
- [Projects and configuration](docs/configuration.md): hooks, ports, environments and where
  Swarmed keeps things
- [Coding agents](docs/coding-agents.md): adding agents, MCP servers, skills, and the tools
  Swarmed gives them
- [The `swarmed` command](docs/command.md)
- [Architecture](docs/architecture.md): how it is built
- [Decisions](docs/decisions/README.md): why it is built so, and what was rejected
- [Development](docs/development/commands.md): building, running and checking it, and beside that
  page the rules for each area of the code
- [Security](SECURITY.md): what Swarmed keeps, what it hands on, and reporting a vulnerability
- [Changelog](CHANGELOG.md): what changed in each release

## License

MIT

Swarmed is based in part on the work of the Independent JPEG Group. The Device pane's pictures
are written as JPEG by the jpeg-encoder crate, which carries that group's licence.
