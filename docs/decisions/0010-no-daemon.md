# 10. No daemon: several Swarmeds share one data directory

[← All decisions](README.md)

**Status:** accepted, 2026-11-23. **From:** the first plan, and
[#324](https://github.com/ryckakas/swarmed/issues/324) for several at once.

## Context

Agents have to go on when the window is closed. The command line, the installed app and a
development build also work on the same data at the same time.

## Decision

There is no process in the background that owns the data. The app stays in the menu bar when its
window is closed. Each Swarmed works on the data directory itself, notices what the others wrote and
shows it as if it were its own. What may happen only once is decided by locks: one process runs a
session's agent, and one keeps house for all.

## Rejected

- **A daemon from the start:** staying in the menu bar already keeps agents running without a
  window.
- **Handing the command line's writes to the app over its socket:** a message for every command, and
  nothing for a second Swarmed.

## Consequences

- The command line works with no app running.
- Agents end when the Swarmed that runs them quits. `swarmed serve` is one that needs no window.
- Every feature that stores something has to think of the other processes: who does it, under which
  lock, and how the others hear of it.
- A host that is reached over SSH may need one that outlives its connection
  ([#715](https://github.com/ryckakas/swarmed/issues/715), open).

The rules: [Several Swarmeds on one data
directory](../development/core.md#several-swarmeds-on-one-data-directory).
