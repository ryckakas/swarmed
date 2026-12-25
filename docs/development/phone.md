# The phone app

[← Back to README](../../README.md)

Swarmed's own app for a phone, Android first. It is not released: what people who find it are told
is in [phone/README.md](../../phone/README.md). These are the rules a change to it keeps to.

How to build, check and install it is in
[Building, running and checking](commands.md#the-phone-app). In "Lints, dependencies and CI" are
[the bar for Kotlin](lints-and-ci.md#kotlin) and [how Gradle is pinned](lints-and-ci.md#gradle).

## Folders

- **`phone/android/`** is the Android app: a Gradle project in Kotlin, its screens drawn with
  Jetpack Compose.
- **`phone/`** itself holds what is not Android's alone: the scripts behind the `pnpm phone:…`
  commands, the page for people who find the app, and the app's own changelog. An app for iOS would
  go beside the Android one, into `phone/ios/`.

- **`ui/src/phone/`** holds the phone screens, which a paired browser shows on a narrow screen. The
  app is to show them at any width: `always` in `ui/src/phoneScreens.ts` is for that, and nothing
  passes it yet. Their rules are in [The UI](ui.md#the-phone-screens).

The change that adds one of these describes it here: `crates/protocol`, what the app and Swarmed say
to each other; and `crates/phone`, the app's side of it.

## Rules

- **An agent only ever makes test builds.** The real app is built, signed and installed by the
  maintainer, with [`pnpm phone:install`](commands.md#the-phone-app), which an agent never runs. Nor
  does it touch [the key](../../RELEASING.md#the-phone-apps-signing-key).
- **What only the app's user would notice goes into `phone/CHANGELOG.md`**, not into
  `CHANGELOG.md`, which becomes the notes of a release that has no app in it.
- **The app stays out of `README.md` and `docs/features.md`** until it is out.

## Words

Use these in code, pages and messages, and no others for the same thing.

- **Phone app**: Swarmed's own app for a phone. Not "mobile app": the docs use that for the apps
  agents build on a task's emulator. Its Kotlin part is not a "shell" either: here that word means
  terminals.
- **Phone screens**: Swarmed's screens for a phone, part of its UI, in a paired browser as in the
  phone app. The desktop's in a narrow browser is the **full window**.
- **Test build**: the phone app as agents, CI and anyone else build it. It has an ID of its own,
  `dev.kauneckas.swarmed.dev`, and is signed with the debug key of the computer that built it. So it
  installs beside the real app and can never replace it.
