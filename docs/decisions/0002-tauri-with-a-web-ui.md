# 2. Tauri with a web UI, not a native Rust one

[← All decisions](README.md)

**Status:** accepted, 2026-11-19. **From:** the first plan.

## Context

The window needs a terminal, diffs, and a long conversation with Markdown that is still being
written, with text selection, input methods and accessibility that work everywhere in it.

## Decision

The app is Tauri 2 over the system's own web view, with a UI in TypeScript and React. The core stays
free of both ([1](0001-one-core-thin-front-ends.md)), so a UI in Rust remains possible.

## Rejected

- **GPUI:** no terminal to take over, and snapshots that broke weekly in place of releases.
- **iced, egui, Slint, Floem, Makepad, Dioxus Native:** most of the hard parts would have had to be
  written here.
- **Rust compiled to WebAssembly in the web view:** one language, but the React components would
  need wrappers, and the boundary to the core stays.
- **Electron:** it brings the same Chromium to every platform, which matters less on macOS alone.

## Consequences

- The hard widgets came ready-made, and selection, input methods and accessibility are the browser
  engine's.
- There are two languages, with a boundary everything is serialised over.
- WebKit sets the limits. Two of its features have to be turned off for agents' views, which takes
  the one crate with `unsafe` code, `crates/webkit`.
- `pnpm dev` runs the whole UI in any browser, and paired browsers are served the same UI.
