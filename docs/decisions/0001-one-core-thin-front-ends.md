# 1. One core, with thin front ends over it

[← All decisions](README.md)

**Status:** accepted, 2026-11-19. **From:** the first plan.

## Context

Swarmed began with two front ends, a command and a desktop app, and with an open question: whether
the app's web UI would one day give way to one in Rust ([2](0002-tauri-with-a-web-ui.md)).

## Decision

Everything Swarmed does is in `swarmed-core`, as typed operations and one stream of events. It knows
nothing of its front ends. A feature lands there first and is driven from the command line before a
UI touches it. Where a choice is otherwise even, logic goes into the core and not into TypeScript.

## Rejected

- **Logic in the app's commands or in TypeScript.** Quicker for one window, but every other front
  end would need it again, and a UI in Rust would be out of reach.

## Consequences

- The server for paired browsers and the phone app came later, as further front ends over the same
  core.
- Logic is tested without a window.
- A feature crosses several layers: the core, the app's command, `Api`, the UI. The types the core
  serialises are written a second time in TypeScript, by hand until
  [#924](https://github.com/ryckakas/swarmed/issues/924) is decided.

The rules: [The core, its front ends and what is stored](../development/core.md#where-things-go).
