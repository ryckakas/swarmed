# Changelog of the phone app

[← Back to the phone app](README.md)

What changed in the app itself, and whether you need a new APK for it. No release of Swarmed
publishes this page or the app: you build the APK [yourself](README.md#build-it-and-install-it).

Newest first, by the day of the change: the app has no version numbers of its own, only that of the
Swarmed it was built from. Each entry begins with one of these:

- **New APK needed**: the app you have stops working with a newer Swarmed.
- **New APK worth installing**: the app you have keeps working, without what is new.

## 2026-12-27

**New APK worth installing**: the app pairs with a host.

- **Pair by a code.** Scan the one that "Pair the phone app" shows in Swarmed's Settings, or paste
  its text. Compare the number on both sides, say yes on the host, and give the host a name and a
  colour.
- **Stay connected.** While it is open, the app keeps a connection to the host, makes it again by
  itself after the network was gone, and says whether it goes directly or through a relay. If you
  revoke the phone, the app says so and offers to pair again.
- **Follow the host to other relays.** When you name others in Swarmed's settings while the app is
  connected, it goes over to them without a new scan, and still knows them at its next start.
- **Be back when Swarmed quits.** The app hears of it and tries again at once. If another Swarmed is
  open on the same data, the app is connected to that one within seconds.
- **No more closing by itself at the first look for a relay.** The app could do that when it looked
  up several names at once.
- **Google learns that you scanned,** since Google Play services does the scanning. From pasting it
  learns nothing. More is in [SECURITY.md](../SECURITY.md#the-phone-app-not-released).

It shows nothing of your sessions yet.

## 2026-12-26

**New APK worth installing**, though there is little to see yet. The app now has its Rust part in
it, which will pair with a host and reach it. The screen shows the version of both parts. It cannot
pair yet. It may use the network from now on, which Android allows without asking you.

## 2026-12-25

**New APK worth installing**, as the first there is. It has one screen, which says that no host is
paired. It cannot pair yet.
