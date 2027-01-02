# 15. A rule that a test can hold is held by one

[← All decisions](README.md)

**Status:** accepted, 2027-01-02. **From:** what the repository has done since December 2026.

## Context

Most changes here are made by agents, each of which reads the rules anew and sees only a part of the
code. A rule that is only written down is broken without anybody noticing: the 49 places that asked
which agent it is ([7](0007-strategies-for-what-differs.md)) came in one by one.

## Decision

A rule of the repository's own that can be read from the sources is held by a test that reads them.
It fails for a new breach, and says what to do instead. Places that are left on purpose are on a
list in the test, each with its reason, and the list only gets shorter: one that is gone and still
listed fails as well.

That is how it is done already for asking which agent it is (`asks_by_id.rs`), for which commands
are served to paired devices and with which arguments (`listed.rs`, `alike.rs`), for what the game
may import and who may load the phone screens (a `boundary.test.ts` each) and for dialogs
(`dialogs.test.ts`).

## Rejected

- **Review alone.** It stays for what no test can tell, such as whether a decision needs a record
  here.

## Consequences

- A rule can be brought in before all code follows it: the list starts with what there is.
- Such a test is code to keep. It says in its own comment what it does not see.
- A new rule in `docs/development` that a test could hold comes with one.
