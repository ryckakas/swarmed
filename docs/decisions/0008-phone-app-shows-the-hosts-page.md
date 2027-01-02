# 8. The phone app shows the host's page

[← All decisions](README.md)

**Status:** accepted, 2026-12-24. **From:** [#819](https://github.com/ryckakas/swarmed/issues/819).

## Context

Swarmed is released several times a week, and the app on a phone is updated apart from it. Agents'
views run on the same screen as what reaches the host, and have to be kept away from it.

## Decision

The phone app is a small Kotlin app around one web view. Its page is Swarmed's own UI, loaded from
the host, with screens for a phone inside `ui/`. A Rust crate in this repository reaches the host.
The app draws only what has to work without a page: pairing, the list of hosts, its lock, and why no
page can be shown.

## Rejected

- **Native screens:** about 43,000 lines of components written again, and every later feature built
  twice, or three times with iOS.
- **The UI inside the app:** behind the host within a day or two.
- **Tauri on Android:** every frame there gets its internals and the key that commands are called
  with, agents' views too.
- **Capacitor:** loading the page from another address is not meant for production there, and the
  rest would need Kotlin of our own anyway.
- **iroh's own Kotlin bindings:** HTTP, pairing and reconnecting would be written in Kotlin, and
  again in Swift.

## Consequences

- The screens always match the host, and a change to them needs no new app.
- A paired browser on a narrow screen gets the same screens, so they can be built and tried without
  a phone.
- The page relies on nothing newer than Chrome 111, and asks by name for what the app may not have
  yet.

The rules: [The phone app](../development/phone.md) and [The phone
screens](../development/ui.md#the-phone-screens).
