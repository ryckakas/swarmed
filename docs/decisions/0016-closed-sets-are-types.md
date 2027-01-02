# 16. A closed set of values is a type, never a bare string

[← All decisions](README.md)

**Status:** accepted, 2027-01-02. **From:** an audit of the sources on that day.

## Context

Most fixed sets here are types. About 30 fields of the core are not: they are a `String` whose
values only a comment lists. The core, the command and the UI each compare with those words, and no
compiler finds a place that misses one. The comment on `ConfigChanged` lacked six of its kinds.

## Decision

- **A value from a set Swarmed knows has a type that names the set:** an enum in Rust and Kotlin, a
  named union of literals in TypeScript. No field, parameter or result holds it as a string.
- **Text becomes that type in one place, where it is read:** from a program, GitHub, the database, a
  file or a tool call. Only there is it compared with literals.
- **A set that belongs to another program keeps words we do not know,** in a variant of their own
  ([11](0011-lenient-configuration.md)).
- **What is stored or sent stays the same word** ([4](0004-events-as-rows-in-sqlite.md)).
- **Free text stays a string:** names, ids, paths, titles, reasons.

## Rejected

- **Strings with their values in a comment,** as before: the lists drift apart.
- **TypeScript's `enum`:** the core's answers are plain words, so each would need a cast.
- **No comparison with a string at all:** most of them read text from outside.

## Consequences

- A test in Rust and one in the UI keep new ones out ([15](0015-tests-hold-the-rules.md)). Each
  lists the places that read outside text, and those still to be moved, which only get fewer.
- The core's fields come first: once the UI's types are generated
  ([#924](https://github.com/ryckakas/swarmed/issues/924)), its unions follow from them.
- A kind's enum is still not matched on in shared code ([7](0007-strategies-for-what-differs.md)).

The rules: [Where things go](../development/core.md#where-things-go) in the core, and [in the
UI](../development/ui.md#where-things-go).
