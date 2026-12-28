# Changelog of the phone app

[← Back to the phone app](README.md)

What changed in the app itself, and whether you need a new APK for it. No release of Swarmed
publishes this page or the app: you build the APK [yourself](README.md#build-it-and-install-it).

Newest first, by the day of the change: the app has no version numbers of its own, only that of the
Swarmed it was built from. Each entry begins with one of these:

- **New APK needed**: the app you have stops working with a newer Swarmed.
- **New APK worth installing**: the app you have keeps working, without what is new.

## 2026-12-28

**New APK worth installing**: photos in a message.

- **Add photos to a message,** by the plus beside the message box: from the gallery, in Android's own
  picker, or a new one from the phone's camera app. The app asks for no permission for either. A
  picture that you take is deleted from the app's folder within ten minutes, or as you come back to
  the app: [SECURITY.md](../SECURITY.md#the-phone-app-not-released) has all of it.

**New APK worth installing**: the app is connected again at once, and says what is wrong when it is
not.

- **Back at once.** When you come back to the app, when the phone gets a network or goes to another
  one, and when you said yes on the host while you looked elsewhere, the app no longer waits for its
  next try. That could take half a minute, and now takes about a second.
- **It says why there is no connection:** the phone is offline, the network wants a sign-in, no
  relay is reached, the host does not answer and since when, or one of the two has to be updated.
  With it stands what that may come from and what helps. It no longer blames the host for a network
  that leads nowhere.
- **The host's screens are there as the app starts,** before the host is reached. If that takes
  longer than ten seconds, or the phone is offline, the app's own screen takes their place until the
  host is there.
- **"Phone app"** stands beside "Try again" in the line about a lost connection. It leads to the
  app's own screen, from which you can pair again or with another host, and back to what you typed.
  The host needs a Swarmed that has this button.
- **A phone that you revoke deletes what it holds of the host:** its key, the relays, the host's
  screens and what they kept, your look too. Only a host that says "not paired" has the app do that.
  If yours heard it with an older APK, this one deletes it as it first starts.
- **No connection in the background.** It ends a few seconds after you leave the app.
- **On Android 10 and 11 Back keeps what you typed,** as it does on newer ones: it leaves the app
  and does not end it.
- **No host can fill the phone's memory** with what it sends.

**New APK worth installing**: the app shows your sessions.

- **Swarmed's phone screens, in the app.** Read a conversation as it goes, answer what agents ask,
  send messages, look at what changed, and start tasks, sessions and chats, from any network. They
  are the screens that a paired browser shows on a phone.
- **They come from the host,** so a newer Swarmed there brings newer screens without a new APK. The
  app fetches them by itself, and changes to them once nothing you typed is left unsent. The host
  needs a Swarmed that has the page for the app: an older one has to be updated first.
- **They stay on the phone,** and come again only once the host has a newer version. In them is
  nothing of yours.
- **A link opens outside the app,** when you press it: a website in your browser, or in the app
  that Android opens such an address with, and an email address in your mail app. No other kind of
  link does anything.
- **They follow the phone:** its text size, dark mode, and turning it, and what you typed stays.
  Back closes what is open, one thing at a time, and then leaves the app.
- **They start in your own look:** the theme, the palette, the wording, the layout, the text size and
  your own stylesheet, as you set them in Swarmed. The app keeps them for that, and has the page's
  colour behind the system's bars too. The first time after pairing the app waits for the host to
  say them, for a second at most. Where that takes longer, the screens start as Swarmed looks by
  itself, and change once as the host answers.
- **They stay while the connection is lost,** and say so. As the app starts, they come once it has
  reached the host.
- **Android System WebView 152 or newer is needed.** It is updated as an app is. From that version
  on it goes itself by the app's list of what the page may connect to. What a test build does with
  an older one is in [the README](README.md#build-it-and-install-it).

Photos in a message, agents' views and MCP servers' apps are still to come, and so is a way to pair
with another host while one's screens show.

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
