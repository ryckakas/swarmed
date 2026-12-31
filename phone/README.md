# Swarmed's phone app

[← Back to Swarmed](../README.md)

This will be Swarmed's own app for a phone, Android first. It is at its beginning. It pairs with a
host, a computer that runs Swarmed, by a code that you scan or paste, connects to it and shows the
phone screens of the Swarmed there: read your sessions with agents' views and MCP servers' apps in
them, answer what agents ask, send messages with photos and start work. It takes in text, links and
images that you share from other apps. While it is closed or locked it can tell you that sessions
wait. How to pair and what is different from a browser is in [Projects
and configuration](../docs/configuration.md#the-phone-app-not-released), and what the app runs,
keeps and sends in [SECURITY.md](../SECURITY.md#the-phone-app-not-released).

**The screens come from the host,** as the page that a paired browser gets. So a newer Swarmed there
brings newer screens, and you need a new app only for what the app itself has to do. The host needs
a Swarmed that is new enough to have the page for the app.

**There is no download.** No release of Swarmed has the app in it, and neither has any app store.
You can build it yourself from this repository, as a test build. That is not supported.

## Build it and install it

You need a phone with Android 10 or newer, or an emulator. What your computer needs, and the
commands to build a test build and to install it over `adb`, are in
[Building, running and checking](../docs/development/commands.md#the-phone-app).

**The app needs Android System WebView 152 or newer.** That is the part of Android that shows the
page, and it is updated as an app is. From that version on it is to go itself by the app's lists of
what the page, and each agent's view in it, may connect to. **That has not been tried on 152 yet,**
only on older ones that were told to. Where a WebView does not go by them, a view says so in its place
and waits for you to press **Show**. A test build shows the page in an older one too, so that an
emulator will do, and there it is so. Whoever puts a test build on a phone needs 152 there for the
same protection.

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

## When you need a newer app

Mostly you do not: what is new in the screens comes with the Swarmed on your computer. What needs a
newer app is in the [app's changelog](CHANGELOG.md), which says for each change whether a new build is
needed or only worth installing.

**The app also says so itself,** in its list of hosts. The app and the Swarmed on a host agree on a
number for the language they speak. When a change would break one of them, that number moves, and each
side goes on speaking the one before it until the next such change. So there is time to update, but
for a number that had a security hole, which goes at once. In the list stands:

| Below the host's name | What it means | What to do |
| --- | --- | --- |
| "Swarmed 0.4.41" or "Swarmed 0.4.41 when last reached" | the two fit, also where the app has another version | nothing |
| "Works now. Update this app in time" or "Update this app in time" | they still fit, until a later update of Swarmed there | [build a newer app](#build-it-and-install-it) and install it over this one |
| "Update this app" | the app is too old for that Swarmed and cannot connect | the same, now |
| "Works now. Update Swarmed there in time" or "Was due for an update when last reached" | they still fit, until you install a later app | update Swarmed on that computer first, as below |
| "Update Swarmed on the host" or "Was too old when last reached" | the Swarmed there is too old for this app and cannot connect | the same, now |

- **To update Swarmed on a Mac,** see [Install](../README.md#install). On a server that runs
  `swarmed serve` without the app, build it from the repository after `pnpm build`
  ([Building from source](../docs/development/commands.md#building-from-source)) and start it again.
  `cargo install swarmed` is not enough there: it leaves out the page, and its `swarmed serve` ends
  at once.
- **"When last reached"** is about a host that the app does not show. The app is connected to the one
  it shows alone, so another may have been updated since. Press it, and the app finds out.
- **The three dots beside a host** lead to why, which versions the two have, how to update and, for a
  host that is not connected, when it last answered.
- **What is wrong with the connection comes first.** While a host does not answer, its row says that,
  and the rest is behind its three dots.

**"Studio says that a newer app would add: Photos in a message"** can stand below the list. Those are
words of the host that is shown, and the app only passes them on. Take a newer app from this
repository alone, whatever is said there.

## The relays it needs

A phone finds Swarmed only at a relay, a server on the internet that passes on what it cannot read.
**This project runs none, for anyone.** Unless you name others, the app and Swarmed use four public
ones run by n0, who make [iroh](https://www.iroh.computer), which both are built on. They cost
nothing and need no account.
[n0's terms](https://docs.iroh.computer/iroh-services/relays/public) for them, in short:

- They are for development and hobby use alone.
- Nobody promises that they are up, and how much passes through them is limited.
- Only the newest iroh is supported. n0 may end support for an older one at any time, and the app
  and Swarmed then reach nothing there until they are updated.
- They cannot read what passes, but see the IP addresses of both sides, when they are connected and
  how much they send. n0 advise against them for sensitive or confidential data.
- n0 watch them for abuse, and may block addresses or users.

To use others, or one of your own, name them in Swarmed's settings, as `remote_relays`:
[The relays](../docs/configuration.md#the-relays) says how. The app needs no setting for it: it
learns them from the pairing code, and from Swarmed while it is connected.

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
stays, with the permission it brings, `ACCESS_NETWORK_STATE`, which the app also uses itself, to
notice when the phone gets a network. What the app does leave out is the part that would start
Google's library each time the app starts: it is started when you first scan.

## Notices on a locked phone

What [tells you that sessions wait](../docs/configuration.md#notices-on-a-locked-phone) while the
app is closed or locked comes through Google's push service, which on the phone is a part of Google
Play services. A phone without those gets no notices, and the rest of the app works there. The app
does without Google's own library for that, Firebase Cloud Messaging. It uses two of
[UnifiedPush](https://unifiedpush.org)'s, `connector` and `embedded-fcm-distributor`, which are open
source, as is all that they bring. What Google learns is in
[SECURITY.md](../SECURITY.md#notices-on-a-locked-phone).

## Before this project gives it to anyone

None of this is done yet, and all of it is due first:

- **Which relays it uses unless told otherwise**, since n0's public ones are for development and
  hobby use alone.
- **How the app is handed out**, and how people verify that it is the real one.
- **The licence notices** of its libraries. One of them needs more than a notice:
  `embedded-fcm-distributor`, for notices on a locked phone, is under the LGPL 2.1 by the `LICENSE`
  in its source, though its package says Apache License 2.0. The LGPL also wants whoever gets the
  app to be able to get the library's source, and to put a changed version of it into the app. How
  that is done has to be settled first. The other push library, `connector`, and what it brings are
  under the Apache License 2.0 and the BSD licence. Google's scanner brings libraries that are not
  open source: `play-services-code-scanner` and `com.google.mlkit` come under the [ML Kit
  terms](https://developers.google.com/ml-kit/terms), and `play-services-base`,
  `play-services-basement`, `play-services-tasks` and `com.google.android.odml:image` under the
  [Android SDK licence](https://developer.android.com/studio/terms). The rest of what the scanner
  brings is under the Apache License 2.0.
- **A privacy policy.** Section 3d of the
  [terms of Google's APIs](https://developers.google.com/terms) asks for one, and the ML Kit terms
  ask that people are told what Google does with the figures.

Only then is it shown to everyone: with one value in Swarmed's core, in the command's help and in
the docs.
