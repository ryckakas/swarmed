# 11. What a version cannot read costs only itself

[← All decisions](README.md)

**Status:** accepted, 2026-11-22. **From:** [#300](https://github.com/ryckakas/swarmed/issues/300).

## Context

Configuration was read strictly: one unknown key was an error for the whole file. A development
build saved a new setting, and the installed app, which did not know it, no longer started. So it
could not update itself to a version that did either.

## Decision

Configuration is read key by key and entry by entry. An unknown key or a value that cannot be read
is left out and named to the user, and everything else counts as it is written. Saving the settings
writes the keys it does not know back. The phone app and its host read each other's messages by the
same rule.

## Rejected

- **Refusing a file with an unknown key** (`deny_unknown_fields`), as before. It catches a typing
  mistake at once, but takes the app down with every new setting.

## Consequences

- An older Swarmed can run beside a newer one on the same data.
- A misspelt key is no error: the user learns of it from the problems the app shows.
- Where even that notice would be wrong in an older Swarmed, the value goes into a column of the
  database and not into a file.

The rules: [Data and compatibility](../development/core.md#data-and-compatibility).
