# Decisions

[← Back to README](../../README.md)

Why Swarmed is built the way it is: one short record for each decision, with what was rejected. Read
the ones your change touches before you propose another way.

| | Decision | Since |
| --- | --- | --- |
| [1](0001-one-core-thin-front-ends.md) | One core, with thin front ends over it | 2026-11-19 |
| [2](0002-tauri-with-a-web-ui.md) | Tauri with a web UI, not a native Rust one | 2026-11-19 |
| [3](0003-git-and-gh-programs.md) | The `git` and `gh` programs, not libraries | 2026-11-19 |
| [4](0004-events-as-rows-in-sqlite.md) | Session events as one row each in SQLite, only ever added to | 2026-11-19 |
| [5](0005-an-agent-trait-of-our-own.md) | An agent trait of our own, with Claude Code over `stream-json` | 2026-11-19 |
| [6](0006-phone-app-over-iroh.md) | The phone app over iroh, apart from the server for browsers | 2026-12-24 |
| [7](0007-strategies-for-what-differs.md) | What differs by kind goes behind a strategy | 2027-01-02 |
| [8](0008-phone-app-shows-the-hosts-page.md) | The phone app shows the host's page | 2026-12-24 |
| [9](0009-nothing-written-into-a-repository.md) | Nothing of Swarmed's is written into a user's repository | 2026-11-19 |
| [10](0010-no-daemon.md) | No daemon: several Swarmeds share one data directory | 2026-11-23 |
| [11](0011-lenient-configuration.md) | What a version cannot read costs only itself | 2026-11-22 |
| [12](0012-sign-ins-stay-with-their-programs.md) | Sign-ins stay with the programs that hold them | 2026-11-19 |
| [13](0013-not-an-editor.md) | Swarmed is not an editor | 2026-12-11 |
| [14](0014-few-general-tools.md) | Agents get few tools, and general ones | 2026-11-26 |
| [15](0015-tests-hold-the-rules.md) | A rule that a test can hold is held by one | 2027-01-02 |
| [16](0016-closed-sets-are-types.md) | A closed set of values is a type, never a bare string | 2027-01-02 |

## When one is due

When both are true:

- the decision is costly to reverse, or holds across several areas;
- there was a real alternative.

Anything else stays where it is: how a feature works, and why, in its module's doc comment; a rule
of one area in that area's page in [`docs/development`](../development). A record says why, the page
says what to do, and the two link to each other instead of repeating it.

No check can tell that a decision was made, so this is held by review.

## How one is written

One page at most, in `NNNN-short-title.md` with the next number, and a row in the table above:

```md
# N. The decision, as a statement

[← All decisions](README.md)

**Status:** accepted, YYYY-MM-DD. **From:** the issue it was decided in.

## Context

## Decision

## Rejected

## Consequences
```

- **Under "Rejected" goes only what was really considered,** each with its reason.
- **A human approves every change to a record,** before it is written: a new one, an amended one, a
  superseded one. An agent never does it alone. It says in the conversation or in an issue what it
  would write, and waits. Another agent's yes, an architect's or a planner's included, is no
  approval.
- **A record is amended where a part of it changes.** Its text then says what holds now, and its
  status gets `amended YYYY-MM-DD`.
- **A record is superseded only where all of it is outdated.** The new decision gets a record of its
  own, and the old one's status becomes `superseded by N`, with a link.
- **The repository is public:** a record names no private project and no person.

The first fifteen were written on 2027-01-02, from the docs, the closed issues and the first plan,
which is not in the repository. The dates are those of the decisions.
