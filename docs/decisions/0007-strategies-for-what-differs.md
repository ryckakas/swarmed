# 7. What differs by kind goes behind a strategy

[← All decisions](README.md)

**Status:** accepted, 2027-01-02. **From:**
[#1004](https://github.com/ryckakas/swarmed/issues/1004), and taken further here.

## Context

Swarmed does one job through several programs: it runs sessions on Claude Code, Codex, Cursor and
others, reads issues from GitHub, Linear and Jira, starts iOS and Android devices, and hands work to
two providers' clouds.

Claude Code was there first, so shared code asked for it by its id, in 49 places. A second agent
that gained one of its abilities had to be found in each of them. #1004 put what is specific to an
agent behind strategies. Three fixed sets were left as an enum with a `match` wherever they differ:
device platforms (about 37 arms in three files), issue trackers (22 in six) and cloud providers (2
in one).

## Decision

A **kind** is one of several that do the same job, each in its own way: an agent, an issue tracker,
a device platform, a cloud provider.

- **What is specific to a kind is in its strategy:** its implementation of a trait, its entry in a
  registry, or a value in its capabilities.
- **Shared code asks what a kind can do or how it does it, never which one it is.** It holds no
  comparison with a kind's id or enum, no `match` on it, and no rule of one kind's business.
- **One place for each set turns the stored name into its strategy.** That is the only `match` on
  it. The name itself stays as it is stored ([4](0004-events-as-json-in-sqlite.md)).
- **This holds for fixed sets too,** even where a single `match` in one file would do.
- **The same goes for the UI.** What a kind can do comes from the core; its words and its icon are
  in one table with an entry for each kind.
- **A kind nobody knows has a default that is safe for any,** as an agent has that the user added.

A state, an event, a message or an error is no kind, and a `match` is the right tool for it. What
differs between operating systems, chosen by `cfg` as the program is built, is not decided here.

## Rejected

- **Comparing with a kind's id,** as before #1004.
- **A `match` on a fixed enum wherever it is needed.** The compiler finds each `match` that a new
  kind is missing from, but no `==`, and what one kind needs stays spread over many files.
- **The same, but only in the module that owns the enum.** Less code where little differs, which is
  why #1004 left the cloud providers so. Turned down for one rule without an exception to weigh each
  time.

## Consequences

- A new kind is a new strategy and its place in the registry.
- Some traits hold little, the cloud providers' first of all.
- Devices ([#1022](https://github.com/ryckakas/swarmed/issues/1022)), trackers
  ([#1023](https://github.com/ryckakas/swarmed/issues/1023)), cloud providers
  ([#1024](https://github.com/ryckakas/swarmed/issues/1024)) and agents in the UI
  ([#1020](https://github.com/ryckakas/swarmed/issues/1020)) are brought in line by changes of their
  own. Until then no new arm or comparison joins those there: what needs one is moved first.
- What else #1004 leaves with Claude Code, its accounts and the conversations started outside
  Swarmed, stays as it says there. The list in `asks_by_id.rs` has each place with its reason.
- As a set moves, a test keeps new comparisons out ([15](0015-tests-hold-the-rules.md)).

The rules: [Where things go](../development/core.md#where-things-go), and for agents [Speaking to
agents](../development/agents-and-sessions.md#speaking-to-agents).
