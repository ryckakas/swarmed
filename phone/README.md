# Swarmed's phone app

[← Back to Swarmed](../README.md)

This will be Swarmed's own app for a phone, Android first. It is at its very beginning: today it has
one screen, which says that no host is paired and which versions it is made of. It cannot pair with
one yet.

**There is no download.** No release of Swarmed has the app in it, and neither has any app store.
You can build it yourself from this repository, as a test build. That is not supported.

## Build it and install it

You need a phone with Android 10 or newer, or an emulator. What your computer needs, and the
commands to build a test build and to install it over `adb`, are in
[Building, running and checking](../docs/development/commands.md#the-phone-app).

- **Its ID is `dev.kauneckas.swarmed.dev`** and its name is "Swarmed Dev". The real app has another
  ID, so a test build sits beside it and never replaces it.
- **A newer build installs over an older one** and keeps its data, as long as both come from the
  same computer. Android's tools sign a test build with a debug key they make on your computer, and
  that key stays there. A build from another computer has another key: Android refuses it until you
  uninstall the first.

## What to expect

- **It is not supported.** It can change or stop working with any release of Swarmed.
- **Reports of security holes are welcome, privately:**
  [Report a vulnerability](https://github.com/ryckakas/swarmed/security/advisories/new).
- **Other reports about the app may be closed** without an answer until the app is out.
- **If you give your own builds to other people, give them another ID and another name.** Otherwise
  nobody can tell your app from this one.

When a new build is needed or worth installing is in the [app's changelog](CHANGELOG.md).

## Before this project gives it to anyone

None of this is done yet, and all of it is due first:

- **Who runs the relay**, the server that passes encrypted data between the phone and Swarmed.
- **How the app is handed out**, and how people verify that it is the real one.
- **The licence notices** of its libraries, the push library's among them (LGPL) once it has one.

Only then is it shown to everyone: with one value in Swarmed's core, in the command's help and in
the docs.
