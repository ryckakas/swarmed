# Swarmed's phone app

[← Back to Swarmed](../README.md)

This will be Swarmed's own app for a phone, Android first. It is at its very beginning: today it
pairs with a host, a computer that runs Swarmed, by a code that you scan or paste, and connects to
it. It shows whether the two are connected directly or through a relay, and nothing of your sessions
yet. How to pair is in
[Projects and configuration](../docs/configuration.md#the-phone-app-not-released), and what the app
keeps and sends in [SECURITY.md](../SECURITY.md#the-phone-app-not-released).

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

## Google's scanner

The app scans with Google's
[code scanner](https://developers.google.com/ml-kit/vision/barcode-scanning/code-scanner), so it
needs no permission for the camera. The scanner and what comes with it are the only part of the app
that is not all open source, and they tell Google how the scanner is used: what, and when, is in
[SECURITY.md](../SECURITY.md#the-phone-app-not-released). Pasting a code does without them.

**Why the app does not take the uploader out.** A build could leave out the parts that send those
figures. But ML Kit, which the scanner belongs to, has
[terms](https://developers.google.com/ml-kit/terms) that take in the
[terms of Google's APIs](https://developers.google.com/terms). Their section 3a says that Google may
monitor the use of its APIs, and: "You will not interfere with this monitoring." So the uploader
stays, with the permission it brings, `ACCESS_NETWORK_STATE`. What the app does leave out is the
part that would start Google's library each time the app starts: it is started when you first scan.

## Before this project gives it to anyone

None of this is done yet, and all of it is due first:

- **Who runs the relay**, the server that passes encrypted data between the phone and Swarmed.
- **How the app is handed out**, and how people verify that it is the real one.
- **The licence notices** of its libraries, the push library's among them (LGPL) once it has one.
  Google's scanner brings libraries that are not open source: `play-services-code-scanner` and
  `com.google.mlkit` come under the [ML Kit terms](https://developers.google.com/ml-kit/terms), and
  `play-services-base`, `play-services-basement`, `play-services-tasks` and
  `com.google.android.odml:image` under the
  [Android SDK licence](https://developer.android.com/studio/terms). The rest of what the scanner
  brings is under the Apache License 2.0.
- **A privacy policy.** Section 3d of the
  [terms of Google's APIs](https://developers.google.com/terms) asks for one, and the ML Kit terms
  ask that people are told what Google does with the figures.

Only then is it shown to everyone: with one value in Swarmed's core, in the command's help and in
the docs.
