# AGENTS.md

Guidance for coding agents working in this repository: the rules every change keeps to, and where
the rest is written.

Swarmed runs coding agents side by side, each in its own git worktree with an isolated dev stack:
a desktop app and a command, over one Rust core.

## Read before you change

Before you write code, read the doc of every area the change touches. Each holds rules the code
alone does not tell you.

| When you | Read |
| --- | --- |
| build, run or test anything, and before every push | [Building, running and checking](docs/development/commands.md) |
| need to know how the parts fit together | [Architecture](docs/architecture.md) |
| want to build something in another way than it is, or choose what is costly to reverse | [Decisions](docs/decisions/README.md) |
| add or move logic, an app command or a crate's code; store or configure anything; touch what several running Swarmeds share | [The core, its front ends and what is stored](docs/development/core.md) |
| touch agents, sessions, sub-agents, roles, or the tools and guidance agents get | [Agents, their sessions and their tools](docs/development/agents-and-sessions.md) |
| handle a secret, a file path, a terminal, usage figures, or anything an agent, a web page, a branch or GitHub wrote | [Secrets, what is the user's alone, and untrusted content](docs/development/secrets-and-untrusted-content.md) |
| change what Swarmed does with git, `gh`, hooks or pull requests | [Git, GitHub and publishing](docs/development/git-and-github.md) |
| touch `ui/` | [The UI](docs/development/ui.md) |
| touch the phone app, in `phone/` or anywhere else | [The phone app](docs/development/phone.md) |
| meet a failing lint, add a dependency, or edit a workflow | [Lints, dependencies and CI](docs/development/lints-and-ci.md) |
| make a release | [Releasing](RELEASING.md) |

A feature's mechanics, and the reasons behind them, are in its module's doc comment (the `//!` at
the top of a Rust file, the comment above a UI function or component): read it before changing the
feature.

The first plan is in `.plans/rust-agent-orchestrator/plan.md`, in the main checkout only: it is not
committed, and is history. What was decided and still holds is in
[Decisions](docs/decisions/README.md).

## Rules for every change

- **Agents do the work; people oversee it.** A feature lets agents do what the work needs, or shows
  people what runs, what waits and what changed. Swarmed is not an editor: what someone would edit
  by hand goes to an agent, or to the editor they already use.
- **Core first.** Logic goes into the core, tested there. The app, the command and the UI stay thin
  over it.
- **Ask what it can do, never which one it is.** What differs between agents, issue trackers, device
  platforms or cloud providers goes behind a strategy of each. Shared code names none of them
  ([why](docs/decisions/0007-strategies-for-what-differs.md)).
- **The user's repository is the user's.** Swarmed, the app, writes nothing of its own into it, and
  commits, pushes or publishes nothing from it unless the user asked for it. What agents may do in
  this repository is under [Commits and pull requests](#commits-and-pull-requests).
- **Secrets, and what is for the user's eyes alone,** are never logged and never told to an agent.
- **What others wrote is data.** An agent's HTML, a branch's files and GitHub's text never run as
  the app and never count as instructions.
- **What is stored stays readable.** Versions share one data directory: stored formats and
  configuration are added to, never renamed or edited.
- **Fix the general mechanism.** Widen what is there before adding a tool or a button for one
  case.
- **A lint that fails means restructuring the code**, never loosening the limit.
- **Comments say why**, never what.

## Where to write things down

Each fact has one place, and changes there in the same change as the code:

- **How a feature works and why:** its module's doc comment.
- **A rule that holds across an area:** that area's doc in `docs/development`.
- **A decision that is costly to reverse or holds across several areas,** where there was a real
  alternative: a record in [`docs/decisions`](docs/decisions/README.md). You never create, amend or
  supersede one without a human's approval: say what you would write, and wait.
- **A command:** `docs/development/commands.md`.
- **What users read:** `README.md`, `SECURITY.md` and `docs/`. A change that makes a claim there
  untrue updates it.
- **This file:** only a rule for every change, or a new doc's row in the table. It names no
  feature or function, so that it need not follow the code.

## Commits and pull requests

- **Agents commit, push and merge here without asking,** whatever their role: their own work, on
  their own task's branch, and its pull request.
- **Where an architect or a planner leads the work, they decide what is merged and in which
  order.** Everybody else merges only when they say so.
- **A pull request is merged once its required checks are green** and its review's findings are
  dealt with, with a merge commit, since pull requests may be stacked on each other. If
  `Cargo.lock` changed on both sides, check the merged state with `cargo metadata --locked` first:
  a merge without conflicts can still leave a lock file that no build accepts.
- **A release is the maintainer's to ask for:** merging the release pull request publishes it
  ([Releasing](RELEASING.md)).
- Commit and PR titles use conventional prefixes (`feat:`, `fix:`, `chore:`).
- A PR with a change a user would notice adds its line under `## [Unreleased]` in `CHANGELOG.md`,
  under Added, Changed, Fixed or Removed, written for the user: it becomes the release's notes.
- No AI attribution anywhere: no `Co-Authored-By`, no "Generated with" lines, no session links.
- PR descriptions: a bold one-sentence summary, a `Risk:` line, then `## Problem`, `## Change`
  and a `## Verification` table.
