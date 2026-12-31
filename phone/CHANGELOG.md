# Changelog of the phone app

[← Back to the phone app](README.md)

What changed in the app itself, and whether you need a new APK for it. No release of Swarmed
publishes this page or the app: you build the APK [yourself](README.md#build-it-and-install-it).

Newest first, by the day of the change: the app has no version numbers of its own, only that of the
Swarmed it was built from. Each entry begins with one of these:

- **New APK needed**: the app you have stops working with a newer Swarmed.
- **New APK worth installing**: the app you have keeps working, without what is new.

## 2027-01-01

**New APK worth installing**: Swarmed is in Android's share menu.

- **Share text, a link or images from any app into Swarmed.** The host's screens ask where it goes:
  a session, a new task or a new chat. It stands in the message there, below what you typed before,
  and nothing is sent until you send it. With no host to reach it waits on the phone, encrypted. It
  takes a Swarmed on the host from the same day or newer. [More on
  that](../docs/configuration.md#sharing-from-other-apps).

## 2026-12-31

**New APK worth installing**: what a host's page keeps on the phone never ends up with another host.

- **Fixed: after a crash or an update of the app, one host's page could find what another's had
  kept,** such as how wide its columns are. That took the app to end within about ten seconds of
  opening the first page of a host you had just paired. The app now deletes such leftovers before it
  shows a page, also those of an earlier version.

**New APK worth installing**: closed or locked, the app forgets a host that you revoked the phone
on, and keeps its notices coming.

- **Revoke the phone on a Mac, and the app deletes what it holds of that Mac** without being opened:
  its notices, the text you did not send and the key. That takes notices to be on for that Mac, and
  a Swarmed there from the same day or newer. The message for it goes through Google's push service
  and can come late or not at all. [More on
  that](../docs/configuration.md#the-last-message-to-a-phone-you-revoke).
- **Notices go on by themselves when Google gives the phone another address.** Until now they
  stopped until you opened the app and went to that host. Now the app tells the host while it is
  closed or locked, by [one short
  call](../docs/configuration.md#when-google-gives-the-phone-another-address). It is the only thing
  for which the locked app calls a host.

**New APK worth installing**: the app tells you on a locked phone that a session waits.

- **A notice comes when a session needs you, stopped with an error or has finished,** while the app
  is closed or locked, or shows another host. Press it, and the app opens at that session.
- **It is off until you turn it on, in two places:** on the Mac, in Settings → Remote access → Phone
  app, and in the app for each host, behind the three dots beside it in **Your hosts**. Both are
  called **Notices on a locked phone**. The Mac needs a Swarmed that has that switch. **Try** in the
  app has the Mac send a sample.
- **They come through Google's push service,** which cannot read them. So the phone needs Google
  Play services.
- **The locked phone may show what your sessions are called.** Whether it does is among the phone's
  own settings for the lock screen, so look there first.
- **If none comes,** the phone may be saving battery on the app. That and the rest is in [Projects
  and configuration](../docs/configuration.md#notices-on-a-locked-phone).
- **What Google learns, and what the app keeps for it,** is in
  [SECURITY.md](../SECURITY.md#notices-on-a-locked-phone).

**New APK worth installing**: the app has a lock, and it is on.

- **Your fingerprint, your face or the phone's PIN opens the app,** in Android's own dialog. Until
  then it shows nothing of your hosts and connects to none.
- **It does not ask each time:** not within five minutes of unlocking the phone, not when you come
  back to the app within five minutes, and never while you stay in it. The first time after you
  installed this APK it asks in any case.
- **Turn it off and on in the list of hosts,** with **App lock** below the hosts. Turning it off
  takes the same proof.
- **The list of recent apps shows no picture of the app** while the lock is on. On Android 10 to 12
  the phone takes no screenshot of the app either as long as it is on.
- **A phone without a screen lock has no app lock.** The app opens there as before, and says that
  anyone who holds the phone can use your hosts.
- **What the lock does not stop,** such as somebody who knows the phone's PIN, is in
  [SECURITY.md](../SECURITY.md#the-phone-app-not-released). Revoke a phone that you lost all the
  same.
- **It was not tried on Android 10 to 12,** nor with unlocking by face.

## 2026-12-30

**New APK worth installing**: agents' views and MCP servers' apps show in the conversation.

- **A view shows by itself,** as in the window, and so does an app that names no address. An app that
  names addresses lists them first and waits for **Show**. It then reaches them straight from your
  phone until you go to another host, also while you use another app. The host needs a Swarmed that
  has this too: with an older one their place goes on saying that they show in Swarmed on the Mac.
- **A view cannot have you give it a photo.** Once there is one in the conversation, the app opens the
  gallery and the camera only for the **+** beside the message box. While a view keeps asking for
  files, the **+** may need a second press.
- **If a view makes the screens hang, they come back by themselves** after some seconds, with what you
  had typed. The view is not shown again until you go back to its conversation.
- **What it means for you** is in
  [SECURITY.md](../SECURITY.md#the-phone-app-not-released): what a view and an app can reach, and what
  the servers of an app learn.

**New APK worth installing**: what you typed for two hosts at the same moment is kept for both.

- **What you type and do not send is encrypted with one key in the phone,** which the app makes when
  it first needs it. If it kept something for two hosts at that very moment, it could make two keys.
  Only the second stayed, and what was encrypted with the first could be lost at the app's next start.
  That is known from the app's own code: nobody has seen it happen.
- **Now it makes one key,** and both texts are encrypted with that.

**New APK worth installing**: times as your phone writes them.

- **The times on a host's screens follow your phone's setting for 12 or 24 hours,** as the app's own
  screens did already. If you change it while the screens are open, they follow once they are loaded
  again. The host needs a Swarmed that has this too.

**New APK worth installing**: on Android 10 and 11, pairing with a host no longer puts your other hosts
at risk.

- **All your pairings hang on one key in the phone,** and Android 10 and 11 can fail to find it for a
  moment though it is there. If you paired with a host just then, the app made a new key, and every
  other host had to be paired again. That is known from Android's source: nobody has seen it happen.
- **Now the app changes nothing then and says so:** "This phone cannot read its key for now". Try the
  same code again, then restart the phone. Only if neither helps, press **Make a new key**. The app
  asks once more, and your other hosts have to be paired again after that.
- **The app no longer closes by itself** if the part of Android that keeps its keys is not there for a
  moment.

## 2026-12-29

**New APK worth installing**: what you typed and did not send stays when Android ends the app.

- **It is all there again as you come back:** a message, the words for a new task or session, and
  your comments on lines, each where you typed it. That is so after Android ended the app in the
  background or behind the camera, and after you were on a third host meanwhile. Photos are not
  kept: add them again. The host needs a Swarmed that has this too.
- **It is encrypted on the phone,** apart for each host, and goes once you send it or clear it, or
  unpair the phone. [SECURITY.md](../SECURITY.md#the-phone-app-not-released) has all of it.
- **The app tells you when it cannot keep your text,** as when the phone is full, when it can no
  longer read what it kept, and when it does not show it for now.
- **A message is not sent twice** where the app was ended as it went out: the next time it finds out
  first whether the host got it.

**New APK worth installing**: the app says in time what has to be updated.

- **Each host in the list has its Swarmed's version,** or which of the two has to be updated: this app
  or the Swarmed there. It says so while the two still work together, before an update of one of them
  would end that. Of a host that is not shown it says what was so when it was last reached.
- **The three dots beside the host lead to the reason,** both versions and how to update. So do the
  app's words where one of the two is too old already. What each of them means is in
  [When you need a newer app](README.md#when-you-need-a-newer-app).
- **What a newer app would add stands below the list,** where the shown host's screens say so, with
  the host's name. It is four short entries at most, of words alone: one with an address or any other
  sign in it is left out.

**New APK worth installing**: several hosts in one app.

- **Pair with another host while one is shown,** and go from one to the other in the app's list of
  hosts. The three dots beside a host lead to its name and its colour, and to unpairing.
- **You see whose screens these are:** with more than one host, the name and the colour of the one
  that is shown stand above everything else. Press them for the list.
- **"Phone app" at the end of the Tasks tab** leads to that list, also while the host answers. The
  host needs a Swarmed that has this entry. The button of that name in the line about a lost
  connection leads to the list too, which says beside the host why it is not connected. The three
  dots there lead to what helps.
- **What you typed is still there when you come back to a host,** unless you went to a third one
  meanwhile or Android needed the memory. The app tells you when it had to open the screens anew.
- **Unpair on the phone.** The app deletes what it holds of that host, and the phone takes itself
  off the host's list of paired devices. If the host does not confirm that, as when it is not
  reached or its Swarmed is an older one, the app says that it may still list this phone, and how to
  revoke it there.
- **The app is connected to the host it shows alone.** What waits for you on another one you see
  once you go there.
- **A press that was meant for something else does nothing on a host's screens:** they take none in
  the first half second after they come up.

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

Agents' views and MCP servers' apps are still to come.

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
