# 4. Session events as one row each in SQLite, only ever added to

[← All decisions](README.md)

**Status:** accepted, 2026-11-19, amended 2027-01-02. **From:** the first plan.

## Context

A conversation has to be there after a restart, whichever agent it was held with, and for every
front end. Swarmeds of different versions read the same database.

## Decision

Swarmed stores what an agent says as its own events (`AgentEvent`), one row for each, tied to its
session by a foreign key, and rebuilds a conversation from those rows. What queries look for has a
column or an index of its own: the event's type, and a full-text index of what was said. Only the
event's contents, which differ by type, are JSON.

An event is stored before it is published, but for the pieces of a reply that is still being
written, which are only shown. Variants and fields of events are only added, never renamed, and a
change to the tables is appended to `MIGRATIONS`, never edited.

## Rejected

- **Claude Code's own files as the history:** their format is documented as internal, and no other
  agent has them. They are read only to take in a conversation that was started outside Swarmed.
- **A column for every field, or a table for every type:** there are about 80 types with fields of
  their own, so it would be one wide and mostly empty table or 80 of them, and every new field would
  need a migration. Search would be no faster for it: the index is what makes it fast.

## Consequences

- Every agent's conversation is shown, searched, exported and forked in the same way.
- A name once stored stays for good, also a bad one.
- What is stored never shrinks by itself, so a rewind deletes nothing and is read around.
- The type's column and the text index are still to be built
  ([#1026](https://github.com/ryckakas/swarmed/issues/1026)). Until then, queries go by how an
  event's JSON begins, and search misses older messages.

The rules: [Data and compatibility](../development/core.md#data-and-compatibility).
