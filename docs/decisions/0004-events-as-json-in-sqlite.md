# 4. Session events as JSON in SQLite, only ever added to

[← All decisions](README.md)

**Status:** accepted, 2026-11-19. **From:** the first plan.

## Context

A conversation has to be there after a restart, whichever agent it was held with, and for every
front end. Swarmeds of different versions read the same database.

## Decision

Swarmed stores what an agent says as its own events (`AgentEvent`), each as JSON in a SQLite
database, and shows a conversation from those. An event is stored before it is published, but for
the pieces of a reply that is still being written, which are only shown. Variants and fields of
events are only added, never renamed, and a change to the tables is appended to `MIGRATIONS`, never
edited.

## Rejected

- **Claude Code's own files as the history:** their format is documented as internal, and no other
  agent has them. They are read only to take in a conversation that was started outside Swarmed.

## Consequences

- Every agent's conversation is shown, searched, exported and forked in the same way.
- A name once stored stays for good, also a bad one.
- What is stored never shrinks by itself, so a rewind deletes nothing and is read around.

The rules: [Data and compatibility](../development/core.md#data-and-compatibility).
